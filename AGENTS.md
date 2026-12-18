# Codex project instructions

When you ask the user a question, stop and wait for their answer.
Do not choose an option, infer consent from silence, or use a timeout
to proceed. Do not continue work that depends on the answer.

Read `CLAUDE.md` in full before working in this repository. It is the
shared source for architecture, coding standards, TDD, quality gates,
dependency cooldown, commits, releases, and collaboration conventions.
Read it separately from this file: it exceeds Codex's default project
instruction size limit.
Read `docs/ai-agents/shared-canon.md` in full as well. Follow the project
rules with the Codex mappings
below; system, developer, and explicit user instructions take precedence.

## Codex mappings

Read `docs/ai-agents/shared-codex.md` for the shared tool and workflow mappings.

## Validation

`.codex/hooks.json` runs `scripts/codex-stop-check.sh`, which adapts the
shared `.claude/hooks/stop-check.sh` to Codex's JSON output protocol.
Both run fmt-check, clippy, rustdoc, and tests for changed Rust files.
The hook is a fast subset; full validation remains `cargo xtask validate`.
If the client cannot run hooks, run the fast subset explicitly after Rust
changes. See `docs/ai-agents/codex.md` for setup and verification.

Keep shared workflow changes in `CLAUDE.md` and `.claude/`; update Codex
adapters when adding, removing, or renaming commands, skills, or reviewers.
When pruning the web app, remove the Codex `web-dev` adapter too.
