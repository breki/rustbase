//! Measure cache scopes without following links or counting paths twice.

use super::{COVERAGE_DIR, fmt_bytes, fs, is_reparse_or_symlink_meta};
#[cfg(unix)]
use std::collections::HashSet;
use std::io;
use std::path::{Component, Path, PathBuf};

#[derive(Default)]
pub(super) struct Usage {
    bytes: u64,
    #[cfg(unix)]
    seen: HashSet<(u64, u64)>,
}

impl Usage {
    pub(super) fn bytes(&self) -> u64 {
        self.bytes
    }

    pub(super) fn unit() -> &'static str {
        if cfg!(unix) {
            "allocated file space"
        } else {
            "logical file size"
        }
    }

    pub(super) fn file(&mut self, path: &Path) -> Result<(), String> {
        let meta = metadata(path)?;
        self.add(&meta);
        Ok(())
    }

    fn add(&mut self, meta: &fs::Metadata) {
        if !meta.is_file() || is_reparse_or_symlink_meta(meta) {
            return;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if self.seen.insert((meta.dev(), meta.ino())) {
                self.bytes += meta.blocks() * 512;
            }
        }
        #[cfg(not(unix))]
        {
            self.bytes += meta.len();
        }
    }
}

fn metadata(path: &Path) -> Result<fs::Metadata, String> {
    fs::symlink_metadata(path)
        .map_err(|error| format!("inspect {}: {error}", path.display()))
}

pub(super) fn directory(root: &Path, path: &Path) -> Result<bool, String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| format!("path escapes its root: {}", path.display()))?;
    let mut current = root.to_path_buf();
    for part in std::iter::once(Component::CurDir).chain(relative.components())
    {
        match part {
            Component::CurDir => {}
            Component::Normal(name) => current.push(name),
            _ => return Err(format!("invalid cache path: {}", path.display())),
        }
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.is_dir() && !is_reparse_or_symlink_meta(&meta) => {
            }
            Ok(_) => {
                return Err(format!(
                    "refusing linked or non-directory cache path {}",
                    current.display()
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(false);
            }
            Err(error) => {
                return Err(format!("inspect {}: {error}", current.display()));
            }
        }
    }
    Ok(true)
}

pub(super) fn scope_usage(
    root: &Path,
    usage: &mut Usage,
    for_cleanup: bool,
) -> Result<(), String> {
    let mut pending = vec![root.to_path_buf()];
    while let Some(path) = pending.pop() {
        let meta = metadata(&path)?;
        if is_reparse_or_symlink_meta(&meta) {
            if for_cleanup {
                return Err(format!(
                    "refusing linked cache entry {}",
                    path.display()
                ));
            }
            continue;
        }
        if for_cleanup && path.file_name().is_some_and(|name| name == ".git") {
            return Err(format!(
                "refusing nested checkout at {}",
                path.display()
            ));
        }
        if meta.is_dir() {
            pending.extend(children(&path)?);
        } else {
            usage.add(&meta);
        }
    }
    Ok(())
}

fn children(path: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    fs::read_dir(path)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect()
        })
        .map_err(|error| format!("list {}: {error}", path.display()))
}

pub(super) fn check_cargo_scope(scope: &Path) -> Result<(), String> {
    check_profile(scope)?;
    scope_usage(scope, &mut Usage::default(), true)
}

/// The parent groups compiler-specific Cargo targets. A legacy Cargo
/// target owns the parent itself and includes all its children.
pub(super) fn coverage_targets(
    scope: &Path,
    apply: bool,
) -> Result<Vec<PathBuf>, String> {
    let mut targets = Vec::new();
    let mut legacy = false;
    for child in children(scope)? {
        let meta = metadata(&child)?;
        if is_reparse_or_symlink_meta(&meta) {
            return Err(format!(
                "refusing linked cache entry {}",
                child.display()
            ));
        }
        let name = child
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if meta.is_dir() && crate::coverage::is_compiler_cache(name) {
            if apply {
                check_coverage_layout(&child)?;
            }
            targets.push(child);
        } else if name == "CACHEDIR.TAG" || meta.is_dir() {
            legacy = true;
        }
    }
    if apply {
        scope_usage(scope, &mut Usage::default(), true)?;
    }
    if legacy {
        if apply {
            check_coverage_layout(scope)?;
        }
        return Ok(vec![scope.to_owned()]);
    }
    targets.sort();
    Ok(targets)
}

fn check_coverage_layout(scope: &Path) -> Result<(), String> {
    for child in children(scope)? {
        if !metadata(&child)?.is_dir() {
            continue;
        }
        let name = child
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        match name {
            "debug" | "release" => check_profile(&child)?,
            "tmp" => {}
            _ if scope.file_name().is_some_and(|name| name == COVERAGE_DIR)
                && crate::coverage::is_compiler_cache(name) => {}
            _ => {
                return Err(format!(
                    "unrecognized directory in cleanup scope: {}",
                    child.display()
                ));
            }
        }
    }
    Ok(())
}

fn check_profile(path: &Path) -> Result<(), String> {
    check_layout(
        path,
        &[".fingerprint", "build", "deps", "examples", "incremental"],
    )
}

fn check_layout(path: &Path, known: &[&str]) -> Result<(), String> {
    for child in children(path)? {
        if metadata(&child)?.is_dir()
            && !child
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| known.contains(&name))
        {
            return Err(format!(
                "unrecognized directory in cleanup scope: {}",
                child.display()
            ));
        }
    }
    Ok(())
}

pub(super) fn report(root: &Path) -> Result<(), String> {
    if !directory(root, root)? {
        println!("No build artifacts at {}", root.display());
        return Ok(());
    }
    let mut paths = children(root)?;
    paths.sort_unstable();
    let mut total = Usage::default();
    for path in paths {
        let before = total.bytes();
        scope_usage(&path, &mut total, false)?;
        let name = path
            .file_name()
            .ok_or("missing directory entry name")?
            .to_string_lossy();
        let kind = match name.as_ref() {
            "debug" => "debug builds",
            "release" => "release builds, retained",
            COVERAGE_DIR => "coverage builds",
            _ => "outside cleanup tiers",
        };
        println!("  {name}: {} ({kind})", fmt_bytes(total.bytes() - before));
    }
    println!("  Total: {} ({})", fmt_bytes(total.bytes()), Usage::unit());
    Ok(())
}
