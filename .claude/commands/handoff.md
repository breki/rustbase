---
description: Write a self-contained handoff for a fresh coding session
---

# Write a handoff

The only write is the handoff document. Use the operator's output path
or the downstream's documented handoff path. If neither exists, create
a unique Markdown file in a writable local temporary directory. Ask
before replacing a file you did not create for this run.

Read the branch, worktree path, status, upstream state, and commits
from Git. Compare with the session's starting point when known.
Use the downstream's open issue notes and backlog, if it has them.
Use the transcript for decisions, failed attempts, external actions,
measurements, and checks that left no diff.

Write a document the next session can understand without this transcript.
Include the following sections.

- **Where things are** with the repository, worktree, branch, dirty
  state, and whether the relevant commits are on the upstream.
- **What shipped** with the result, why it mattered, and commit or issue
  references.
- **Standing decisions** with the reason and where they are recorded.
- **Open and next** with remaining work, blockers, and the next ready
  action.
- **Verification** with actual checks and results. Distinguish tests,
  dry runs, live checks, and unknown outcomes.
- **Pointers** with paths to reports, working notes, and artifacts.

Use the consuming project's rules and verification vocabulary. Omit
credentials and other secrets. Report the output path and end the handoff.
