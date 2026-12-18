//! Source and npm lockfile checks for downstream validation.

use std::path::Path;

use crate::module_size::{
    collect_files, display_path, is_rust_test_file, non_test_lines, read,
};

/// A Rust and TypeScript declaration that must agree.
pub struct ConstPair<'a> {
    /// Name used in both declarations.
    pub name: &'a str,
    /// Workspace-relative Rust source file.
    pub rust_file: &'a str,
    /// Workspace-relative TypeScript source file.
    pub ts_file: &'a str,
}

/// Finds banned clock reads in Rust source, excluding test code and
/// workspace-relative paths where the application acquires time.
///
/// # Errors
/// Returns an error if a source directory or file cannot be read.
pub fn check_clock_reads(
    root: &Path,
    source: &Path,
    exclude: &[&Path],
    patterns: &[&str],
) -> Result<Vec<String>, String> {
    let source_dir = root.join(source);
    if !source_dir.is_dir() {
        return Err(format!(
            "Rust source directory missing: {}",
            source_dir.display()
        ));
    }
    let mut files = Vec::new();
    collect_files(&source_dir, &["rs"], &mut files)?;

    let mut hits = Vec::new();
    for path in files {
        let relative = path.strip_prefix(root).unwrap_or(&path);
        if exclude.iter().any(|entry| relative.starts_with(entry))
            || is_rust_test_file(relative)
        {
            continue;
        }
        let contents = read(&path)?;
        // `non_test_lines` drops inline `#[cfg(test)]` blocks by
        // counting raw braces, which is naive about a `{`/`}`
        // inside a string in test code; a clock read placed after
        // such a block could slip past. No core file triggers
        // this today, and code review is the backstop.
        for (lineno, line) in non_test_lines(&contents) {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for pat in patterns {
                if line.contains(pat) {
                    hits.push(format!(
                        "{}:{lineno}: implicit clock read `{pat}` in core \
                         library — take `now` from the boundary instead",
                        display_path(root, &path),
                    ));
                }
            }
        }
    }
    Ok(hits)
}

/// Compares each mirrored Rust/TS constant. A missing constant
/// (renamed away on one side) or a value mismatch is reported.
///
/// # Errors
/// Returns an error if either source file cannot be read.
pub fn check_constant_drift(
    root: &Path,
    pairs: &[ConstPair<'_>],
) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for pair in pairs {
        let rust = read(&root.join(pair.rust_file))?;
        let ts = read(&root.join(pair.ts_file))?;
        match (
            extract_const_value(&rust, pair.name),
            extract_const_value(&ts, pair.name),
        ) {
            (Some(r), Some(t)) if normalize(&r) != normalize(&t) => {
                out.push(format!(
                    "constant `{}` drift: Rust `{r}` ({}) vs TS `{t}` ({})",
                    pair.name, pair.rust_file, pair.ts_file,
                ));
            }
            (None, _) => out.push(format!(
                "constant `{}` not found in {}",
                pair.name, pair.rust_file,
            )),
            (_, None) => out.push(format!(
                "constant `{}` not found in {}",
                pair.name, pair.ts_file,
            )),
            _ => {}
        }
    }
    Ok(out)
}

/// Extracts the right-hand side of a `const NAME … = <rhs>;`
/// declaration, for both Rust (`pub const NAME: T = rhs;`) and
/// TypeScript (`export const NAME = rhs;`). Returns the raw RHS
/// text (e.g. `"64"`, `"24 * 60"`), or `None` when the constant
/// is absent. Matches `NAME` as a whole token so `MAX_DEPS`
/// does not match `MAX_DEPSX`.
fn extract_const_value(contents: &str, name: &str) -> Option<String> {
    let needle = format!("const {name}");
    let lines: Vec<&str> = contents.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        // A comment that mentions `const NAME = …` (a worked
        // example, a stale note) must not be mistaken for the
        // real declaration — that would mask a real drift.
        if is_comment_line(line) {
            continue;
        }
        let Some(pos) = line.find(&needle) else {
            continue;
        };
        let after = &line[pos + needle.len()..];
        if after
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            continue; // a longer identifier, not our constant
        }
        // Read the whole statement (across a formatter wrap),
        // then take the RHS between the first `=` and the `;`.
        let stmt = logical_statement(&lines, i);
        let eq = stmt.find('=')?;
        let rhs = stmt[eq + 1..].split(';').next().unwrap_or("");
        return Some(rhs.trim().to_owned());
    }
    None
}

/// True for a line that is a `//` or `/* … */`-style comment
/// (leading `*` of a block-comment continuation). A source-text
/// lint must skip these so a construct *mentioned* in a comment
/// is not mistaken for the real declaration.
pub fn is_comment_line(line: &str) -> bool {
    let lead = line.trim_start();
    lead.starts_with("//") || lead.starts_with('*') || lead.starts_with("/*")
}

/// Joins physical lines from `start` into one logical statement,
/// stopping at the first line containing `;` (or end of file).
/// rustfmt / Prettier wrap a long declaration across lines, so a
/// single-physical-line scan reads only a fragment; any
/// source-text lint that wants a whole statement should read
/// through the wrap with this.
///
/// Comment continuation lines are skipped (so a comment between a
/// wrapped `=` and its `;` doesn't pollute the result), pairing
/// with [`is_comment_line`]; the caller still guards the start
/// line. Limitation: the first `;` terminates, including one
/// inside a string literal or trailing comment — fine for the
/// current numeric-const / string-union callers, not arbitrary
/// statements.
pub fn logical_statement(lines: &[&str], start: usize) -> String {
    let mut buf = String::new();
    let mut i = start;
    while i < lines.len() {
        // A comment line in the middle of a wrapped statement is
        // not part of it; skip it (the start line is the caller's
        // responsibility and is already non-comment).
        if i > start && is_comment_line(lines[i]) {
            i += 1;
            continue;
        }
        if i > start {
            buf.push(' ');
        }
        buf.push_str(lines[i]);
        if lines[i].contains(';') {
            break;
        }
        i += 1;
    }
    buf
}

/// Removes all whitespace, so `24 * 60` and `24*60` compare
/// equal regardless of spacing on either side.
fn normalize(value: &str) -> String {
    value.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Reports npm download entries whose integrity hashes are missing.
///
/// # Errors
/// Returns an error if the lockfile cannot be read or its packages map is missing.
pub fn check_lockfile_integrity(
    root: &Path,
    lockfile: &str,
) -> Result<Vec<String>, String> {
    let contents = read(&root.join(lockfile))?;
    Ok(lockfile_entries_without_integrity(&contents, lockfile)?
        .into_iter()
        .map(|key| format!("{lockfile}: `{key}` has no `integrity` hash"))
        .collect())
}

/// The `packages` keys (`node_modules/...`) of a package-lock.json
/// with `lockfileVersion` 3 whose `integrity` is missing, empty or
/// not a string. Two kinds of entry are not downloads and never
/// have a hash, so they are skipped: `"link": true` (a local
/// folder) and `"inBundle": true` (shipped inside its parent's
/// tarball). The root package (key `""`) is skipped too. The fill
/// script uses the same rule.
fn lockfile_entries_without_integrity(
    contents: &str,
    lockfile: &str,
) -> Result<Vec<String>, String> {
    let flag = |entry: &serde_json::Value, name: &str| {
        entry.get(name).and_then(serde_json::Value::as_bool) == Some(true)
    };
    let lock: serde_json::Value = serde_json::from_str(contents)
        .map_err(|e| format!("{lockfile}: {e}"))?;
    let packages = lock
        .get("packages")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| format!("{lockfile}: no `packages`"))?;
    Ok(packages
        .iter()
        .filter(|(key, entry)| {
            key.starts_with("node_modules/")
                && !flag(entry, "link")
                && !flag(entry, "inBundle")
                && entry
                    .get("integrity")
                    .and_then(serde_json::Value::as_str)
                    .is_none_or(str::is_empty)
        })
        .map(|(key, _)| key.clone())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn const_value_rust_and_ts() {
        let rust = "pub const MAX_DEPS: usize = 64;\n";
        let ts = "export const MAX_DEPS = 64;\n";
        assert_eq!(
            extract_const_value(rust, "MAX_DEPS").as_deref(),
            Some("64")
        );
        assert_eq!(extract_const_value(ts, "MAX_DEPS").as_deref(), Some("64"));
    }

    #[test]
    fn const_value_expression_normalizes() {
        let rust = "const MAX_TRAVEL_MINUTES: u32 = 24 * 60;\n";
        let ts = "export const MAX_TRAVEL_MINUTES = 24 * 60;\n";
        let r = extract_const_value(rust, "MAX_TRAVEL_MINUTES").unwrap();
        let t = extract_const_value(ts, "MAX_TRAVEL_MINUTES").unwrap();
        assert_eq!(normalize(&r), normalize(&t));
        assert_eq!(normalize(&r), "24*60");
    }

    #[test]
    fn const_value_token_boundary() {
        // `MAX_DEPS` must not match `MAX_DEPS_LIMIT`.
        let src = "const MAX_DEPS_LIMIT: usize = 99;\n";
        assert_eq!(extract_const_value(src, "MAX_DEPS"), None);
    }

    #[test]
    fn const_drift_detected_by_normalize() {
        assert_ne!(normalize("64"), normalize("65"));
        assert_eq!(normalize("24 * 60"), normalize("24*60"));
    }

    #[test]
    fn const_value_skips_comment_mention() {
        // A comment mentioning the const must not be read as the
        // declaration (that would mask a real drift).
        let src = "// example: const MAX_DEPS = 64;\n\
                   pub const MAX_DEPS: usize = 128;\n";
        assert_eq!(
            extract_const_value(src, "MAX_DEPS").as_deref(),
            Some("128")
        );
    }

    #[test]
    fn const_value_reads_wrapped_declaration() {
        let src = "pub const MAX_DEPS: usize =\n    64;\n";
        assert_eq!(extract_const_value(src, "MAX_DEPS").as_deref(), Some("64"));
    }

    #[test]
    fn logical_statement_joins_to_terminator() {
        let lines = ["const X =", "    24 * 60;", "let y = 1;"];
        assert_eq!(logical_statement(&lines, 0), "const X =     24 * 60;");
        // A single-line statement stops at its own `;`.
        assert_eq!(logical_statement(&lines, 2), "let y = 1;");
    }

    #[test]
    fn logical_statement_skips_comment_continuation() {
        // A comment between a wrapped `=` and its `;` must not
        // pollute the joined statement.
        let lines = ["const X =", "    // bumped in v3", "    64;"];
        assert_eq!(logical_statement(&lines, 0), "const X =     64;");
    }

    #[test]
    fn comment_lines_detected() {
        assert!(is_comment_line("  // note"));
        assert!(is_comment_line(" * block cont"));
        assert!(is_comment_line("/* open"));
        assert!(!is_comment_line("pub const X = 1;"));
    }

    // GH #14: every installed package needs a recorded hash.
    #[test]
    fn lockfile_flags_entries_without_integrity() {
        let lock = r#"{
          "lockfileVersion": 3,
          "packages": {
            "": { "name": "app" },
            "node_modules/ok": { "version": "1.0.0",
              "resolved": "https://registry.npmjs.org/ok/-/ok-1.0.0.tgz",
              "integrity": "sha512-abc" },
            "node_modules/@scope/bad": { "version": "2.0.0" },
            "node_modules/a/node_modules/nested": { "version": "3.0.0" },
            "node_modules/local": { "resolved": "../lib", "link": true },
            "node_modules/p/node_modules/bundled": { "version": "4.0.0",
              "inBundle": true },
            "node_modules/empty": { "version": "5.0.0", "integrity": "" },
            "node_modules/null": { "version": "6.0.0", "integrity": null }
          }
        }"#;
        assert_eq!(
            lockfile_entries_without_integrity(lock, "package-lock.json")
                .unwrap(),
            vec![
                "node_modules/@scope/bad".to_owned(),
                "node_modules/a/node_modules/nested".to_owned(),
                "node_modules/empty".to_owned(),
                "node_modules/null".to_owned(),
            ]
        );
    }

    #[test]
    fn lockfile_without_packages_is_an_error() {
        let err = lockfile_entries_without_integrity("{}", "package-lock.json")
            .unwrap_err();
        assert!(err.starts_with("package-lock.json:"), "{err}");
    }

    #[test]
    fn lockfile_invalid_json_is_an_error() {
        let err =
            lockfile_entries_without_integrity("not json", "package-lock.json")
                .unwrap_err();
        assert!(err.starts_with("package-lock.json:"), "{err}");
    }
}
