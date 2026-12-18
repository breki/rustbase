# Review timing

The project selects its policy in `.rustbase-review` at its repository
root. The file contains one policy name. Trim surrounding whitespace.
An absent file selects `manual`. If a present file is unreadable or has
an unknown value, stop before changing the index or release files.

All policies use the project's `/review` entry point, which loads the
shared review procedure and the project's verification requirements.

| Policy | Commit workflow | Release workflow |
|---|---|---|
| `manual` | On explicit request | On explicit request |
| `before-commit` | Review pending changes against HEAD before staging | — |
| `after-commit` | Review the new commit before reporting completion | — |
| `before-release` | — | Review the candidate before version or changelog edits |

## Before commit

Once there is a pending change to commit, run `/review HEAD` before
updating the changelog or staging more files. Resolve required review
stages and any pending user choices. Read status and both diffs again
before choosing what to commit, since review can edit the tree.

## After commit

Review against the parent of the new commit once the worktree and index
are clean. If unrelated pending changes remain or the commit has no
parent, report that the review is pending and give the reason. Keep the
original commit intact. Leave fixes for a separate follow-up commit
after the user has seen the result.

## Before release

After confirming the intended bump and before editing release files,
review the candidate against the last reachable annotated release tag.
If there is no such tag, ask for a review baseline before proceeding.
If review produces changes, stop and let the user land those separately
before retrying from a clean tree. Resolve required review stages and
any pending user choices before preparing the release.
