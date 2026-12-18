# rustbase-xtask

Shared `cargo xtask` tooling for projects derived from the
[rustbase](https://github.com/breki/rustbase) template: the quality
gates (format, Clippy, tests, coverage, duplication, docs, licences,
security audit, dependency cooldown, canon and record checks) and the
helper commands (changelog, todo, version sync, third-party licence
file, release-tag check).

A project's own `xtask` crate depends on this library and keeps only
its CLI and its project-specific commands, so a fix to a gate reaches
every project as a dependency bump rather than a hand merge.

The defaults assume the rustbase layout (`docs/todo.md`, `.claude/`,
`CHANGELOG.md` in Keep a Changelog form). It is not meant as a
general-purpose xtask library.

## Use

```toml
# xtask/Cargo.toml
[dependencies]
rustbase-xtask = { version = "0.4", features = ["clap"] }
```

```rust,ignore
use rustbase_xtask::{Config, cli, validate};

// What differs between projects: names, paths, thresholds.
let cfg = Config::for_project("my-app", workspace_root);

// The library's subcommands, flattened into your own clap CLI and
// run with `cli::run(cmd, &cfg)`.
// Keep the project's `validate` CLI and delegate the pipeline.
validate::run(&cfg, validate::Plan {
    check: check_only,
    skip: &skip,
    ..validate::Plan::default()
})?;
```

The `clap` feature enables `cli`; leave it out if you write your own
CLI. The `frontend` feature (off by default) adds `frontend`: four
gates running the project's npm scripts in `Config::frontend_dir` --
`format` (or `format:check`, the read-only run under `--check`),
`check`, `dupes` and `test`, so the project defines all five -- for
`validate` to run after Deny, and their
`frontend-*` subcommands. The template's
[`xtask/`](https://github.com/breki/rustbase/tree/main/xtask) is the
reference wiring.

Pass the project's extra gates in `Plan::after_fmt` and omit
inapplicable standard gates with `Plan::excluded`. With
`project-checks`, `module_size::check` accepts per-language limits
and workspace-relative exclusions. The `lint` module checks clock
reads, mirrored Rust and TypeScript constants, and npm lockfile
integrity using paths and rules supplied by the consuming project.

The `template-tools` feature exposes `feedback-add` and
`sync-candidates` through the flattened CLI. Both operate on the
consuming workspace. For `feedback-add`, the feedback file needs
the template's Open divergences, Resolved, and Suggestions to
flow back to the template headings. A project with older dated
entries can add those headings above its existing history.
Fetch the template's branch as `template/main`
before running `sync-candidates`. Rustbase's own xtask records and
compares reviewed downstream feedback using `backfeed-record`
and `backfeed-diff`.

The `clean-cache` and `whoholds` features expose their matching CLI
commands. `browser-shot` exposes `shot::shot` for projects with
Node and Playwright installed. Pass it the Playwright workspace,
screenshot output directory, and origin of the running dev server.

## Licence

MIT. See `LICENSE`.
