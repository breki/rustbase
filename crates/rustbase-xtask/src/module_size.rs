//! Configurable line limits for Rust and frontend source modules.

use std::fs;
use std::path::{Path, PathBuf};

use crate::{Config, dupes::crate_src_dirs, process};

/// Maximum non-test lines allowed in a Rust module.
pub const RUST_THRESHOLD: usize = 1000;

/// Maximum lines allowed in a frontend module
/// (`.svelte`/`.ts`/`.js`). Lower than the Rust bar
/// because a `.svelte` file bundles template, script, and
/// style in one file.
pub const FRONTEND_THRESHOLD: usize = 800;

/// Line limits and workspace-relative file or directory exclusions.
pub struct Limits<'a> {
    /// Maximum non-test lines in one Rust module.
    pub rust: usize,
    /// Maximum lines in one frontend module.
    pub frontend: usize,
    /// Paths omitted from the check.
    pub exclude: &'a [&'a Path],
}

impl Default for Limits<'_> {
    fn default() -> Self {
        Self {
            rust: RUST_THRESHOLD,
            frontend: FRONTEND_THRESHOLD,
            exclude: &[],
        }
    }
}

/// Result from a module-size check.
pub struct ModuleSizeResult {
    /// Summary detail string (e.g. "142 modules <= limit").
    pub detail: String,
    /// Error message if failed (None = passed).
    pub error: Option<String>,
}

/// A single over-threshold module.
struct Violation {
    /// Path shown to the operator (relative to the
    /// workspace root when possible).
    path: String,
    /// The counted lines (non-test for Rust).
    lines: usize,
    /// The threshold the file exceeded.
    threshold: usize,
}

/// Run the module-size check and return a structured
/// result.
///
/// Walks every non-`xtask` workspace crate's `src/` for
/// `.rs` files and `frontend/src` for
/// `.svelte`/`.ts`/`.js` files, counts each file's lines
/// (excluding test code), and collects the files over
/// their threshold. On failure the offenders are printed
/// to stderr, biggest first.
///
/// # Errors
/// Returns an error when workspace metadata or source files cannot be read.
pub fn check(
    cfg: &Config,
    limits: &Limits<'_>,
) -> Result<ModuleSizeResult, String> {
    let root = &cfg.root;
    let metadata = process::cargo(
        root,
        &["metadata", "--format-version", "1", "--no-deps"],
    )?;
    if !metadata.ok {
        return Err(format!("cargo metadata failed:\n{}", metadata.stderr));
    }
    let rust_limit = limits.rust;
    let frontend_limit = limits.frontend;
    let excluded = |path: &Path| {
        limits
            .exclude
            .iter()
            .any(|entry| path.starts_with(root.join(entry)))
    };
    let mut violations = Vec::new();
    let mut checked = 0usize;

    // Rust: every non-xtask workspace crate's src/ tree.
    for krate in crate_src_dirs(&metadata.stdout)? {
        let mut files = Vec::new();
        collect_files(&krate.src, &["rs"], &mut files)?;
        for path in files {
            if excluded(&path)
                || is_rust_test_file(path.strip_prefix(root).unwrap_or(&path))
            {
                continue;
            }
            let contents = read(&path)?;
            checked += 1;
            let lines = rust_non_test_lines(&contents);
            if lines > rust_limit {
                violations.push(Violation {
                    path: display_path(root, &path),
                    lines,
                    threshold: rust_limit,
                });
            }
        }
    }

    // Frontend: the folder the library's frontend gates check,
    // skipped cleanly on a Rust-only checkout. This gate only
    // reads source files, so it runs whether or not the
    // dependencies are installed.
    let frontend = cfg
        .frontend_dir
        .as_ref()
        .map(|dir| root.join(dir))
        .filter(|dir| dir.join("package.json").is_file());
    if let Some(frontend) = frontend {
        let mut files = Vec::new();
        collect_files(
            &frontend.join("src"),
            &["svelte", "ts", "js"],
            &mut files,
        )?;
        for path in files {
            if excluded(&path) || is_frontend_test_file(&path) {
                continue;
            }
            let contents = read(&path)?;
            checked += 1;
            let lines = contents.lines().count();
            if lines > frontend_limit {
                violations.push(Violation {
                    path: display_path(root, &path),
                    lines,
                    threshold: frontend_limit,
                });
            }
        }
    }

    if violations.is_empty() {
        return Ok(ModuleSizeResult {
            detail: format!("{checked} modules <= limit"),
            error: None,
        });
    }

    violations.sort_by_key(|v| std::cmp::Reverse(v.lines));
    for v in &violations {
        eprintln!("  {}: {} lines > {} limit", v.path, v.lines, v.threshold);
    }
    Ok(ModuleSizeResult {
        detail: String::new(),
        error: Some(format!(
            "{} module(s) over the size limit \
             (Rust {rust_limit} non-test / frontend \
             {frontend_limit})",
            violations.len()
        )),
    })
}

/// Read a file to a string, mapping any IO error to a
/// human-readable message. Shared with the `lint` gate.
pub(crate) fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path)
        .map_err(|e| format!("read {}: {e}", path.display()))
}

/// Render `path` relative to the workspace root for display,
/// falling back to the full path when it lives elsewhere.
/// Shared with the `lint` gate.
pub(crate) fn display_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Recursively collect files under `dir` whose extension is
/// in `exts`. Vendored / build directories (`node_modules`,
/// `dist`, `target`) are not descended into. Shared with the
/// `lint` gate.
pub(crate) fn collect_files(
    dir: &Path,
    exts: &[&str],
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|e| format!("entry under {}: {e}", dir.display()))?;
        let path = entry.path();
        let ft = entry
            .file_type()
            .map_err(|e| format!("file_type {}: {e}", path.display()))?;
        if ft.is_dir() {
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if matches!(name, "node_modules" | "dist" | "target") {
                continue;
            }
            collect_files(&path, exts, out)?;
        } else if ft.is_file() {
            let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
            if exts.contains(&ext) {
                out.push(path);
            }
        }
    }
    Ok(())
}

/// True when a Rust file is entirely test code and should
/// be excluded from the gate. By convention such a file is
/// declared `#[cfg(test)] mod NAME;` in its parent: its
/// stem is `tests` or `test_support`, ends with `_tests`,
/// or it sits under a `tests/` directory.
pub(crate) fn is_rust_test_file(path: &Path) -> bool {
    if path.components().any(|c| c.as_os_str() == "tests") {
        return true;
    }
    match path.file_stem().and_then(|s| s.to_str()) {
        Some(stem) => {
            stem == "tests"
                || stem == "test_support"
                || stem.ends_with("_tests")
        }
        None => false,
    }
}

/// Count the non-test lines of a Rust source file: every
/// line that is not part of a `#[cfg(test)]`-gated item.
///
/// Each `#[cfg(test)]` attribute and the item it gates are
/// skipped, wherever they appear — not just the conventional
/// bottom-of-file `mod tests`. A gated brace block (`mod
/// tests { … }`, a test `fn`) is skipped to its matching
/// close brace; a one-line gated item (`mod tests;`) skips
/// just its line. So an inline test helper *above*
/// production code (e.g. a `#[cfg(test)] fn` inside an
/// `impl`) no longer truncates the count and hide the
/// production tail. (rt-2026-06-16-cfg-test-undercount)
///
/// Brace matching is by raw `{`/`}` count, so a brace inside
/// a string or comment in test code could miscount slightly;
/// acceptable for a line-size heuristic.
fn rust_non_test_lines(contents: &str) -> usize {
    non_test_lines(contents).len()
}

/// The production (non-test) lines of a Rust source file, each
/// as a `(line_number, text)` pair with 1-based line numbers.
/// Lines belonging to a `#[cfg(test)]`-gated item are dropped,
/// wherever the attribute appears — see [`rust_non_test_lines`]
/// for the brace-matching rationale. Shared by the module-size
/// gate (which only needs the count) and the `lint` gate (which
/// scans the production lines for banned clock calls).
pub(crate) fn non_test_lines(contents: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    // `Some(depth)` while inside a gated brace block (depth =
    // unmatched `{`); set after an attribute when its item
    // opens a block.
    let mut block_depth: Option<i32> = None;
    // True after seeing `#[cfg(test)]`, until its item starts.
    let mut pending = false;
    for (idx, line) in contents.lines().enumerate() {
        if let Some(depth) = block_depth.as_mut() {
            *depth += brace_delta(line);
            if *depth <= 0 {
                block_depth = None;
            }
            continue;
        }
        let trimmed = line.trim_start();
        if pending {
            // A stacked attribute keeps the item pending.
            if trimmed.starts_with('#') {
                continue;
            }
            let delta = brace_delta(line);
            // A block that opens here (and stays open) is
            // skipped to its close; an item that opens and
            // closes on one line, or a `;` one-liner, is just
            // this line.
            if delta > 0 {
                block_depth = Some(delta);
            }
            pending = false;
            continue;
        }
        if trimmed.starts_with("#[cfg(test)]") {
            pending = true;
            continue;
        }
        out.push((idx + 1, line));
    }
    out
}

/// Net `{` minus `}` on a line (open braces add, close
/// braces subtract). Used to brace-match a `#[cfg(test)]`
/// block in [`rust_non_test_lines`].
fn brace_delta(line: &str) -> i32 {
    line.chars().fold(0, |acc, c| match c {
        '{' => acc + 1,
        '}' => acc - 1,
        _ => acc,
    })
}

/// True when a frontend file is a test file (excluded from
/// the gate): a `*.test.ts` / `*.spec.ts` (or `.js`) file.
fn is_frontend_test_file(path: &Path) -> bool {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    name.ends_with(".test.ts")
        || name.ends_with(".spec.ts")
        || name.ends_with(".test.js")
        || name.ends_with(".spec.js")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_consumer_sources_with_its_limits_and_exclusions() {
        let root = crate::test_repo::outside_any_workspace();
        fs::create_dir(root.0.join("src")).unwrap();
        fs::write(
            root.0.join("Cargo.toml"),
            "[package]\nname = \"example\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(root.0.join("src/lib.rs"), "fn one() {}\nfn two() {}\n")
            .unwrap();
        fs::create_dir_all(root.0.join("web/src")).unwrap();
        fs::write(root.0.join("web/package.json"), "{}").unwrap();
        fs::write(root.0.join("web/src/app.ts"), "one;\ntwo;\n").unwrap();
        let mut cfg = Config::for_project("example", root.0.clone());
        cfg.frontend_dir = Some("web".into());

        let limits = Limits {
            rust: 1,
            frontend: 1,
            exclude: &[],
        };
        let report = check(&cfg, &limits).unwrap();
        assert!(report.error.unwrap().starts_with("2 module(s)"));
        let limits = Limits {
            rust: 2,
            exclude: &[Path::new("web/src")],
            ..limits
        };
        let report = check(&cfg, &limits).unwrap();
        assert!(report.error.is_none());
        assert_eq!(report.detail, "1 modules <= limit");
    }

    #[test]
    fn non_test_lines_stops_at_cfg_test() {
        let src = "fn a() {}\nfn b() {}\n#[cfg(test)]\nmod tests {\n\
                   fn t() {}\n}\n";
        assert_eq!(rust_non_test_lines(src), 2);
    }

    #[test]
    fn non_test_lines_counts_all_when_no_test_module() {
        let src = "fn a() {}\nfn b() {}\nfn c() {}\n";
        assert_eq!(rust_non_test_lines(src), 3);
    }

    #[test]
    fn non_test_lines_skips_indented_cfg_test_one_liner() {
        // An indented `#[cfg(test)] mod t {}` one-liner is
        // skipped (the attribute line + its item line), not
        // counted.
        let src = "fn a() {}\n    #[cfg(test)]\n    mod t {}\n";
        assert_eq!(rust_non_test_lines(src), 1);
    }

    #[test]
    fn non_test_lines_counts_production_after_inline_test_item() {
        // An inline `#[cfg(test)]` helper above production code
        // must NOT truncate the count: the lines after its
        // block still count. (rt-2026-06-16-cfg-test-undercount)
        let src = "fn a() {}\n#[cfg(test)]\nfn helper() {\n\
                   body();\n}\nfn b() {}\nfn c() {}\n";
        assert_eq!(rust_non_test_lines(src), 3);
    }

    #[test]
    fn non_test_lines_skips_stacked_attributes_on_test_item() {
        // A `#[cfg(test)]` with another attribute stacked above
        // the gated block is still skipped as one item.
        let src = "fn a() {}\n#[cfg(test)]\n#[allow(dead_code)]\n\
                   mod tests {\nfn t() {}\n}\nfn b() {}\n";
        assert_eq!(rust_non_test_lines(src), 2);
    }

    #[test]
    fn rust_test_files_are_detected() {
        assert!(is_rust_test_file(Path::new("a/src/oplog/tests.rs")));
        assert!(is_rust_test_file(Path::new("a/src/test_support.rs")));
        assert!(is_rust_test_file(Path::new("a/src/foo_tests.rs")));
        assert!(is_rust_test_file(Path::new("a/tests/it.rs")));
    }

    #[test]
    fn rust_production_files_are_not_test_files() {
        assert!(!is_rust_test_file(Path::new("a/src/oplog/format.rs")));
        assert!(!is_rust_test_file(Path::new("a/src/scheduler/day_plan.rs")));
    }

    #[test]
    fn frontend_test_files_are_detected() {
        assert!(is_frontend_test_file(Path::new("a/DayView.test.ts")));
        assert!(is_frontend_test_file(Path::new("a/foo.spec.ts")));
        assert!(is_frontend_test_file(Path::new("a/foo.test.js")));
    }

    #[test]
    fn frontend_production_files_are_not_test_files() {
        assert!(!is_frontend_test_file(Path::new("a/DayView.svelte")));
        assert!(!is_frontend_test_file(Path::new("a/types.ts")));
    }
}
