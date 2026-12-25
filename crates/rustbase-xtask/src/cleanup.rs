//! Preview and apply one scoped workspace build-cache cleanup.

mod inventory;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::clean_cache::{
    INCREMENTAL_DIRS, clean_incremental, fmt_bytes, is_reparse_or_symlink_meta,
};
use crate::process::{self, Captured};
use inventory::{Usage, directory, scope_usage};

use crate::coverage::COVERAGE_DIR;

/// A cleanup scope, ordered from smaller to broader rebuild costs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum Tier {
    /// Incremental compiler state for the debug and release profiles.
    Incremental,
    /// The dedicated coverage target directory.
    Coverage,
    /// Debug artifacts of a named workspace package.
    PackageDebug,
    /// The entire host debug profile.
    Debug,
}

impl Tier {
    fn description(self) -> &'static str {
        match self {
            Self::Incremental => "incremental: recreates compiler state",
            Self::Coverage => "coverage: rebuilds instrumented artifacts",
            Self::PackageDebug => {
                "package-debug: rebuilds the selected package"
            }
            Self::Debug => {
                "debug: rebuilds workspace debug artifacts and dependencies"
            }
        }
    }

    fn scope(self, target: &Path) -> PathBuf {
        match self {
            Self::Coverage => target.join(COVERAGE_DIR),
            _ => target.join("debug"),
        }
    }
}

/// Preview or apply one cleanup tier in the given workspace.
///
/// # Errors
/// Returns an error when the requested scope cannot be resolved safely,
/// a preview fails, or the cleanup is incomplete.
pub fn run(
    root: &Path,
    tier: Option<Tier>,
    package: Option<&str>,
    apply: bool,
) -> Result<(), String> {
    let workspace = Workspace::load(root)?;
    let Some(tier) = tier else {
        if package.is_some() || apply {
            return Err("select a cleanup tier first".into());
        }
        return workspace.report();
    };
    workspace.check_package(tier, package)?;
    if apply {
        workspace.check_apply()?;
    }
    if tier == Tier::Coverage && crate::coverage::custom_coverage_paths() {
        return Err(
            "coverage cleanup requires the default coverage directories".into(),
        );
    }
    println!("{}", tier.description());
    if tier == Tier::Incremental {
        return workspace.incremental(apply);
    }
    workspace.cargo_cleanup(tier, package, apply)
}

struct Workspace {
    root: PathBuf,
    target: PathBuf,
    build: Option<PathBuf>,
    packages: BTreeSet<String>,
}

impl Workspace {
    fn load(root: &Path) -> Result<Self, String> {
        let out = process::cargo(
            root,
            &[
                "metadata",
                "--offline",
                "--format-version",
                "1",
                "--no-deps",
            ],
        )?;
        let data = serde_json::from_str(&successful(out)?.stdout)
            .map_err(|error| format!("invalid Cargo metadata: {error}"))?;
        Self::from_metadata(&data)
    }

    fn from_metadata(data: &Value) -> Result<Self, String> {
        let path = |key| -> Result<PathBuf, String> {
            data[key]
                .as_str()
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .ok_or_else(|| format!("Cargo metadata has no absolute {key}"))
        };
        let members = data["workspace_members"]
            .as_array()
            .ok_or("Cargo metadata has no workspace members")?;
        let packages = data["packages"]
            .as_array()
            .ok_or("Cargo metadata has no packages")?
            .iter()
            .filter(|package| members.contains(&package["id"]))
            .filter_map(|package| package["name"].as_str().map(str::to_owned))
            .collect();
        Ok(Self {
            root: path("workspace_root")?,
            target: path("target_directory")?,
            build: path("build_directory").ok(),
            packages,
        })
    }

    fn check_package(
        &self,
        tier: Tier,
        package: Option<&str>,
    ) -> Result<(), String> {
        match (tier, package) {
            (Tier::PackageDebug, Some(name))
                if self.packages.contains(name) =>
            {
                Ok(())
            }
            (Tier::PackageDebug, Some(name)) => {
                Err(format!("{name:?} is not a workspace package"))
            }
            (Tier::PackageDebug, None) => {
                Err("package-debug requires --package NAME".into())
            }
            (_, Some(_)) => {
                Err("--package requires --tier package-debug".into())
            }
            _ => Ok(()),
        }
    }

    fn check_apply(&self) -> Result<(), String> {
        if self.target == self.root || !self.target.starts_with(&self.root) {
            return Err(format!(
                "refusing to clean a target outside the workspace: {}",
                self.target.display()
            ));
        }
        if self.build.as_ref() != Some(&self.target) {
            return Err(
                "cleanup requires Cargo to report a build directory matching the target directory"
                    .into(),
            );
        }
        directory(&self.root, &self.target)?;
        Ok(())
    }

    fn report(&self) -> Result<(), String> {
        println!("Target directory: {}", self.target.display());
        if let Some(build) = &self.build
            && build != &self.target
        {
            println!("Separate build directory: {}", build.display());
        }
        if let Err(reason) = self.check_apply() {
            println!("Report only: {reason}");
        }
        inventory::report(&self.target)?;
        if let Some(build) = &self.build
            && !build.starts_with(&self.target)
        {
            inventory::report(build)?;
        }
        println!("Available tiers:");
        for tier in [
            Tier::Incremental,
            Tier::Coverage,
            Tier::PackageDebug,
            Tier::Debug,
        ] {
            println!("  {}", tier.description());
        }
        println!("Select --tier to preview a scope; add --apply to clean it.");
        Ok(())
    }

    fn incremental(&self, apply: bool) -> Result<(), String> {
        let mut usage = Usage::default();
        for relative in INCREMENTAL_DIRS {
            let path = self.target.join(relative);
            if directory(&self.target, &path)? {
                println!("Scope: {}", path.display());
                scope_usage(&path, &mut usage, apply)?;
            }
        }
        print_estimate(&usage);
        if apply {
            clean_incremental(&self.target)?;
        }
        Ok(())
    }

    fn cargo_cleanup(
        &self,
        tier: Tier,
        package: Option<&str>,
        apply: bool,
    ) -> Result<(), String> {
        let scope = tier.scope(&self.target);
        println!("Scope: {}", scope.display());
        if let Some(package) = package {
            println!("Package: {package}");
        }
        if !directory(&self.target, &scope)? {
            println!("Scope is empty: {}", scope.display());
            return Ok(());
        }
        let targets = if tier == Tier::Coverage {
            inventory::coverage_targets(&scope, apply)?
        } else {
            if apply {
                inventory::check_cargo_scope(&scope)?;
                guard_running_executable(tier, &scope, package)?;
            }
            vec![self.target.clone()]
        };
        // Finish the entire preview before removing the first target.
        let mut usage = Usage::default();
        let mut selected = Vec::new();
        for target in &targets {
            let root = if tier == Tier::Coverage {
                target
            } else {
                &scope
            };
            let mut preview = clean_args(tier, package, target)?;
            preview.extend(["--dry-run", "--verbose"]);
            let outcome = self.cargo_clean(target, &preview)?;
            let paths = preview_paths(&outcome, root)?;
            for path in &paths {
                if path == root
                    || directory(root, path.parent().unwrap_or(root))?
                {
                    usage.file(path)?;
                }
            }
            if !paths.is_empty() {
                selected.push(target);
            }
        }
        print_estimate(&usage);
        if apply {
            for target in selected {
                let args = clean_args(tier, package, target)?;
                let out = self.cargo_clean(target, &args)?;
                print!("{}", out.stdout);
                eprint!("{}", out.stderr);
            }
        }
        Ok(())
    }

    fn cargo_clean(
        &self,
        target: &Path,
        args: &[&str],
    ) -> Result<Captured, String> {
        // Keep the build directory pinned to the same validated target.
        let target = target.to_str().ok_or("target path is not UTF-8")?;
        successful(process::cargo_env(
            &self.root,
            args,
            &[("CARGO_BUILD_BUILD_DIR", target)],
        )?)
    }
}

fn clean_args<'a>(
    tier: Tier,
    package: Option<&'a str>,
    target: &'a Path,
) -> Result<Vec<&'a str>, String> {
    let target = target.to_str().ok_or("target path is not UTF-8")?;
    let mut args = vec!["clean", "--offline", "--target-dir", target];
    if tier != Tier::Coverage {
        args.extend(["--profile", "dev"]);
        if let Some(package) = package {
            args.extend(["--package", package]);
        }
    }
    Ok(args)
}

fn successful(result: Captured) -> Result<Captured, String> {
    if result.ok {
        Ok(result)
    } else {
        Err(format!(
            "Cargo failed ({}): {}",
            result.status,
            result.stderr.trim()
        ))
    }
}

fn preview_paths(
    result: &Captured,
    scope: &Path,
) -> Result<BTreeSet<PathBuf>, String> {
    let mut paths = BTreeSet::new();
    for line in result.stdout.lines() {
        let path = Path::new(line);
        if !path.is_absolute()
            || !path.starts_with(scope)
            || path.components().any(|part| part == Component::ParentDir)
        {
            return Err(format!(
                "unrecognized or out-of-scope Cargo preview path: {line:?}"
            ));
        }
        paths.insert(path.to_owned());
    }
    if paths.is_empty() && !result.stderr.contains("Summary 0 files") {
        return Err("Cargo did not provide a usable cleanup preview".into());
    }
    Ok(paths)
}

fn print_estimate(usage: &Usage) {
    println!(
        "Selected artifacts: {} ({})",
        fmt_bytes(usage.bytes()),
        Usage::unit()
    );
}

fn guard_running_executable(
    tier: Tier,
    scope: &Path,
    package: Option<&str>,
) -> Result<(), String> {
    if !cfg!(windows) || (tier != Tier::Debug && package != Some("xtask")) {
        return Ok(());
    }
    let scope = scope
        .canonicalize()
        .map_err(|error| format!("resolve cleanup scope: {error}"))?;
    let executable = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|error| format!("locate the running xtask: {error}"))?;
    if executable.starts_with(scope) {
        let package = package
            .map_or_else(String::new, |name| format!(" --package {name}"));
        return Err(format!(
            "the running xtask is inside this scope; use cargo clean --offline --profile dev{package} from the workspace"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
