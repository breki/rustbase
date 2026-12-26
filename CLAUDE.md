# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code)
when working with code in this repository.

Codex enters through `AGENTS.md` and uses adapters for the same
workflows. Keep shared rules here; see `docs/ai-agents/codex.md`
for the Codex setup and tool mappings.

**IMPORTANT: The working directory is already set to the
project root. NEVER use `cd` to the project root or
`git -C <dir>` -- blanket permission rules cannot be
set for commands starting with `cd` or `git -C`, so
they require manual approval every time.**

@docs/ai-agents/shared-canon.md

## Project Overview

<!-- TODO: describe your project here -->

- **Stack**: Rust/Axum backend, Svelte 5/Vite frontend
- **Target platforms**: Windows, Linux, macOS

### Workspace Crates

| Crate | Purpose |
|-------|---------|
| `crates/rustbase` | Core library and CLI binary |
| `crates/rustbase-web` | Axum web server (optional) |
| `crates/rustbase-xtask` | Shared xtask gates, as a library published on crates.io (`docs/xtask-library.md`) |
| `crates/rustbase-updater` | Self-upgrade engine for apps updating from signed release tags, a library published on crates.io (`crates/rustbase-updater/README.md`) |
| `xtask` | Build automation (calls `rustbase-xtask`) |

The web crate is optional. For a CLI-only project,
follow these steps in order -- the ordering matters
because intermediate states leave the workspace
broken if reversed:

1. **Edit `Cargo.toml`** -- remove
   `"crates/rustbase-web"` from the workspace
   members list. Do this *first* so the next
   `cargo` invocation doesn't see a dangling member.
2. **Edit `xtask/Cargo.toml`** -- remove
   `"frontend"` from the `default` features.
   The four frontend gates leave `xtask validate`
   and its `[N/M]` count follows; no Rust edit is
   needed (see **Optional xtask features**).
   `validate` refuses to run until step 5 deletes
   `frontend/`.
3. **Edit `build.ps1`** -- prune the `frontend`
   and `e2e` subcommands plus any helpers they
   call.
4. **Edit `.claude/skills.json`** -- remove the
   `web-dev` skill entry (and any other
   frontend/E2E skill). It is *data*, not code, so
   no build step objects to a dangling `path` or a
   description advertising Axum/Svelte/Vite/
   Playwright the project no longer has -- and a
   stale skill description is exactly the kind of
   prose the compiler cannot find.
5. **Delete the now-unreferenced files**:
   - `crates/rustbase-web/`
   - `frontend/`
   - `e2e/`, `playwright.config.*`, `.ports`,
     `.ports.sample`
   - `scripts/e2e.sh`
   - `.mise.toml` (toolchain pin for Node /
     Playwright)
6. **Sweep the surviving prose.** Removing a
   subsystem strands its instructions in
   markdown, and nothing type-checks prose: grep
   `.claude/` and `CLAUDE.md` (and `llms.txt`,
   `README.md`, `docs/`) for the removed names
   (`frontend`, `e2e`, `playwright`, `svelte`,
   `vite`, `npm`) and confirm every surviving hit
   is deliberate. In practice the frontend
   assumptions in `.claude/commands/*.md` --
   `commit.md`'s `scripts/e2e.sh` step,
   `implement.md`'s frontend gates, `update-deps.md`'s
   whole npm phase -- all read as still-present until
   this sweep catches them.
7. **Run `cargo xtask validate`** to confirm the
   workspace still builds and tests pass.

`/template-sync` will then default these paths to
"skip" on future syncs since they no longer exist
locally.

## Build Commands

```bash
cargo xtask check             # type-check all targets (compiles tests, runs none)
cargo xtask validate          # every gate (see Definition of Done)
cargo xtask validate --skip <gate>  # leave a gate out (repeatable)
cargo xtask test [filter]     # tests only
cargo xtask test --ignored    # run #[ignore]-tagged tests
cargo xtask clippy            # lint (+ xtask: all features off, each alone)
cargo xtask doc               # rustdoc twice (public + private), links must resolve
cargo xtask canon-check       # claims canon prose makes: paths, xrefs, grants, width
cargo xtask records-check     # record files: ids unique and well-formed, refs resolve
cargo xtask scripts-check     # scripts/ files with a shebang staged executable
cargo xtask coverage          # coverage only (>=90%)
cargo xtask cleanup           # preview workspace build-cache cleanup
cargo xtask fmt [--check]     # format code (--check: read-only)
cargo xtask frontend-test [filters] [-- vitest opts]  # frontend unit tests
cargo xtask dupes             # code duplication check
cargo xtask audit             # security-advisory audit (RUSTSEC + npm)
cargo xtask deny              # offline licence/bans/sources gate (cargo-deny)
cargo xtask licenses          # THIRD-PARTY-LICENSES for a shipped binary
cargo xtask dep-age <eco> <pkg> [ver]  # one package's publish age
cargo xtask dep-age <eco> <pkg> --latest-aged  # newest ver past cooldown
cargo xtask dep-age-check [--base <ref>]  # cooldown-gate changed deps (vs HEAD or --base)
cargo xtask dep-preflight     # pin changed deps past cooldown pre-build
cargo xtask deploy            # deploy to remote (see docs/deployment.md)
cargo xtask deploy-setup      # one-time remote provisioning
cargo xtask sync-review <ds-path>        # committed history in both directions
cargo xtask backfeed-diff <ds-path>      # downstream feedback since watermark
cargo xtask backfeed-record <ds-path> --watermark <date>  # advance watermark
cargo xtask feedback-add --section <s> --title <t>  # append feedback entry
cargo xtask sync-candidates <last-synced>  # categorized sync delta, filtered
cargo xtask changelog add --kind <k> [--breaking] "text"  # insert [Unreleased] bullet
cargo xtask changelog infer-bump       # SemVer level [Unreleased] calls for
cargo xtask changelog promote --version <v> --date <d>  # date [Unreleased]
cargo xtask version-sync      # rewrite <!-- version: X --> sentinels in docs
cargo xtask verify-release-tag <tag>  # signed by a key in .github/release-signers?
cargo xtask todo <list|add|done> ...       # mechanical docs/todo.md edits
```

Never use raw `cargo test` or `cargo clippy` -- always
go through `xtask`.

The command files under `.claude/commands/` write
`cargo -q xtask ...` when they tell the agent to run one:
`-q` drops cargo's own compile progress (dozens of
`Compiling` lines after any change to `xtask/`) and leaves
the subcommand's output, stderr and exit status untouched.
Their `allowed-tools` grant both spellings.

### Frontend Development

```bash
cd frontend && npm install    # first time only
cd frontend && npm run dev    # dev server on :5173
cd frontend && npm run build  # production build to dist/
```

In dev mode, Vite proxies `/api` requests to the Axum
backend on port 3000. Run backend and frontend in
parallel:

1. `cargo run -p rustbase-web` (backend on :3000)
2. `cd frontend && npm run dev` (frontend on :5173)
3. Open http://localhost:5173

For production, build the frontend first, then serve
with the backend:
`cargo run -p rustbase-web -- --frontend frontend/dist`

**npm commands run from inside `frontend/`; `cargo xtask`
runs from anywhere.** npm must run inside `frontend/` (see
the `file:`-dependency trap below). The frontend gates find
the folder from the project root (`Config::frontend_dir` in
`xtask/src/helpers.rs`), not the shell's working directory,
so a lingering `cd frontend` does not hide them.

**A major JS bump that hits `ERESOLVE`: climb the ladder in
`/update-deps`, do not reset first.** npm compares the new
manifest against the existing tree and often emits a spurious
`ERESOLVE` (an inspector/sub-plugin the old major depended on
gets orphaned and its stale peer wins the resolve). Deleting
`frontend/node_modules` + `frontend/package-lock.json` fixes
that, but it also re-resolves every transitive to newest,
pulling many into the 14-day cooldown -- so it is the last
rung, after scoped single-package installs, a hand-edited
range and `--legacy-peer-deps`.

**Never add a `file:` npm dependency that resolves to the
repo root.** npm materializes it as a directory *junction*
on Windows (a symlink on Unix) -- e.g.
`node_modules/<root-pkg> -> <repo root>` -- which is the
reparse point a recursive delete (a worktree cleanup, `rm
-rf node_modules`) can follow straight into the main
checkout, taking `.git` with it. Such a dep also drags the
root package's whole dependency tree into the frontend
install. It resurrects unless cleared from **all three** npm
files (`package.json`, `package-lock.json`, and the hidden
`node_modules/.package-lock.json`). Related trap: run
`npm install` from **inside** `frontend/`, not
`npm --prefix frontend install` from the repo root -- the
latter resolves relative `file:` specifiers against the
caller's cwd and can re-anchor / re-create the junction.

### E2E Testing

First time on a machine, install the harness from the repo
root's lockfile (exact, cooldown-checked versions) and its
browser:

```bash
npm ci                           # root package-lock.json (Playwright)
npx playwright install chromium  # the only browser the config uses
```

The root lockfile is covered by the cooldown gate
(`dep-age-check`) but not by `cargo xtask audit`, which audits
`frontend/` only.

```bash
scripts/e2e.sh                   # free e2e ports + run tests
npx playwright test              # run all E2E tests
npx playwright test smoke        # filtered
npx playwright test --ui         # interactive UI mode
```

Playwright auto-starts its own backend and frontend on
**isolated e2e ports** (`3001` / `5174` by default), kept
separate from the dev server (`3000` / `5173`) so a run
never collides with -- or silently reuses -- a dogfooding
session. `scripts/e2e.sh` frees only those e2e ports and
leaves the dev servers running, and the e2e webServers run
with `reuseExistingServer:false` so a stale process on an
e2e port is replaced, not reused. `playwright.config.ts`
resolves the ports the same way `e2e.sh` does and pushes
them to both webServers, so a bare `npx playwright test`
(no `e2e.sh`) self-isolates identically.

**All four ports come from `.ports`** (copy from
`.ports.sample`): `backend_port` / `frontend_port` for dev,
`e2e_backend_port` / `e2e_frontend_port` for the harness;
each falls back to its default. `E2E_BACKEND_PORT` /
`E2E_FRONTEND_PORT` env vars override the e2e keys per
invocation. Because ports are machine-global, running two
worktrees -- or two rustbase-derived projects -- at once
requires giving each a **distinct four-port block** in its
own `.ports`; otherwise they collide and one project's e2e
run will free (stop) the other's server on the shared port.

**Every UI feature must have E2E tests** before the
task is marked as done. Type checking and unit tests
verify code correctness, not feature correctness.

**Stop dev servers before a full `cargo xtask validate`.**
A running dev server can starve the forked vitest workers
in the Frontend-test step (`Failed to start forks worker` /
worker-timeout), which are *environment* timeouts, not real
failures. If you see one, confirm it is a flake by
re-running `cargo xtask frontend-test` alone before treating
it as a regression.

### PowerShell Build Script

```powershell
.\build.ps1 validate      # cargo xtask validate
.\build.ps1 test          # tests only
.\build.ps1 e2e           # Playwright E2E tests
.\build.ps1 frontend      # npm build
.\build.ps1 build         # full build with all checks
.\build.ps1 deploy        # deploy to remote host
.\build.ps1 deploy-setup  # first-time remote provisioning
.\build.ps1 clean         # clean artifacts
```

## Collaboration

See the corresponding section in the shared canon.

## Test-Driven Development

See the corresponding section in the shared canon.

## Commits and releases

**All commits must go through the `/commit` skill.**
Never use `git commit` directly. No "Co-Authored-By",
no emoji. (The exceptions are `/release`, which makes one
direct bookkeeping commit for the version bump, and the
library's release procedure in `docs/xtask-library.md`, which
does the same for `rustbase-xtask`.)

**When git has no author identity, ask for it.** Do not
offer one inferred from earlier commits as the default: past
commits may use a different address than the operator wants
on this machine.

Committing and releasing are separate:

- **`/commit`** is a save-point. It updates the
  `CHANGELOG.md` `[Unreleased]` block and commits. It does
  **no reviewing by default** (see **Reviewing is its own process**
  below). It does **not** bump the version, touch
  `Cargo.lock`, or run `cargo xtask validate` -- multiple
  commits land between releases, and forcing each one to
  make a SemVer decision turns the version field into
  accounting rather than a description of what users run.
  `/commit` never runs `cargo xtask validate`; run it
  manually at your own shell when you want the full gate on a
  work-in-progress.
- **`/release`** is the sole version-bumper. It infers the
  bump from the accumulated `[Unreleased]` entries
  (`**BREAKING:**` or a non-empty `### Removed` -> major,
  `### Added` -> minor, else patch; override available),
  bumps `crates/rustbase/Cargo.toml`, promotes
  `[Unreleased]` to a dated section, runs the **release
  gates** (`cargo xtask validate`, plus a **cross-platform
  clippy** on another target and a **standalone `cargo xtask
  audit`** -- because `validate` lints only the current
  platform and its audit step degrades to a *warning* when
  the advisory DB is unreachable, so "Validate OK" alone
  guarantees neither), commits the bookkeeping, and creates
  an **annotated** tag (`git tag -a vX.Y.Z`; a lightweight
  tag is invisible to the deploy guard's `git
  describe --exact-match`). When the project tracks
  `.github/release-signers`, the tag is signed (`git tag -s`)
  and checked with `cargo xtask verify-release-tag` -- only
  there: the deploy guard below does not re-check it.
- **`cargo xtask deploy`** refuses to ship unless `HEAD`
  is on a `vX.Y.Z` annotated tag matching
  `crates/rustbase/Cargo.toml` and the working tree is
  clean -- so "publish to production" is tied to "cut a
  release" by the build, not by memory. Run `/release`
  first.

### Reviewing is its own process

`/review` owns the review procedure. Rustbase runs it on request.
Downstream projects can select a timing in `.rustbase-review`;
the supported choices are in `.claude/review-policy.md`.

The split is deliberate. Reviewing inside a commit makes every
save-point a multi-round session -- fixes need their own
commits, and the reviewers fire again on each -- and a
save-point should be cheap.

**The reviewers get an immutable target.** Reviewing a live
working tree means reviewing something that changes while they
read it, so `/review` writes a snapshot under `target/` and
every reviewer reads that.

**Another round only when the last one fixed a behaviour
defect.** Reviewers always find something, so the stopping rule
is agreement on what matters, not a clean sheet; a round's
fixes make the next round's findings, so the count flattens
well above zero. `/review` under **What earns another round**
has the conditions and the three-round cap.

## Definition of Done

A task is done only when all of the following hold -- not
just when the code compiles:

1. **Targeted tests** for the change are written and pass.
2. **Type-check** passes (`cargo xtask check`; svelte-check
   for frontend).
3. **Browser-verify** any UI change in a real browser.
   This is the most-violated rule in practice -- treat it as
   load-bearing; "tests pass" is not "the feature works".
4. **Self-review the diff** before committing.
5. **E2E tests** for UI features (`scripts/e2e.sh`).
6. **`cargo xtask validate`** passes (the umbrella gate).

`cargo xtask validate` checks:

1. **Formatting**: auto-fixed in place by default; pass
   `cargo xtask validate --check` for the read-only
   `cargo fmt --all -- --check` (use in CI or before
   partial staging, so an in-place rewrite does not sweep
   unrelated drift into the working tree)
2. **No warnings**:
   `cargo clippy --all-targets -- -D warnings`, then
   `xtask` again with every optional feature off and
   with each one alone
3. **All tests pass**: the Test step runs the `xtask` package's
   tests, and Coverage (item 4) runs every other crate's
4. **Coverage >= 90%**, and >= 85% in each file
5. **Code duplication <= 6%** pooled across the crates
   (duplicate lines over total lines) and <= 12% in any
   one crate (production code, tests excluded). Each
   crate is measured alone, so a copy between two crates
   is not counted, by design (`docs/xtask-library.md`).

   Items 4 and 5 default to `Thresholds::default()` in
   `crates/rustbase-xtask/src/lib.rs`; a project
   overrides them in `tasks_config()`
   (`xtask/src/helpers.rs`).
6. **Frontend format** (Prettier), auto-fixed by default
7. **Frontend type check** (svelte-check)
8. **Frontend duplication** (jscpd, threshold 6%)
9. **Frontend unit tests** (vitest)
10. **Licence gate** (`cargo xtask deny`; requires
    cargo-deny) -- offline licence/bans/sources check via
    cargo-deny over `deny.toml`. A disallowed licence, a
    banned crate, or a non-crates.io source fails it. Unlike
    the audit it needs no network, so a **missing cargo-deny
    is a hard error, not a warning** -- install it with
    `cargo install --locked cargo-deny`
11. **Security audit** (RUSTSEC + npm; `cargo xtask audit`) --
    a positive vulnerability fails; an unreachable advisory
    DB degrades to a warning
12. **Dependency cooldown** (`cargo xtask dep-age-check`) --
    fails when a dependency added or bumped since `HEAD` was
    published within the 14-day window, when it is a yanked crate
    version, or when its age cannot be checked (never a warning);
    unchanged lockfiles make it a no-op
13. **Canon claims** (`cargo xtask canon-check`) -- reads
    `CLAUDE.md`, `.claude/commands/` and `.claude/agents/`
    and fails on any of five things:
    - a backticked path under `crates/`, `xtask/`, `docs/`,
      `scripts/` or `.claude/` that does not exist;
    - a bold cross-reference introduced by "under" that names
      no heading and no bold lead (a `**...**` run opening a
      line);
    - in a command file with an `allowed-tools` line, an
      inline backticked `git` command no grant covers as a
      word prefix -- checked inside a prose quotation too, and
      per command of a chain. A file that only prints one for
      the operator says it has "no `git <sub>` grant", which
      exempts that subcommand file-wide;
    - prose past 80 columns;
    - a backlog ID (`rt-`/`aq-`/`fr-`) cited in no backlog
      (this check also reads `docs/`, except the reviewer
      logs, `template-feedback.md` and `docs/issues/`).

    Not seen: root files; path globs, `<placeholder>` paths
    and paths ending in `/`; paths a project exempts in
    `tasks_config()` (`xtask/src/helpers.rs`, each with a
    reason); backlog IDs in the `docs/` files excepted
    above; `git` in fenced
    blocks, in spans that wrap across lines, or after `$(`
    or a `VAR=` prefix (rt-2026-10-19-canon-git-check-gaps);
    width in tables, fences, frontmatter and 4-space-indented
    lines; `.claude/skills/` and the rest of `docs/`. A green
    gate says nothing about these
14. **Record files** (`cargo xtask records-check`) -- reads
    `docs/todo.md`, the three `docs/developer/*-log.md`
    reviewer logs and `docs/developer/template-feedback.md`
    (`Config::record_files`, overridden in `tasks_config()`,
    `xtask/src/helpers.rs`). Each entry opens with a `### <id>`
    heading; its fields are the `**Label:**` lines directly
    under it, and bold lines further down are prose. Fails on
    an id used twice across the files, an id that is not
    kebab-case starting with a letter (so a bare date is
    refused), a field label outside the known
    set (`Category`, `Summary`, `Source`, `Issue`, `Depends
    on`, `Supersedes`), and a `Depends on` or `Supersedes` id
    that names no entry. An id cited in prose is not checked,
    and a configured file that does not exist is skipped and
    named in the result
15. **Executable scripts** (`cargo xtask scripts-check`) --
    every file under `scripts/` that starts with `#!` must be
    staged as mode `100755` (the git index), since canon
    runs them by bare path (`/commit` runs `scripts/e2e.sh`)
    and the shell refuses a `100644` one with "permission
    denied" (exit 126). A
    file with no shebang (a sourced library) is exempt. With no
    `.git` in the project folder or above it (a source tarball)
    the gate reports itself skipped; inside a work tree any git
    failure fails it
16. **Doc links** (`cargo xtask doc`) -- rustdoc with
    `-D warnings`, twice: once public and once with
    `--document-private-items`, because each pass sees a
    class of broken link the other cannot

The frontend gates skip only when there is no frontend at
all. Without xtask's `frontend` feature they are not compiled
in, and `validate` refuses to run while `frontend/` exists; it
refuses too when `tasks_config()` (`xtask/src/helpers.rs`) sets
no `frontend_dir`, which would make them skip.
The dependency-cooldown gate runs **first**: it is a no-op on
unchanged lockfiles, and fails fast on a within-cooldown
dependency before anything compiles it. The static gates follow,
cheapest first: Fmt, Canon, Records, Scripts, Duplication,
Clippy, Doc, Deny, then the frontend static gates. The dynamic
gates come last: the frontend and Rust tests, Coverage, then
Audit, which needs the network. A failed step prints the single
command to re-run just that gate. `validate --skip <gate>` leaves a
gate out by name or subcommand and says so before the first step
and after the closing `Validate OK`; skipping Coverage still runs
every crate's tests, in a step in its place. On a
fresh full-stack checkout, run
`npm install` inside `frontend/` before `validate` -- the
frontend gates fail (rather than silently skipping) when
`frontend/` exists but its `node_modules` is not
installed.

## Semantic Versioning

Follow [Semantic Versioning 2.0.0](https://semver.org/):

- **MAJOR** -- breaking changes
- **MINOR** -- new features, backwards-compatible
- **PATCH** -- bug fixes, documentation, internal refactors

The version lives in `crates/rustbase/Cargo.toml` and is
the **single source of truth**. `/release` is the only thing
that changes it; it computes the bump from the accumulated
`[Unreleased]` CHANGELOG entries (see "Commits and
releases").

### Release settings

- Primary package `rustbase` and manifest `crates/rustbase/Cargo.toml`.
- Cross-target lint covers `x86_64-pc-windows-msvc`,
  `x86_64-unknown-linux-gnu`, and `aarch64-apple-darwin`.
- The operator pushes the tagged release when ready. A local
  `cargo xtask deploy` can use the release tag after verification.

## Skills

| Skill | Purpose |
|-------|---------|
| `/check` | Type-check all targets (compiles tests, runs none) |
| `/test` | Run tests with agent-friendly output |
| `/validate` | Full quality pipeline with stepwise progress |
| `/commit` | Save-point commit with CHANGELOG entry (no review, no version bump) |
| `/review` | Three reviewers in sequence, one lane each, against an immutable snapshot; commits nothing |
| `/issue` | Work a GitHub issue end to end: verify, plan, TDD, review, PR (needs `gh`) |
| `/rustbase-adopt` | Inventory a downstream and plan shared workflow and crate adoption |
| `/handoff` | Write a handoff for a fresh coding session |
| `/docs-audit` | Audit the project documentation corpus |
| `/backlog-report` | Report open work from the project backlog and issue tracker |
| `/ask` | Re-put the last decision raised in prose as a structured question |
| `/rundown` | Grouped one-line rundown of the session, ending with what is open |
| `/short` | Restate the reply above in under 40 words |
| `/release` | Cut a SemVer release: bump the version, promote `[Unreleased]`, validate, commit, and tag |
| `/retrospect` | Workflow retrospective (Efficiency / Quality / Speed / Cleanup). Invoked automatically by `/commit`; also callable manually mid-session |
| `/todo` | Capture a work item into `docs/todo.md` (no implementation) |
| `/implement` | Plan + implement a captured item; keeps a working `docs/issues/<slug>.md` until done |
| `/update-deps` | Upgrade third-party deps (Rust + frontend) to the newest versions outside the 14-day cooldown |
| `/security-upgrade` | Patch what `cargo xtask audit` flags through the `.dep-age-allow` waiver, then assess whether production is exposed |
| `/simplify` | Review changed code for quality |
| `/architect` | Project overview and architecture guide |
| `/web-dev` | Axum, Svelte 5, Vite, Playwright patterns |
| `/html-report` | Produce a self-contained local HTML report from the in-repo template (never a cloud Artifact) |
| `/template-improve` | Log feedback for the rustbase template |
| `/template-sync-review` | Review both directions, save decisions and propose a plan |
| `/template-sync` | Sync upstream template changes |
| `/template-backfeed` | Apply downstream feedback back into this template (template repo only) |

## Optional xtask features

`xtask` groups its optional commands into Cargo features,
all on by default:

| Feature | Commands |
|-|-|
| `frontend` | the four `frontend-*` gates and commands, from the library's `frontend` feature |
| `deploy` | `deploy`, `deploy-setup` |
| `template-tools` | `sync-candidates`, `feedback-add`, `backfeed-*`, `sync-review` (`/template-sync`, `/template-improve`, `/template-backfeed`) |
| `clean-cache` | `cleanup` |

A project drops a group by removing it from `default` in
`xtask/Cargo.toml`. The group's modules, subcommands and
`validate` steps compile out together, and `[N/M]` counts
only the steps left. Each group's helpers live in its own
modules, so nothing is left behind as dead code. A derived
project keeps `template-tools`: `/template-sync` and
`/template-improve` run its commands.

`cargo xtask clippy` checks that no group leaves dead code
behind: after the workspace pass it lints `xtask` with every
feature off and with each feature alone. A helper that only
one group uses but that sits outside it fails the all-off
pass. A group that needs another fails when it runs alone.

A shared gate goes into the library's list,
`step::standard` (`crates/rustbase-xtask/src/step.rs`), which
also fixes the order, and its subcommand into `cli::LibCommand`
(`crates/rustbase-xtask/src/cli.rs`), which `xtask`'s
`XCommand` flattens in. A shared gate behind a library feature
stays out of that list. The shared validation runner places
`frontend::steps` after Deny when the frontend feature is on.
A project's own gate returns a `Step`
(`Step::new(name, cmd, closure)`). Its `XCommand` variant
runs the gate directly and `validate::Plan::after_fmt` places
it in validation. An optional gate also takes
`#[cfg(feature = "<name>")]` in each place that names it:

- the feature in `[features]` of `xtask/Cargo.toml`;
- its `mod` line in `xtask/src/main.rs`;
- its `XCommand` variant and `match` arm there;
- its entry, and its `use`, in `xtask/src/validate.rs`.

## CI test caches

The test job saves compiled files to speed up small builds. If native
artifacts crowd out the test run or take longer to restore than to
rebuild, cache only Cargo's registry and Git downloads. Remove
`target` from the test cache and change both the key and restore
prefix so old archives stay unused. See the test job in
`.github/workflows/ci.yml` for the matching profile settings.

## Supply-chain hygiene

Use the shared supply-chain guidance. This workspace has Rust and npm
dependencies. Its audit timeout and cooldown allowance variables are
`RUSTBASE_AUDIT_TIMEOUT_SECS` and `RUSTBASE_DEP_AGE_ALLOW`.
