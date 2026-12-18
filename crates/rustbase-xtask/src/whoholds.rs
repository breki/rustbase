//! `cargo xtask whoholds <path>` -- list processes whose
//! command line (Windows) or open files (Unix) reference
//! the given path.
//!
//! Motivation: on Windows, `git worktree remove` can fail
//! with "Invalid argument" when a file inside the worktree
//! is still held open by a long-running process (typically
//! a Vite dev server holding a `.node` native binding).
//! The first instinct -- `Get-Process | Select Path` --
//! only shows the binary's install location, not the
//! invoking command line or cwd, so it misses the culprit.
//! This command runs the right query directly.
//!
//! ## Output shape
//!
//! On Windows, each process is printed as tab-separated PID, name,
//! and command line. On Unix, the command forwards the native
//! `lsof` table.
//!
//! ## Platform caveats
//!
//! - **Windows: `CommandLine` heuristic, not file-handle
//!   query.** The Windows path filters `Win32_Process` by
//!   `CommandLine -like '*<path>*'`, which catches
//!   processes *invoked from* the path -- e.g. a Vite
//!   process whose argv references the worktree. A
//!   process that holds a file handle into the path but
//!   was launched from somewhere else (e.g. `npm run
//!   dev` from a parent shell that has since `cd`-ed
//!   away) will not appear. A true file-handle query
//!   needs `handle.exe` from Sysinternals or similar.
//! - **Windows: elevated / cross-session processes are
//!   invisible from a non-elevated shell.**
//!   `Get-CimInstance Win32_Process` returns
//!   `CommandLine = $null` for processes owned by other
//!   users or running elevated, and `$null -like '...'`
//!   is false. If the empty result surprises you, retry
//!   from an elevated PowerShell.
//! - **Unix: open-file-descriptor query via `lsof`.**
//!   The semantic match for "what is locking this?" --
//!   but `lsof +D` requires a directory; the code below
//!   branches to plain `lsof <path>` for files.

use std::path::Path;
use std::process::Command;

/// Entry point for the `cargo xtask whoholds` command.
///
/// Pre-validates that the path exists -- a typo silently
/// turning into "no processes found" defeats the entire
/// purpose of an investigative tool, so the existence
/// check is upfront. Then dispatches to the platform-
/// specific backend (`Get-CimInstance` / `lsof`).
///
/// # Errors
/// Returns an error when the path or process inspector is unavailable.
pub fn whoholds(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("path does not exist: {}", path.display()));
    }

    #[cfg(windows)]
    {
        run_windows(path)
    }
    #[cfg(not(windows))]
    {
        run_unix(path)
    }
}

#[cfg(windows)]
fn run_windows(path: &Path) -> Result<(), String> {
    let path_str = path.to_str().ok_or_else(|| {
        format!("path is not valid UTF-8: {}", path.display())
    })?;
    let script = ps_script(path_str);
    let status = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()
        .map_err(|e| format!("failed to run powershell: {e}"))?;
    if !status.success() {
        return Err(format!("powershell exited with {status}"));
    }
    Ok(())
}

/// Build the PowerShell one-liner that lists processes
/// whose `CommandLine` contains `path`. Kept pure so the
/// quoting/escaping rules can be exercised in tests
/// without invoking PowerShell.
///
/// Uses `-like '*<path>*'` rather than `-match` because
/// `-match` is a regex operator and would require
/// backslash-escaping every path separator. `-like`
/// brings its own metacharacters (`*`, `?`, `[`, `]`)
/// which are escaped by `ps_escape`.
///
/// Output shape: one process per line, tab-separated
/// `<pid>\t<name>\t<commandline>`. The `-f` operator
/// builds the line because string-interpolation against
/// `$_.CommandLine` would itself try to expand any `$`
/// it contained. The `f` format string itself contains
/// no `$`, so it is safe.
///
/// The literal tab is embedded as Rust's `\t` (a real
/// 0x09 byte) -- PowerShell only interprets backtick
/// escapes (`` `t ``) inside DOUBLE-quoted strings, and
/// the format string here is single-quoted to avoid `$`
/// expansion. A literal tab works in either quote style.
#[cfg(windows)]
fn ps_script(path: &str) -> String {
    let escaped = ps_escape(path);
    format!(
        "$found = Get-CimInstance Win32_Process | \
         Where-Object {{ $_.CommandLine -like '*{escaped}*' }}; \
         if ($found) {{ \
           $found | ForEach-Object {{ \
             '{{0}}\t{{1}}\t{{2}}' -f $_.ProcessId, $_.Name, $_.CommandLine \
           }} \
         }} else {{ \
           Write-Output 'No processes found referencing this path.' \
         }}"
    )
}

/// Escape a path for inclusion in a PowerShell single-
/// quoted string used as the right-hand side of `-like`.
///
/// Order matters:
/// - backtick first (the escape character itself);
/// - then the `-like` wildcard metachars (`*`, `?`,
///   `[`, `]`), each prefixed with a backtick to defuse
///   their wildcard meaning;
/// - then the single quote, doubled per PowerShell's
///   literal-string convention.
///
/// Skipping the wildcard escapes is the recurring
/// silent-bug shape: a worktree path containing `[wip]`
/// would otherwise be parsed as a character class and
/// match nothing.
#[cfg(windows)]
fn ps_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    for c in s.chars() {
        match c {
            '`' => out.push_str("``"),
            '*' => out.push_str("`*"),
            '?' => out.push_str("`?"),
            '[' => out.push_str("`["),
            ']' => out.push_str("`]"),
            '\'' => out.push_str("''"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(not(windows))]
fn run_unix(path: &Path) -> Result<(), String> {
    let mut cmd = Command::new("lsof");
    // `+D` walks a directory recursively but errors on a
    // regular file; without `+D`, `lsof <file>` queries
    // the file alone. The pre-check in `whoholds` already
    // confirmed the path exists, so the only branch left
    // is "is it a directory or not".
    if path.is_dir() {
        cmd.arg("+D");
    }
    let path = std::path::absolute(path)
        .map_err(|e| format!("cannot resolve {}: {e}", path.display()))?;
    cmd.arg(path);

    let output = cmd
        .output()
        .map_err(|e| format!("failed to run lsof: {e}"))?;

    // Forward whatever lsof printed -- we don't reformat
    // its output, the caller reads it directly. (The
    // skill that consumes this for PID extraction
    // tolerates the platform-native shape; the doc at
    // the top of this file calls out the asymmetry.)
    if !output.stdout.is_empty() {
        print!("{}", String::from_utf8_lossy(&output.stdout));
    }

    // `lsof` exits 1 in two distinct situations:
    //   1. no files under the directory are open;
    //   2. a real error (unreadable path, status error
    //      on a stale mount, missing permissions).
    // Distinguish by stderr: case 1 has empty or warning-
    // only stderr; case 2 contains "status error" or
    // similar. Anything other than success or code-1 is
    // always a hard error.
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stderr_trimmed = stderr.trim();
    if output.status.code() == Some(1)
        && !stderr_indicates_real_error(stderr_trimmed)
    {
        if output.stdout.is_empty() {
            println!("No processes found referencing this path.");
        }
        return Ok(());
    }
    Err(format!(
        "lsof exited with {}; stderr: {stderr_trimmed}",
        output.status
    ))
}

/// Heuristic: does a `lsof` stderr line indicate a real
/// error vs a harmless warning?
///
/// `lsof` emits informational warnings
/// (`lsof: WARNING: can't stat() …`) for transient
/// filesystem oddities that do not invalidate the result.
/// A "status error" line, by contrast, means the path
/// itself could not be examined. We treat the latter as a
/// hard failure.
#[cfg(not(windows))]
fn stderr_indicates_real_error(stderr: &str) -> bool {
    stderr.contains("status error")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn whoholds_rejects_nonexistent_path() {
        let err = whoholds(&PathBuf::from(
            "this-path-cannot-possibly-exist-zzz-9f3a7c2e",
        ))
        .unwrap_err();
        assert!(err.contains("does not exist"), "got: {err}");
    }

    #[cfg(windows)]
    #[test]
    fn ps_script_wraps_path_in_wildcards() {
        let s = ps_script(r"D:\src\foo");
        assert!(
            s.contains(r"'*D:\src\foo*'"),
            "expected wildcarded path, got: {s}"
        );
        assert!(s.contains("Win32_Process"));
        assert!(s.contains("CommandLine"));
    }

    #[cfg(windows)]
    #[test]
    fn ps_script_uses_literal_tab_not_backtick_t() {
        // PowerShell only expands `t to a tab inside
        // double-quoted strings. The format string in
        // ps_script is single-quoted (to avoid $-expansion
        // of CommandLine values), so the separator MUST be
        // a literal 0x09 byte. Pin the contract here so a
        // future refactor can't silently regress to `t.
        let s = ps_script(r"D:\src\foo");
        assert!(
            s.contains("'{0}\t{1}\t{2}'"),
            "expected literal tab in format string, got: {s:?}"
        );
        assert!(
            !s.contains("'{0}`t"),
            "backtick-t in single-quoted PS string is literal, not a tab"
        );
    }

    #[cfg(windows)]
    #[test]
    fn ps_escape_doubles_single_quote() {
        assert_eq!(ps_escape("o'malley"), "o''malley");
    }

    #[cfg(windows)]
    #[test]
    fn ps_escape_defuses_wildcard_metachars() {
        assert_eq!(
            ps_escape(r"D:\src\jutro-[wip]\foo*?"),
            r"D:\src\jutro-`[wip`]\foo`*`?"
        );
    }

    #[cfg(windows)]
    #[test]
    fn ps_escape_escapes_backtick_before_metachars() {
        // The backtick that appears in the input must be
        // doubled BEFORE any metachar escaping inserts new
        // backticks; otherwise the new backticks would
        // themselves be doubled and the wildcards would
        // re-appear. The loop order in `ps_escape` makes
        // this implicit -- this test pins the contract.
        assert_eq!(ps_escape("a`b*c"), "a``b`*c");
    }
}
