//! Committed history for a two-way template review.

use std::path::Path;
use std::process::Command;

use rustbase_xtask::{feedback::FEEDBACK_REL, sync::BACKFEED_LEDGER_REL};
use serde_json::{Value, json};

use crate::{backfeed, helpers::workspace_root};

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .current_dir(root)
        .env("GIT_NO_LAZY_FETCH", "1")
        .arg("--no-optional-locks")
        .args(args)
        .output()
        .map_err(|e| format!("cannot run git in {}: {e}", root.display()))?;
    if !output.status.success() {
        return Err(format!(
            "git {} in {} failed: {}",
            args.join(" "),
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout)
        .map_err(|e| format!("Git output is not UTF-8: {e}"))
}

fn revision(value: &str) -> Result<&str, String> {
    if matches!(value.len(), 40 | 64)
        && value.bytes().all(|b| b.is_ascii_hexdigit())
    {
        Ok(value)
    } else {
        Err("expected a full commit SHA for the review baseline".into())
    }
}

fn scaffold_base(marker: &str) -> Result<&str, String> {
    let mut template = false;
    let mut repo = None;
    let mut base = None;
    for line in marker.lines().map(str::trim) {
        if line.starts_with('[') {
            template = line == "[template]";
        }
        if !template || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let slot = match key.trim() {
            "repo" => &mut repo,
            "last-synced" => &mut base,
            _ => continue,
        };
        let value = value
            .trim()
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .ok_or("expected quoted fields in .template-sync.toml")?;
        if slot.replace(value).is_some() {
            return Err(format!(
                "duplicate {} in .template-sync.toml",
                key.trim()
            ));
        }
    }
    let repo = repo.ok_or("missing template repo")?.trim_end_matches('/');
    if repo.strip_suffix(".git").unwrap_or(repo)
        != "https://github.com/breki/rustbase"
    {
        return Err(
            "the downstream does not identify Rustbase as its template".into(),
        );
    }
    revision(base.ok_or("missing last-synced in .template-sync.toml")?)
}

fn changes(raw: &str) -> Result<Vec<Value>, String> {
    let mut fields = raw.split_terminator('\0');
    let mut rows = Vec::new();
    if !raw.is_empty() && !raw.ends_with('\0') {
        return Err("truncated Git change list".into());
    }
    while let Some(status) = fields.next() {
        let path = fields
            .next()
            .filter(|s| !s.is_empty())
            .ok_or("missing Git path")?;
        rows.push(json!({"status": status, "path": path}));
    }
    Ok(rows)
}

fn history(root: &Path, base: &str, head: &str) -> Result<Value, String> {
    let base = revision(base)?;
    git(root, &["merge-base", "--is-ancestor", base, head]).map_err(|e| {
        format!(
            "baseline {base} is unavailable or not an ancestor of {head}: {e}"
        )
    })?;
    let range = format!("{base}..{head}");
    let log = git(root, &["rev-list", &range, "--"])?;
    let diff = git(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-renames",
            "--ignore-submodules=none",
            "--name-status",
            "-z",
            &range,
            "--",
        ],
    )?;
    let commits = log.lines().map(revision).collect::<Result<Vec<_>, _>>()?;
    Ok(
        json!({"base":base, "head":head, "commits":commits, "changes":changes(&diff)?}),
    )
}

fn snapshot(
    upstream: &Path,
    downstream: &Path,
    name: &str,
    override_base: Option<&str>,
) -> Result<Value, String> {
    for root in [upstream, downstream] {
        if !git(root, &["rev-parse", "--show-prefix"])?
            .trim()
            .is_empty()
        {
            return Err(format!(
                "expected a repository root: {}",
                root.display()
            ));
        }
    }
    if upstream.canonicalize().map_err(|e| e.to_string())?
        == downstream.canonicalize().map_err(|e| e.to_string())?
    {
        return Err("supply a distinct downstream checkout".into());
    }
    let upstream_head = git(upstream, &["rev-parse", "HEAD"])?;
    let downstream_head = git(downstream, &["rev-parse", "HEAD"])?;
    let up = upstream_head.trim();
    let down = downstream_head.trim();
    let marker = git(
        downstream,
        &["show", &format!("{down}:.template-sync.toml")],
    )?;
    let ledger =
        git(upstream, &["show", &format!("{up}:{BACKFEED_LEDGER_REL}")])?;
    let feedback =
        git(downstream, &["show", &format!("{down}:{FEEDBACK_REL}")])?;
    let review = backfeed::review_feedback(&ledger, name, &feedback);
    let base = override_base.or(review.downstream_head.as_deref())
        .ok_or("no downstream-head in the ledger: supply --downstream-base with a reviewed commit SHA")?;
    let headers: Vec<_> = review
        .entries
        .iter()
        .filter_map(|entry| entry.lines().next())
        .collect();
    Ok(json!({
        "project": name,
        "incoming": history(upstream, scaffold_base(&marker)?, up)?,
        "outgoing": history(downstream, base, down)?,
        "recorded_downstream_head": review.downstream_head,
        "watermark": review.watermark,
        "feedback_headers": headers,
    }))
}

pub(super) fn run(
    path: &str,
    name: Option<&str>,
    base: Option<&str>,
) -> Result<(), String> {
    let name = backfeed::downstream_name(path, name);
    let result = snapshot(&workspace_root(), Path::new(path), &name, base)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn reads_only_the_scaffold_marker_from_a_rustbase_project() {
        let marker = format!(
            r#"
            [template]
            repo = "https://github.com/breki/rustbase.git"
            created-from = "old"
            last-synced = "{SHA}"
            last-synced-version = "0.19.0"
        "#
        );
        assert_eq!(scaffold_base(&marker).unwrap(), SHA);
        assert!(scaffold_base(&marker.replace("breki", "other")).is_err());
        assert!(scaffold_base(&marker.replace(SHA, "HEAD")).is_err());
        assert!(
            scaffold_base(&marker.replace("last-synced =", "created-from ="))
                .is_err()
        );
        assert!(
            scaffold_base(&format!("{marker}\nlast-synced = \"{SHA}\""))
                .is_err()
        );
    }

    #[test]
    fn reviews_both_histories_without_reading_uncommitted_markers() {
        let root = std::env::temp_dir()
            .join(format!("sync-review-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let upstream = root.join("upstream");
        let downstream = root.join("downstream");
        let commit = |repo: &Path| {
            git(repo, &["add", "."]).unwrap();
            git(
                repo,
                &[
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                    "-c",
                    "commit.gpgSign=false",
                    "commit",
                    "-qm",
                    "fixture",
                ],
            )
            .unwrap();
            git(repo, &["rev-parse", "HEAD"]).unwrap().trim().to_owned()
        };
        for repo in [&upstream, &downstream] {
            std::fs::create_dir_all(repo.join("docs/developer")).unwrap();
            git(repo, &["init", "-q"]).unwrap();
        }
        std::fs::write(upstream.join("README.md"), "base").unwrap();
        let base = commit(&upstream);
        let marker = downstream.join(".template-sync.toml");
        std::fs::write(&marker, format!(
            "[template]\nrepo = \"https://github.com/breki/rustbase\"\nlast-synced = \"{base}\"\n"
        )).unwrap();
        std::fs::write(
            downstream.join(FEEDBACK_REL),
            "### tf-2026-12-25-example -- Example\n",
        )
        .unwrap();
        let recorded = commit(&downstream);
        std::fs::write(upstream.join(BACKFEED_LEDGER_REL), format!(
            "[app]\nwatermark = \"2026-12-25\"\ndownstream-head = \"{recorded}\"\n"
        )).unwrap();
        let up = commit(&upstream);
        std::fs::write(downstream.join("local.rs"), "unlogged improvement")
            .unwrap();
        let local = commit(&downstream);
        git(
            &downstream,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{up},.rustbase"),
            ],
        )
        .unwrap();
        git(
            &downstream,
            &[
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "commit",
                "-qm",
                "pin",
            ],
        )
        .unwrap();
        git(&downstream, &["config", "diff.ignoreSubmodules", "all"]).unwrap();
        let down = git(&downstream, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_owned();
        std::fs::write(&marker, "uncommitted").unwrap();
        let result = snapshot(&upstream, &downstream, "app", None).unwrap();
        assert_eq!(result["incoming"]["commits"], json!([up]));
        assert_eq!(result["outgoing"]["commits"], json!([down, local]));
        assert_eq!(result["outgoing"]["changes"][0]["path"], ".rustbase");
        assert_eq!(result["outgoing"]["changes"][1]["path"], "local.rs");
        assert_eq!(
            result["feedback_headers"],
            json!(["### tf-2026-12-25-example -- Example"])
        );
        assert!(snapshot(&upstream, &downstream, "missing", None).is_err());
        assert!(snapshot(&upstream, &downstream, "app", Some(SHA)).is_err());
        let empty =
            snapshot(&upstream, &downstream, "missing", Some(&down)).unwrap();
        assert_eq!(empty["outgoing"]["commits"], json!([]));
        assert_eq!(std::fs::read_to_string(marker).unwrap(), "uncommitted");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn preserves_odd_paths_and_rejects_truncated_changes() {
        let rows = changes("M\0a\tb\0D\0old\nname\0").unwrap();
        assert_eq!(rows[0]["path"], "a\tb");
        assert_eq!(rows[1]["status"], "D");
        assert_eq!(rows[1]["path"], "old\nname");
        assert!(changes("M\0a").is_err());
        assert!(changes("M\0").is_err());
        assert_eq!(changes("").unwrap(), Vec::<Value>::new());
    }
}
