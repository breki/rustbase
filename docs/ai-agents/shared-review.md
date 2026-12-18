# Shared review pilot

The pilot pins a Rustbase checkout at `.rustbase/` with a Git submodule.
Run `git submodule update --init .rustbase` from the downstream
repository after cloning or changing its pin.

The project keeps one review timing name in `.rustbase-review` and
its own verification requirements in its project instructions.
Rustbase owns the timing definitions and the review procedure. A pin
change updates the shared files, while the review timing is selected
by the same project-owned file.

The downstream Claude commands for commit and review read their
counterparts from `.rustbase/.claude/commands/`. The Codex skills use
the same downstream entry points. Run the workflows in the downstream
workspace. The shared checkout supplies the instructions, while the
downstream repository supplies the Git state, test commands, reviewer
configuration, and release inputs.

The review policy is in `.claude/review-policy.md` within the pinned
checkout. Keep the two workflows and the policy on the same revision.
If the checkout is missing, initialize it before using the workflows.

For a local pilot, Git can clone the Rustbase checkout from a local
path. Record the canonical upstream URL in `.gitmodules` and make the
pinned commit reachable from that URL before sharing the downstream
branch. Roll back by restoring the previous submodule pin and running
the same initialization command.
