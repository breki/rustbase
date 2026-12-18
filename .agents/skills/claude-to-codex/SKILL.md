---
name: claude-to-codex
description: "Add Codex support to an existing Claude Code repository while preserving its Claude workflows"
---

# Add Codex to a Claude Code repository

Use the repository the operator identifies, or the current project.
Read its instructions and Git status. Inventory project commands,
skills, hooks, and role briefs, and keep personal configuration and
memory outside the migration.

For a Rustbase downstream that wants to share the workflow pin, read
`.claude/commands/rustbase-adopt.md` in the Rustbase checkout. Use that
procedure to preview the adoption, verify the pin, and keep the target's
local rules. Keep the migration scoped to adding Codex unless the
operator also approves Claude, crate, or other project changes.

For a standalone Claude repository, add a short `AGENTS.md` with
its workspace layout, check and test commands, and verification limits.
Put Codex skills in `.agents/skills/` and link to the existing Claude
workflow bodies from their entry points. Keep the original names unless
the operator chooses another name or an actual collision requires it.
If naming choices require approval, identify the original name and
what it does, then wait for the operator's decision.

Map arguments, workflow calls, scratch paths, and reviewer roles to
the available Codex tools. Claude tool grants do not apply to Codex.
Preserve existing authorization boundaries and stop for unanswered
required questions. List any hook or reviewer behavior that needs a
native integration. Keep installed workflows discoverable when the
repo is opened from its root or a nested directory.

Check adapter names, links, expected skill discovery, and the project's
read-only checks. Report what you verified and any workflows that
still depend on unavailable tools.
