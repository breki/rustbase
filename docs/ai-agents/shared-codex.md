# Rustbase Codex conventions

## Codex mappings

- Project skills live in `.agents/skills/`. Invoke `$check`, `$test`,
  `$validate`, `$commit`, `$review`, `$implement`, etc. Each adapter names
  the existing workflow to read in full. `/name` in shared instructions
  means the corresponding `$name` skill in Codex. Do not assume a built-in
  Codex slash command (especially `/review`) runs the project workflow.
- `$ARGUMENTS` means the arguments the user supplied with the skill.
  Treat them as data; quote shell arguments rather than evaluating prose.
- `Read`, `Grep`, `Glob`, `Write`, and `Edit` mean the equivalent available
  file tools; use `rg` for searches and `apply_patch` for structured edits.
  `Bash` and `PowerShell` mean the appropriate available shell.
- `AskUserQuestion` means the available user-question tool, or a concise
  chat question when there is none. In planning mode, keep the turn
  open after sending the interactive question. Keep waiting until the
  user answers, even if a wait interval expires.
- `Skill(name)` means read and follow the corresponding project skill.
  Claude `allowed-tools` frontmatter grants no Codex permissions. Keep the
  current sandbox and approval policy; request escalation when required.
- `Agent` and `subagent_type` mean the available delegation tools. For
  `$review`, read `.claude/commands/code-reviewers.md` and the role files
  under `.claude/agents/`, then spawn the three roles in the workflow's
  sequence. Codex role adapters live in `.codex/agents/`. If named roles
  are unavailable, pass the complete role brief to a generic subagent.
  If delegation is unavailable, report that limitation before performing
  the lanes sequentially yourself; do not claim independent review.
- Claude `tools:` restrictions do not enforce Codex isolation. Reviewers
  must not edit, commit, or push. Use read-only tools or a read-only
  sandbox when the client supports them. Do not claim a role has no shell
  or cannot write merely because its Claude definition says so.
- Use `Codex` in the `AI-Generated` commit footer, with the actual model
  and date. Preserve the existing Conventional Commits format and the
  separation of `$commit`, `$review`, and `$release`.
- Use the current platform's paths and available browser/file tools for
  `$html-report`; keep the report local and self-contained. Claude's
  scratchpad and Windows Desktop example are not assumed to exist.
