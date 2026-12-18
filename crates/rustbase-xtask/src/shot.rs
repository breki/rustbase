//! Playwright screenshots and scripted interactions for a running web app.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// One interaction step parsed from a `--step` argument.
/// The browser runs these in order, between (and before)
/// screenshots.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ShotStep {
    /// Fill `text` into the element matched by `selector`.
    Type { selector: String, text: String },
    /// Click the element matched by `selector`.
    Click { selector: String },
    /// Wait until `selector` is visible.
    Wait { selector: String },
    /// Press a key on the keyboard (Playwright key name or
    /// character, e.g. `?`, `Escape`, `ArrowDown`). Drives
    /// shortcut-triggered UI that no selector can click.
    Key { key: String },
    /// Sleep for a fixed number of milliseconds. Useful
    /// after typing into a debounced field before the
    /// screenshot.
    Sleep { ms: u64 },
    /// Capture a screenshot. A non-empty `label` produces
    /// `<base>-<label>.png`; an empty label produces
    /// `<base>.png`.
    Shot { label: String },
}

/// Screenshot a route of the running dev app.
///
/// `route` is the URL path to open. `None` (the argument
/// omitted) opens the site root `/`; otherwise a leading
/// slash is optional and added if missing. Passing the route
/// **without** a leading slash is the shell-portable form: a
/// POSIX shell (git-bash / MSYS) rewrites a leading-slash
/// argument like `/day-planner` into a Windows path before
/// xtask runs, so `cargo xtask shot day-planner` works from
/// every shell while `cargo xtask shot /day-planner` only
/// works from PowerShell.
///
/// `name` is the screenshot file base name; absent, it is
/// derived from the route. `steps` are the raw `--step`
/// strings, run in order before the screenshots they precede.
///
/// # Errors
///
/// Returns an error when the route looks like a
/// shell-mangled filesystem path, when a step is malformed,
/// when a screenshot filename is invalid, or when Playwright fails.
/// The project supplies the running server origin and the directory
/// containing its Playwright installation.
pub fn shot(
    browser_root: &Path,
    out_dir: &Path,
    origin: &str,
    route: Option<&str>,
    name: Option<&str>,
    steps: &[String],
) -> Result<(), String> {
    let raw = route.unwrap_or("");
    if looks_like_mangled_path(raw) {
        return Err(format!(
            "route `{raw}` looks like a filesystem path, not a URL \
             route — a POSIX shell (e.g. git-bash) rewrote a \
             leading-slash route like `/day-planner` into a Windows \
             path before xtask saw it; pass the route without a \
             leading slash (`cargo xtask shot day-planner`), or omit \
             it to open the site root"
        ));
    }
    let route = normalize_route(raw);
    let base = name.map_or_else(|| base_name_for(&route), str::to_owned);

    let mut parsed = parse_steps(steps)?;
    // Guarantee at least one screenshot: a bare
    // `cargo xtask shot search` should still produce an
    // image. The empty label maps to `<base>.png` in the
    // runner.
    if !parsed.iter().any(|s| matches!(s, ShotStep::Shot { .. })) {
        parsed.push(ShotStep::Shot {
            label: String::new(),
        });
    }

    validate_filename(&base)?;
    for step in &parsed {
        if let ShotStep::Shot { label } = step
            && !label.is_empty()
        {
            validate_filename(label)?;
        }
    }

    let url = format!("{}{route}", origin.trim_end_matches('/'));
    let out_dir = std::path::absolute(out_dir)
        .map_err(|e| format!("resolve {}: {e}", out_dir.display()))?;
    let spec = build_spec(&url, &out_dir.to_string_lossy(), &base, &parsed);
    println!("Opening {url}");
    run_runner(browser_root, &spec.to_string())?;
    println!("Saved screenshots to {}", out_dir.display());
    Ok(())
}

fn validate_filename(name: &str) -> Result<(), String> {
    if name.is_empty()
        || matches!(name, "." | "..")
        || name.contains(['/', '\\', ':', '\0'])
    {
        return Err(format!("invalid screenshot filename: {name:?}"));
    }
    Ok(())
}

fn run_runner(browser_root: &Path, spec: &str) -> Result<(), String> {
    let mut child = Command::new("node")
        .current_dir(browser_root)
        .args(["--input-type=module", "--eval", include_str!("shot.mjs")])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to run Node for screenshot: {e}"))?;
    let written = child.stdin.take().ok_or("Node stdin unavailable").and_then(
        |mut stdin| {
            stdin
                .write_all(spec.as_bytes())
                .map_err(|_| "failed to send screenshot job to Node")
        },
    );
    let status = child
        .wait()
        .map_err(|e| format!("wait for screenshot runner: {e}"))?;
    if !status.success() {
        return Err(format!("shot runner failed: {status}"));
    }
    written.map_err(str::to_owned)
}

/// Detects a `route` that is actually an absolute filesystem
/// path rather than a URL path. This happens when a POSIX
/// shell (git-bash / MSYS) auto-converts a leading-slash
/// argument like `/day-planner` into a Windows path
/// (`C:/Program Files/Git/day-planner`) before xtask runs. A
/// real web route never carries a Windows drive-letter prefix
/// (`C:`) or a backslash, so either marks the mangled form.
fn looks_like_mangled_path(route: &str) -> bool {
    let bytes = route.as_bytes();
    let drive_prefixed =
        bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    drive_prefixed || route.contains('\\')
}

/// Normalise a route so it always begins with `/`. An
/// empty route becomes the site root `/`.
fn normalize_route(route: &str) -> String {
    if route.is_empty() {
        return "/".to_owned();
    }
    if route.starts_with('/') {
        route.to_owned()
    } else {
        format!("/{route}")
    }
}

/// Derive a screenshot base name from a normalised route.
/// `/` becomes `home`; otherwise the leading slash is
/// dropped and any remaining slashes become dashes
/// (`/foo/bar` → `foo-bar`).
fn base_name_for(route: &str) -> String {
    let trimmed = route.trim_matches('/');
    if trimmed.is_empty() {
        "home".to_owned()
    } else {
        trimmed.replace('/', "-")
    }
}

/// Parse every raw `--step` string into a [`ShotStep`],
/// preserving order. The first malformed step aborts with
/// an error naming it.
fn parse_steps(raw: &[String]) -> Result<Vec<ShotStep>, String> {
    raw.iter().map(|s| parse_step(s)).collect()
}

/// Parse one `--step` string. Forms:
/// `type:<selector>=><text>`, `click:<selector>`,
/// `wait:<selector>`, `key:<key>`, `sleep:<ms>`,
/// `shot:<label>`.
///
/// The type step uses `=>` (not `=`) to separate selector
/// from text so a CSS attribute selector — which contains
/// `=`, e.g. `[aria-label="Search tasks"]` — does not get
/// split mid-selector.
fn parse_step(raw: &str) -> Result<ShotStep, String> {
    let (action, arg) = raw.split_once(':').ok_or_else(|| {
        format!("step `{raw}` is missing an action (expected `action:arg`)")
    })?;
    match action {
        "type" => {
            let (selector, text) = arg.split_once("=>").ok_or_else(|| {
                format!("type step `{raw}` needs `selector=>text`")
            })?;
            non_empty(selector, raw, "selector").map(|selector| {
                ShotStep::Type {
                    selector,
                    text: text.to_owned(),
                }
            })
        }
        "click" => non_empty(arg, raw, "selector")
            .map(|selector| ShotStep::Click { selector }),
        "wait" => non_empty(arg, raw, "selector")
            .map(|selector| ShotStep::Wait { selector }),
        "key" => non_empty(arg, raw, "key").map(|key| ShotStep::Key { key }),
        "sleep" => {
            let ms = arg.parse::<u64>().map_err(|_| {
                format!("sleep step `{raw}` needs a millisecond count")
            })?;
            Ok(ShotStep::Sleep { ms })
        }
        // A label may legitimately be empty (→ `<base>.png`).
        "shot" => Ok(ShotStep::Shot {
            label: arg.to_owned(),
        }),
        other => Err(format!("unknown step action `{other}` in `{raw}`")),
    }
}

/// Reject an empty argument with a message naming both the
/// offending step and what kind of argument was expected
/// (`what` is e.g. "selector" or "key").
fn non_empty(arg: &str, raw: &str, what: &str) -> Result<String, String> {
    if arg.is_empty() {
        Err(format!("step `{raw}` has an empty {what}"))
    } else {
        Ok(arg.to_owned())
    }
}

/// Serialise one step to the JSON shape `scripts/shot.mjs`
/// consumes. The `kind` tag selects the branch there.
fn step_to_json(step: &ShotStep) -> Value {
    match step {
        ShotStep::Type { selector, text } => {
            json!({ "kind": "type", "selector": selector, "text": text })
        }
        ShotStep::Click { selector } => {
            json!({ "kind": "click", "selector": selector })
        }
        ShotStep::Wait { selector } => {
            json!({ "kind": "wait", "selector": selector })
        }
        ShotStep::Key { key } => json!({ "kind": "key", "key": key }),
        ShotStep::Sleep { ms } => json!({ "kind": "sleep", "ms": ms }),
        ShotStep::Shot { label } => {
            json!({ "kind": "shot", "label": label })
        }
    }
}

/// Build the full job spec passed to the runner: the URL
/// to open, the output directory, the file base name, and
/// the ordered steps.
fn build_spec(
    url: &str,
    out_dir: &str,
    base: &str,
    steps: &[ShotStep],
) -> Value {
    json!({
        "url": url,
        "outDir": out_dir,
        "baseName": base,
        "steps": steps.iter().map(step_to_json).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_names_must_stay_inside_output_directory() {
        for name in ["", ".", "..", "../escape", r"..\escape", "C:escape"] {
            assert!(validate_filename(name).is_err(), "{name}");
        }
        assert!(validate_filename("task-details").is_ok());
    }

    #[test]
    fn mangled_path_detects_windows_drive_prefix() {
        // git-bash rewrites `/day-planner` into this before
        // xtask ever runs.
        assert!(looks_like_mangled_path("C:/Program Files/Git/day-planner"));
    }

    #[test]
    fn mangled_path_detects_backslash() {
        assert!(looks_like_mangled_path("foo\\bar"));
    }

    #[test]
    fn mangled_path_allows_a_normal_route() {
        for ok in ["day-planner", "/search", "/foo/bar", "", "/"] {
            assert!(
                !looks_like_mangled_path(ok),
                "{ok:?} should not look mangled"
            );
        }
    }

    #[test]
    fn normalize_route_adds_leading_slash() {
        assert_eq!(normalize_route("search"), "/search");
    }

    #[test]
    fn normalize_route_keeps_existing_slash() {
        assert_eq!(normalize_route("/search"), "/search");
    }

    #[test]
    fn normalize_route_empty_becomes_root() {
        assert_eq!(normalize_route(""), "/");
    }

    #[test]
    fn base_name_for_root_is_home() {
        assert_eq!(base_name_for("/"), "home");
    }

    #[test]
    fn base_name_for_simple_route() {
        assert_eq!(base_name_for("/search"), "search");
    }

    #[test]
    fn base_name_for_nested_route_uses_dashes() {
        assert_eq!(base_name_for("/foo/bar"), "foo-bar");
    }

    #[test]
    fn parse_type_step_splits_selector_and_text() {
        let step = parse_step("type:#q=>hello world").unwrap();
        assert_eq!(
            step,
            ShotStep::Type {
                selector: "#q".to_owned(),
                text: "hello world".to_owned(),
            }
        );
    }

    #[test]
    fn parse_type_step_keeps_equals_in_the_text() {
        // The `=>` delimiter splits selector from text, so
        // a value containing a plain `=` survives intact.
        let step = parse_step("type:#q=>a=b").unwrap();
        assert_eq!(
            step,
            ShotStep::Type {
                selector: "#q".to_owned(),
                text: "a=b".to_owned(),
            }
        );
    }

    #[test]
    fn parse_type_step_keeps_equals_in_the_attribute_selector() {
        // The motivating case: a CSS attribute selector
        // contains `=`. `=>` must not split inside it.
        let step =
            parse_step("type:[aria-label=\"Search tasks\"]=>milk").unwrap();
        assert_eq!(
            step,
            ShotStep::Type {
                selector: "[aria-label=\"Search tasks\"]".to_owned(),
                text: "milk".to_owned(),
            }
        );
    }

    #[test]
    fn parse_type_step_keeps_colon_in_the_selector() {
        // split_once(':') splits on the FIRST colon, so a
        // CSS pseudo-selector after the action keyword is
        // preserved.
        let step = parse_step("click:button:has-text(\"Add\")").unwrap();
        assert_eq!(
            step,
            ShotStep::Click {
                selector: "button:has-text(\"Add\")".to_owned(),
            }
        );
    }

    #[test]
    fn parse_wait_step() {
        assert_eq!(
            parse_step("wait:[data-testid=\"x\"]").unwrap(),
            ShotStep::Wait {
                selector: "[data-testid=\"x\"]".to_owned(),
            }
        );
    }

    #[test]
    fn parse_sleep_step() {
        assert_eq!(
            parse_step("sleep:300").unwrap(),
            ShotStep::Sleep { ms: 300 }
        );
    }

    #[test]
    fn parse_key_step() {
        // A keyboard step drives shortcut-triggered UI (e.g.
        // `?` opening the help overlay) that no selector can
        // reach.
        assert_eq!(
            parse_step("key:?").unwrap(),
            ShotStep::Key {
                key: "?".to_owned(),
            }
        );
    }

    #[test]
    fn parse_key_step_with_named_key() {
        assert_eq!(
            parse_step("key:Escape").unwrap(),
            ShotStep::Key {
                key: "Escape".to_owned(),
            }
        );
    }

    #[test]
    fn parse_key_step_with_empty_key_errors() {
        let err = parse_step("key:").unwrap_err();
        // The message must name "key", not "selector" — a
        // key step has no selector.
        assert!(err.contains("empty key"), "unexpected message: {err}");
    }

    #[test]
    fn step_to_json_key_shape() {
        let v = step_to_json(&ShotStep::Key {
            key: "?".to_owned(),
        });
        assert_eq!(v["kind"], "key");
        assert_eq!(v["key"], "?");
    }

    #[test]
    fn parse_shot_step_with_label() {
        assert_eq!(
            parse_step("shot:results").unwrap(),
            ShotStep::Shot {
                label: "results".to_owned(),
            }
        );
    }

    #[test]
    fn parse_shot_step_allows_empty_label() {
        assert_eq!(
            parse_step("shot:").unwrap(),
            ShotStep::Shot {
                label: String::new(),
            }
        );
    }

    #[test]
    fn parse_step_without_colon_errors() {
        assert!(parse_step("typehello").is_err());
    }

    #[test]
    fn parse_type_step_without_equals_errors() {
        assert!(parse_step("type:#q").is_err());
    }

    #[test]
    fn parse_type_step_with_plain_equals_only_errors() {
        // A lone `=` is not the `=>` delimiter, so this is
        // a type step missing its text separator.
        assert!(parse_step("type:#q=milk").is_err());
    }

    #[test]
    fn parse_step_with_empty_selector_errors() {
        let err = parse_step("click:").unwrap_err();
        assert!(err.contains("empty selector"), "unexpected message: {err}");
    }

    #[test]
    fn parse_sleep_step_with_non_numeric_errors() {
        assert!(parse_step("sleep:soon").is_err());
    }

    #[test]
    fn parse_unknown_action_errors() {
        assert!(parse_step("frobnicate:x").is_err());
    }

    #[test]
    fn parse_steps_preserves_order() {
        let raw = vec![
            "type:#q=>milk".to_owned(),
            "sleep:300".to_owned(),
            "shot:results".to_owned(),
        ];
        let parsed = parse_steps(&raw).unwrap();
        assert_eq!(parsed.len(), 3);
        assert!(matches!(parsed[0], ShotStep::Type { .. }));
        assert!(matches!(parsed[1], ShotStep::Sleep { ms: 300 }));
        assert!(matches!(parsed[2], ShotStep::Shot { .. }));
    }

    #[test]
    fn parse_steps_reports_first_bad_step() {
        let raw = vec!["shot:ok".to_owned(), "bogus".to_owned()];
        assert!(parse_steps(&raw).is_err());
    }

    #[test]
    fn step_to_json_type_shape() {
        let v = step_to_json(&ShotStep::Type {
            selector: "#q".to_owned(),
            text: "milk".to_owned(),
        });
        assert_eq!(v["kind"], "type");
        assert_eq!(v["selector"], "#q");
        assert_eq!(v["text"], "milk");
    }

    #[test]
    fn build_spec_carries_url_dir_base_and_steps() {
        let steps = vec![ShotStep::Shot {
            label: String::new(),
        }];
        let spec = build_spec(
            "http://127.0.0.1:5180/search",
            "/repo/target/shots",
            "search",
            &steps,
        );
        assert_eq!(spec["url"], "http://127.0.0.1:5180/search");
        assert_eq!(spec["outDir"], "/repo/target/shots");
        assert_eq!(spec["baseName"], "search");
        assert_eq!(spec["steps"].as_array().unwrap().len(), 1);
        assert_eq!(spec["steps"][0]["kind"], "shot");
    }
}
