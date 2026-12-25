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
rustbase-xtask = { version = "=0.5.0", features = ["clap"] }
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

The `whoholds` feature exposes the matching CLI command.
`browser-shot` exposes `shot::shot` for projects with
Node and Playwright installed. Pass it the Playwright workspace,
screenshot output directory, and origin of the running dev server.

## Cache cleanup

With 0.5.0, the `clean-cache` feature exposes `cargo xtask cleanup` through the
flattened library CLI. Run it without arguments to see the workspace's
build directories and the available tiers. Select a tier to preview
its scope and size. Add `--apply` to clean that one tier.

| Tier | Scope | Rebuild cost |
|---|---|---|
| `incremental` | Debug and release incremental state | Recreate compiler state on later builds |
| `coverage` | Dedicated `llvm-cov-target` directory | Rebuild instrumented artifacts |
| `package-debug` | Debug outputs for `--package NAME` | Rebuild that workspace package |
| `debug` | Host debug profile | Rebuild debug artifacts and dependencies |

```sh
cargo xtask cleanup
cargo xtask cleanup --tier package-debug --package my-app
cargo xtask cleanup --apply --tier incremental
```

Wait for active builds and validation to finish before applying a tier.
Release artifacts, unknown target directories, and scratch output
outside the selected scope stay available. Targets outside the
workspace and separate build directories are report-only. Applying a
tier requires Cargo metadata with matching target and build directories.
The coverage tier uses the default coverage target and build directories.
Starting in 0.5.1, the coverage gate groups reusable targets under
`llvm-cov-target` by compiler release, commit and host. Explicit
coverage directory overrides take precedence. The coverage tier
previews all recognized targets together and refuses to apply with
custom coverage paths.
On Windows a debug clean that would remove the running xtask prints a
standalone Cargo command to run after xtask exits.

**Migration from `clean-cache`.** Replace calls to that command with
`cargo xtask cleanup --apply --tier incremental`. Downstream projects
that still compile a local cleaner can remove its CLI variant, module,
and dispatch when upgrading to a library release with `cleanup`.
Keep the `clean-cache` feature name and enable
`rustbase-xtask/clean-cache` through the local feature. The shared
library handles the Windows-specific dependency.

## Licence

MIT. See `LICENSE`.
