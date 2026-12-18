//! Assemble and run the validation gates for a consuming workspace.

use std::path::Path;

use crate::cargo_test;
use crate::step::{self, Step};
use crate::tee::{OpenError, Tee};

use crate::Config;
#[cfg(feature = "frontend")]
use crate::frontend;

/// Workspace-specific choices for the shared validation runner.
#[derive(Default)]
pub struct Plan<'a> {
    /// Check formatting without rewriting source files.
    pub check: bool,
    /// Gate names or command names to skip for this invocation.
    pub skip: &'a [String],
    /// Gates omitted from this workspace's default pipeline.
    pub excluded: &'a [&'static str],
    /// Project-specific gates placed immediately after Rust formatting.
    pub after_fmt: Vec<Step>,
}

/// The library's standard gates (`step::standard`, which gives their
/// order), with the library's frontend gates after Deny (three static
/// ones, then the frontend tests, ahead of the Rust tests), less any
/// gate `skip` names; the skipped gates' names come back too. When
/// Coverage is skipped but Test is not, a `Test (workspace)` step takes
/// Coverage's slot and the Test gate goes too, unlisted: the stand-in
/// runs its tests. A name matching no gate, or a set leaving none, is
/// refused.
///
/// The `[N/M]` numbering follows whichever gates are compiled in.
///
/// # Errors
/// Returns an error when a skip name is unknown or no gates would run.
pub fn steps(
    cfg: &Config,
    plan: Plan<'_>,
) -> Result<(Vec<Step>, Vec<&'static str>), String> {
    let mut steps = step::standard(cfg, plan.check);
    #[cfg(feature = "frontend")]
    step::insert_after(
        &mut steps,
        step::names::DENY,
        frontend::steps(cfg, plan.check),
    )?;
    step::insert_after(&mut steps, step::names::FMT, plan.after_fmt)?;
    steps.retain(|step| !plan.excluded.contains(&step.name()));
    let skipped = skipped_gates(&steps, plan.skip)?;
    if skipped.contains(&step::names::COVERAGE)
        && !skipped.contains(&step::names::TEST)
    {
        // Coverage runs every crate's tests but xtask's, and the Test
        // gate runs xtask's. The stand-in runs them all, so it replaces
        // both. With Test skipped too, it is never added.
        if let Some(i) = step::position(&steps, step::names::COVERAGE) {
            steps[i] = workspace_tests(cfg.clone());
        }
        steps.retain(|s| s.name() != step::names::TEST);
    }
    steps.retain(|s| !skipped.contains(&s.name()));
    if steps.is_empty() {
        // It would end "Validate OK" having run nothing.
        return Err("--skip leaves out every gate; nothing to validate".into());
    }
    Ok((steps, skipped))
}

/// Every crate's tests, xtask's included, run where Coverage would
/// have run the rest.
fn workspace_tests(cfg: Config) -> Step {
    Step::new(WORKSPACE_TESTS, "test", move || {
        cargo_test::run(&cfg, cargo_test::Options::default())
            .map_err(|f| f.to_string())?;
        Ok(String::new())
    })
}

/// The step that stands in for Coverage when it is skipped.
const WORKSPACE_TESTS: &str = "Test (workspace)";

/// The names of the gates `skip` names, matched without case against
/// each gate's name or subcommand, in run order. A name matching no
/// gate is refused: a typo must not turn into a run that skipped
/// nothing. The gates are walked, keeping each that any name hits, so
/// `--skip coverage --skip Coverage` reports Coverage once.
fn skipped_gates(
    steps: &[Step],
    skip: &[String],
) -> Result<Vec<&'static str>, String> {
    let hit = |s: &Step, name: &str| {
        s.name().eq_ignore_ascii_case(name)
            || s.cmd().eq_ignore_ascii_case(name)
    };
    if let Some(name) = skip.iter().find(|n| !steps.iter().any(|s| hit(s, n))) {
        let gates: Vec<&str> = steps.iter().map(Step::cmd).collect();
        return Err(format!(
            "--skip {name}: no such gate (gates: {})",
            gates.join(", ")
        ));
    }
    Ok(steps
        .iter()
        .filter(|s| skip.iter().any(|n| hit(s, n)))
        .map(Step::name)
        .collect())
}

/// Run every gate except those `skip` names, printing one `[N/M]` line
/// each; a partial run names its skipped gates before the first step
/// and after a passing run's last line. `check` makes the format gates
/// read-only instead of fixing in place, for CI or before partial
/// staging, where a rewrite would sweep unrelated drift into the
/// working tree.
///
/// # Errors
/// Returns an error for an invalid pipeline, a held log lock, or a failed gate.
pub fn run(cfg: &Config, plan: Plan<'_>) -> Result<(), String> {
    // Opened first, so a failure at any later point reaches the log.
    let tee = open_log(&cfg.root)?;
    let result = (|| {
        // A frontend on disk must be checked: the feature on, and
        // `frontend_dir` set.
        frontend_feature_check(cfg!(feature = "frontend"), cfg)?;
        let (steps, skipped) = steps(cfg, plan)?;
        // Said first and last, so neither the head nor the tail of a
        // partial run reads as a full one.
        let names = skipped.join(", ");
        if !skipped.is_empty() {
            tee.println(&format!("Skipping: {names}"));
        }
        step::run_all(steps, &tee)?;
        if !skipped.is_empty() {
            tee.println(&format!("Partial run: skipped {names}"));
        }
        Ok(())
    })();
    record_failure(&tee, &result);
    result
}

/// `target/validate.log`. While a first run holds it, a second run is
/// refused: it could not write the log, which would keep the first
/// run's output, and a reader would take that as the second run's
/// result. Any other failure to open it warns and falls back to
/// terminal-only output, since the log is a side record.
fn open_log(root: &Path) -> Result<Tee, String> {
    match Tee::open(root, "validate") {
        Ok(tee) => Ok(tee),
        Err(OpenError::Held(path)) => Err(format!(
            "another validate is running in this checkout ({} is held); \
             wait for it to finish",
            path.display()
        )),
        Err(e) => {
            eprintln!("warning: {e}; this run is not logged");
            Ok(Tee::terminal())
        }
    }
}

/// Write a failure to the log as `main` prints it.
fn record_failure(tee: &Tee, result: &Result<(), String>) {
    if let Err(e) = result {
        tee.record(&format!("xtask error: {e}"));
    }
}

/// Refuse a frontend on disk that `validate` would not check: with the
/// `frontend` feature off its gates are compiled out, and with no
/// `frontend_dir` they skip. Looked for from `cfg.root` (in
/// `frontend/` when no folder is set), not the working directory.
fn frontend_feature_check(
    feature_on: bool,
    cfg: &Config,
) -> Result<(), String> {
    let dir = cfg.frontend_dir.as_deref().unwrap_or(Path::new("frontend"));
    if !cfg.root.join(dir).join("package.json").is_file() {
        return Ok(());
    }
    if !feature_on {
        return Err(format!(
            "{} exists but xtask's `frontend` feature is off, so validate \
             would run none of its gates -- add \"frontend\" to `default` \
             in xtask/Cargo.toml, or delete the folder",
            dir.display()
        ));
    }
    if cfg.frontend_dir.is_none() {
        return Err("frontend/ exists but tasks_config() sets no \
             frontend_dir, so its gates would skip -- add \
             `cfg.frontend_dir = Some(\"frontend\".into());` in \
             xtask/src/helpers.rs"
            .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{steps as plan_steps, *};

    fn steps(
        check: bool,
        skip: &[String],
    ) -> Result<(Vec<Step>, Vec<&'static str>), String> {
        let cfg = Config::for_project("test", std::path::PathBuf::new());
        plan_steps(
            &cfg,
            Plan {
                check,
                skip,
                ..Plan::default()
            },
        )
    }

    #[test]
    fn run_executes_the_selected_project_gate_and_logs_partial_run() {
        let root = crate::test_repo::empty_dir();
        let cfg = Config::for_project("consumer", root.0.clone());
        let skip: Vec<String> = steps(false, &[])
            .unwrap()
            .0
            .iter()
            .map(|step| step.cmd().to_owned())
            .collect();
        run(
            &cfg,
            Plan {
                check: true,
                skip: &skip,
                after_fmt: vec![Step::new("Project lint", "lint", || {
                    Ok("checked".into())
                })],
                ..Plan::default()
            },
        )
        .unwrap();
        let log = std::fs::read_to_string(cfg.root.join("target/validate.log"))
            .unwrap();
        assert!(log.contains("Project lint"), "{log}");
        assert!(log.contains("checked"), "{log}");
        assert!(log.contains("Partial run: skipped"), "{log}");
    }

    #[test]
    fn supports_jutros_extra_gates_and_omits_deny() {
        let cfg = Config::for_project("jutro", std::path::PathBuf::new());
        let (steps, _) = plan_steps(
            &cfg,
            Plan {
                excluded: &[step::names::DENY],
                after_fmt: vec![Step::new(
                    "Module size",
                    "module-size",
                    || Ok(String::new()),
                )],
                ..Plan::default()
            },
        )
        .unwrap();
        let formats = step::position(&steps, step::names::FMT).unwrap();
        assert_eq!(steps[formats + 1].cmd(), "module-size");
        assert!(step::position(&steps, step::names::DENY).is_none());
    }

    #[test]
    fn frontend_steps_follow_the_feature_and_sit_after_deny() {
        // The frontend gates are in the list exactly when the
        // feature compiles them in, so the `[N/M]` total counts
        // only gates that exist.
        let all = steps(false, &[]).unwrap().0;
        let names: Vec<&str> = all.iter().map(Step::name).collect();
        let deny = names.iter().position(|n| *n == step::names::DENY).unwrap();
        let first = names.iter().position(|n| n.starts_with("Frontend"));
        if cfg!(feature = "frontend") {
            assert_eq!(first, Some(deny + 1), "{names:?}");
        } else {
            assert_eq!(first, None, "{names:?}");
        }
    }

    fn names_without(skip: &[&str]) -> Vec<&'static str> {
        let skip: Vec<String> = skip.iter().map(|s| (*s).into()).collect();
        steps(false, &skip)
            .unwrap()
            .0
            .iter()
            .map(Step::name)
            .collect()
    }

    #[test]
    fn skip_leaves_the_named_gates_out_ignoring_case() {
        let names = names_without(&["coverage", "DUPLICATION"]);
        assert!(!names.contains(&step::names::COVERAGE), "{names:?}");
        assert!(!names.contains(&step::names::DUPLICATION), "{names:?}");
        assert!(names.contains(&step::names::CLIPPY), "{names:?}");
    }

    #[test]
    fn skip_also_matches_a_gate_by_its_subcommand() {
        let names = names_without(&["dupes"]);
        assert!(!names.contains(&step::names::DUPLICATION), "{names:?}");
    }

    #[test]
    fn skipping_every_gate_is_refused() {
        // A run with no gate would end "Validate OK" having run nothing.
        let all: Vec<String> = steps(false, &[])
            .unwrap()
            .0
            .iter()
            .map(|s| s.cmd().to_owned())
            .collect();
        let err = steps(false, &all).err().unwrap();
        assert!(err.contains("every gate"), "{err}");
    }

    #[test]
    fn skipping_an_unknown_gate_is_refused() {
        // A typo would otherwise skip nothing and read as a full run.
        let err = steps(false, &["covrage".into()]).err().unwrap();
        assert!(err.contains("covrage"), "{err}");
    }

    #[test]
    fn skip_tolerates_a_repeated_name_in_any_case() {
        let names = names_without(&["coverage", "Coverage"]);
        assert!(!names.contains(&step::names::COVERAGE), "{names:?}");
    }

    #[test]
    fn skip_reports_the_gates_it_removed_by_name() {
        let skip = ["COVERAGE".to_owned(), "dupes".to_owned()];
        let (_, skipped) = steps(false, &skip).unwrap();
        assert_eq!(
            skipped,
            [step::names::DUPLICATION, step::names::COVERAGE],
            "in run order, as the [N/M] lines name them"
        );
    }

    #[test]
    fn skipping_coverage_runs_every_crates_tests_once_in_its_place() {
        // Coverage is where the library runs the workspace's tests, so
        // a stand-in takes its slot. It runs xtask's tests too, so the
        // separate xtask step goes rather than running them twice.
        let full = names_without(&[]);
        let expected: Vec<&str> = full
            .iter()
            .filter(|n| **n != step::names::TEST)
            .map(|n| {
                if *n == step::names::COVERAGE {
                    WORKSPACE_TESTS
                } else {
                    n
                }
            })
            .collect();
        assert_eq!(names_without(&["coverage"]), expected);
    }

    #[test]
    fn skipping_coverage_and_the_xtask_tests_by_name_runs_no_rust_tests() {
        // The same as `--skip test`: one matching rule for name and
        // subcommand alike.
        let names = names_without(&["coverage", "Test (xtask only)"]);
        assert!(!names.contains(&WORKSPACE_TESTS), "{names:?}");
        assert!(!names.contains(&step::names::TEST), "{names:?}");
    }

    #[test]
    fn skipping_coverage_and_test_runs_no_rust_tests_and_keeps_dep_age_first() {
        // With Test skipped the stand-in is never added, and no step
        // lands ahead of Dep-age, which vets what the tests compile.
        let names = names_without(&["coverage", "test"]);
        assert_eq!(names.first(), Some(&step::names::DEP_AGE), "{names:?}");
        assert!(!names.contains(&WORKSPACE_TESTS), "{names:?}");
    }

    #[test]
    fn a_log_that_cannot_open_falls_back_to_the_terminal() {
        let root = std::env::temp_dir()
            .join(format!("xtask-validate-nolog-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("target"), "a file, not a dir").unwrap();
        let tee = open_log(&root);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(tee.unwrap().path(), None);
    }

    #[test]
    fn a_second_run_while_one_holds_the_log_is_refused() {
        // Its fallback would leave the first run's result in the log,
        // read as this run's.
        let root = std::env::temp_dir()
            .join(format!("xtask-validate-held-{}", std::process::id()));
        let first = Tee::open(&root, "validate").unwrap();
        let e = open_log(&root).unwrap_err();
        drop(first);
        let _ = std::fs::remove_dir_all(&root);
        assert!(e.contains("another validate is running"), "{e}");
    }

    #[test]
    fn a_failure_is_logged_as_main_prints_it() {
        let root = std::env::temp_dir()
            .join(format!("xtask-validate-log-{}", std::process::id()));
        let tee = Tee::open(&root, "validate").unwrap();
        record_failure(&tee, &Ok(()));
        record_failure(&tee, &Err("boom".into()));
        drop(tee);
        let log = std::fs::read_to_string(root.join("target/validate.log"));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(log.unwrap(), "xtask error: boom\n");
    }

    #[test]
    fn frontend_on_disk_needs_the_feature_and_the_folder_setting() {
        // Either gap leaves a real frontend unchecked: the feature off
        // compiles its gates out, and no `frontend_dir` makes them skip.
        // The frontend is found from the root, wherever validate runs.
        struct Gone(std::path::PathBuf);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let root = std::env::temp_dir()
            .join(format!("xtask-validate-fe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root); // a crashed earlier run's
        let _gone = Gone(root.clone());
        std::fs::create_dir_all(root.join("frontend")).unwrap();
        let mut cfg = Config::for_project("t", root.clone());
        assert!(frontend_feature_check(false, &cfg).is_ok(), "none on disk");
        std::fs::write(root.join("frontend/package.json"), "{}").unwrap();
        let err = frontend_feature_check(false, &cfg).unwrap_err();
        assert!(err.contains("`frontend` feature"), "{err}");
        let err = frontend_feature_check(true, &cfg).unwrap_err();
        assert!(err.contains("frontend_dir"), "{err}");
        cfg.frontend_dir = Some("frontend".into());
        assert!(frontend_feature_check(true, &cfg).is_ok());
        let err = frontend_feature_check(false, &cfg).unwrap_err();
        assert!(err.contains("`frontend` feature"), "{err}");
    }
}
