# Pinned agent tooling

The pilot pins a Rustbase checkout at `.rustbase/` with a Git submodule.
Run `git submodule update --init .rustbase` from the downstream
repository after cloning or changing its pin.

For the first enrollment, add the canonical remote after approving the
preview, check out the agreed Rustbase commit in the submodule, and
record that gitlink in the consuming project.

```bash
git submodule add --name rustbase-agent-tooling \
  https://github.com/breki/rustbase.git .rustbase
```

The consumer can check `git submodule status -- .rustbase` before using
shared instructions or hooks. A leading space means the checkout matches
the recorded pin. A missing entry, a failure, or another status prefix
requires repairing the checkout before the shared workflow runs.

Use `/rustbase-adopt` to decide what should use the pin and what stays
with the downstream. The same workflow audits published crate adoption
and records candidates for future shared code.

The project keeps one review timing name in `.rustbase-review` and
its own verification requirements in its project instructions.
Rustbase owns the timing definitions and the review procedure. A pin
change updates the shared files, while the review timing is selected
by the same project-owned file.

Import `docs/ai-agents/shared-canon.md` from the pinned checkout in
the project's `CLAUDE.md`. In `AGENTS.md`, instruct Codex to read that
file and `docs/ai-agents/shared-codex.md` within the pin.

Downstream Claude command entry points read their counterparts in
`.rustbase/.claude/commands/`. Codex skills use the same local entry
points. Keep the local discovery names, tool grants, and supported
capabilities in the consuming project. Local reviewer definitions
can point to the briefs under `.rustbase/.claude/agents/`.

Run shared workflows in the downstream workspace. The project owns
its architecture, command capabilities, native or browser checks,
release targets and manifest, and the settings it supplies to the
shared procedures.

Register the Claude Stop hook at `.rustbase/.claude/hooks/stop-check.sh`
and the Codex wrapper at `.rustbase/scripts/codex-stop-check.sh` in the
downstream settings. The pinned scripts run validation in the consuming
workspace.

The review policy is in `.claude/review-policy.md` within the pinned
checkout. Keep the two workflows and the policy on the same revision.
If the checkout is missing, initialize it before using the workflows.

For a local pilot, Git can clone the Rustbase checkout from a local
path. Record the canonical upstream URL in `.gitmodules` and make the
pinned commit reachable from that URL before sharing the downstream
branch. Roll back by restoring the previous submodule pin and running
the same initialization command.
