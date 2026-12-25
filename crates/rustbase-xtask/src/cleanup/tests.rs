use super::*;
use crate::test_repo;
use serde_json::json;

fn fixture(root: &Path) -> Workspace {
    let target = root.join("target");
    Workspace::from_metadata(&json!({
        "workspace_root": root,
        "target_directory": target,
        "build_directory": target,
        "workspace_members": ["app"],
        "packages": [{"name": "app", "id": "app"}, {"name": "dep", "id": "dep"}]
    }))
    .unwrap()
}

fn write(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "fixture").unwrap();
}

#[test]
fn incremental_preview_is_read_only_and_apply_preserves_surrounding_files() {
    let repo = test_repo::empty_dir();
    let w = fixture(&repo.0);
    let debug = w.target.join("debug/incremental/cache");
    let release = w.target.join("release/incremental/cache");
    let scratch = w.target.join("review/notes");
    let executable = w.target.join("debug/app");
    for path in [&debug, &release, &scratch, &executable] {
        write(path);
    }
    w.check_apply().unwrap();
    w.incremental(false).unwrap();
    assert!(debug.is_file() && release.is_file());
    w.incremental(true).unwrap();
    assert!(!debug.exists() && !release.exists());
    assert!(debug.parent().unwrap().is_dir());
    assert!(scratch.is_file() && executable.is_file());
    w.incremental(true).unwrap();
}

#[test]
fn rejects_external_or_separate_roots_for_apply() {
    let repo = test_repo::empty_dir();
    let external = test_repo::empty_dir();
    let mut w = fixture(&repo.0);
    w.target = external.0.join("target");
    w.build = Some(w.target.clone());
    write(&w.target.join("debug/cache"));
    w.report().unwrap();
    assert!(w.check_apply().unwrap_err().contains("outside"));
    w.target = repo.0.join("target");
    assert!(w.check_apply().unwrap_err().contains("build directory"));
}

#[test]
fn validates_package_and_builds_exact_cargo_scopes() {
    let repo = test_repo::empty_dir();
    let w = fixture(&repo.0);
    assert!(w.check_package(Tier::PackageDebug, Some("app")).is_ok());
    assert!(w.check_package(Tier::PackageDebug, Some("dep")).is_err());
    assert!(w.check_package(Tier::PackageDebug, None).is_err());
    assert!(w.check_package(Tier::Coverage, Some("app")).is_err());
    let scope = w.target.join(COVERAGE_DIR);
    let path = scope.to_str().unwrap();
    assert_eq!(
        clean_args(Tier::Coverage, None, &scope).unwrap(),
        ["clean", "--offline", "--target-dir", path]
    );
    assert_eq!(
        clean_args(Tier::PackageDebug, Some("app"), &scope).unwrap(),
        [
            "clean",
            "--offline",
            "--target-dir",
            path,
            "--profile",
            "dev",
            "--package",
            "app"
        ]
    );
    assert_eq!(
        clean_args(Tier::Debug, None, &scope).unwrap(),
        [
            "clean",
            "--offline",
            "--target-dir",
            path,
            "--profile",
            "dev"
        ]
    );
}

#[test]
fn cargo_preview_deduplicates_paths_and_rejects_escapes() {
    let repo = test_repo::empty_dir();
    let w = fixture(&repo.0);
    let scope = w.target.join("debug");
    let cache = scope.join("cache");
    let mut out = Captured {
        ok: true,
        status: "0".into(),
        stdout: format!("{0}\n{0}\n", cache.display()),
        stderr: "Summary 2 files".into(),
    };
    assert_eq!(
        preview_paths(&out, &scope).unwrap(),
        BTreeSet::from([cache])
    );
    out.stdout = scope.join("../release/app").display().to_string();
    assert!(preview_paths(&out, &scope).is_err());
    out.stdout = "unknown output".into();
    assert!(preview_paths(&out, &scope).is_err());
    out.stdout.clear();
    assert!(preview_paths(&out, &scope).is_err());
    out.stderr = "Summary 0 files".into();
    assert_eq!(preview_paths(&out, &scope).unwrap(), BTreeSet::new());
}

#[test]
fn coverage_cleanup_recognizes_compiler_caches_but_refuses_scratch() {
    let repo = test_repo::empty_dir();
    let scope = repo.0.join(COVERAGE_DIR);
    let compiler = scope.join("rustc-1.99.1-0123456789abcdef0123456789abcdef01234567-x86_64-unknown-linux-gnu");
    write(&compiler.join("debug/deps/test"));
    assert_eq!(
        inventory::coverage_targets(&scope, true).unwrap(),
        std::slice::from_ref(&compiler)
    );
    write(&scope.join("debug/deps/legacy"));
    inventory::coverage_targets(&scope, true).unwrap();
    write(&compiler.join("scratch/notes"));
    assert!(inventory::coverage_targets(&scope, true).is_err());
}

#[test]
fn keeps_nested_checkouts_out_of_cleanup() {
    let repo = test_repo::empty_dir();
    let w = fixture(&repo.0);
    let nested = w.target.join("debug/review/.git");
    write(&nested);
    let scope = w.target.join("debug");
    let error = scope_usage(&scope, &mut Usage::default(), true).unwrap_err();
    assert!(error.contains("nested checkout"));
    assert!(nested.is_file());
    scope_usage(&scope, &mut Usage::default(), false).unwrap();
}

#[cfg(unix)]
#[test]
fn inventory_counts_hard_links_once_and_does_not_follow_links() {
    let repo = test_repo::empty_dir();
    let external = test_repo::empty_dir();
    let w = fixture(&repo.0);
    let file = w.target.join("debug/cache");
    write(&file);
    let alias = w.target.join("debug/alias");
    fs::hard_link(&file, alias).unwrap();
    let link = w.target.join("debug/link");
    write(&external.0.join("precious"));
    std::os::unix::fs::symlink(&external.0, link).unwrap();
    let scope = w.target.join("debug");
    let mut actual = Usage::default();
    let mut one = Usage::default();
    one.file(&file).unwrap();
    scope_usage(&scope, &mut actual, false).unwrap();
    assert_eq!(actual.bytes(), one.bytes());
    assert!(scope_usage(&scope, &mut Usage::default(), true).is_err());
}

#[cfg(unix)]
#[test]
fn apply_rejects_a_linked_target_even_when_it_points_inside_the_workspace() {
    let repo = test_repo::empty_dir();
    let w = fixture(&repo.0);
    let actual = repo.0.join("other");
    write(&actual.join("debug/keep"));
    std::os::unix::fs::symlink(&actual, &w.target).unwrap();
    assert!(w.check_apply().unwrap_err().contains("linked"));
}

#[test]
fn cargo_tiers_preserve_other_packages_and_scratch_outputs() {
    let repo = test_repo::empty_dir();
    let w = fixture(&repo.0);
    fs::write(
        w.root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"app\", \"other\"]\nresolver = \"3\"\n",
    )
    .unwrap();
    for package in ["app", "other"] {
        let root = w.root.join(package);
        write(&root.join("src/main.rs"));
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(
            root.join("Cargo.toml"),
            format!("[package]\nname = {package:?}\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
        )
        .unwrap();
    }
    let coverage = w.target.join(COVERAGE_DIR);
    for target in [&w.target, &coverage] {
        let dir = target.to_str().unwrap();
        successful(
            process::cargo_env(
                &w.root,
                &["build", "--offline", "--target-dir", dir, "--workspace"],
                &[("CARGO_BUILD_BUILD_DIR", dir)],
            )
            .unwrap(),
        )
        .unwrap();
    }
    let binary = |target: &Path, name: &str| {
        target
            .join("debug")
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    };
    let scratch = w.target.join("review/notes");
    let release = w.target.join("release/keep");
    let other = binary(&w.target, "other");
    let retained = [scratch, release];
    for path in &retained {
        write(path);
    }
    w.cargo_cleanup(Tier::PackageDebug, Some("app"), false)
        .unwrap();
    assert!(binary(&w.target, "app").is_file());
    w.cargo_cleanup(Tier::PackageDebug, Some("app"), true)
        .unwrap();
    assert!(other.is_file() && binary(&coverage, "app").is_file());
    w.cargo_cleanup(Tier::Coverage, None, true).unwrap();
    assert!(!binary(&coverage, "app").exists() && other.is_file());
    let unknown = w.target.join("debug/scratch/keep");
    write(&unknown);
    assert!(w.cargo_cleanup(Tier::Debug, None, true).is_err());
    assert!(unknown.is_file() && other.is_file());
    fs::remove_dir_all(unknown.parent().unwrap()).unwrap();
    w.cargo_cleanup(Tier::Debug, None, true).unwrap();
    assert!(!other.exists());
    assert!(retained.iter().all(|path| path.is_file()));
}
