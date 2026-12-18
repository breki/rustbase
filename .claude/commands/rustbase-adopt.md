---
description: Plan a downstream migration to shared Rustbase workflows and crates
---

# Adopt Rustbase in a downstream project

Use the downstream path the operator supplied. If invoked inside a
downstream, use that repository root. Ask for the target if invoked from
Rustbase without a downstream path. Identify the Rustbase checkout that
supplies this workflow and keep those two roots distinct. Read the
downstream project instructions, status, and declared divergences first.

## Inventory and decide

Identify the current template baseline or gitlink and the intended
Rustbase revision. Compare the downstream tree against that revision,
including tracked and pending additions. Inventory instructions, commands,
skills, reviewer roles, hooks, and backlog entries. Include entry points
already forwarded to the pin and deliberate omissions.

Classify each item as shared, shared with local inputs, or project-owned.
Cite the equivalent upstream source and any local behavior that must
survive. A matching name is insufficient evidence to delete a file.
Keep aliases, permissions, review timing, verification, release settings,
and local backlog entries with the downstream. Read
`docs/ai-agents/adoption-examples.md` in the Rustbase checkout for examples.

## Audit crates in both directions

1. **Adopt published crates.** Compare downstream manifests, lockfiles,
   features, call sites, and copied modules against Rustbase's published
   libraries. Start with `rustbase-xtask` and `rustbase-updater`. Record
   the requirement and resolved version for an existing dependency.
   Classify missing adoption as a direct replacement, an adapter or
   migration, or code that should stay local. For each proposal, name
   the compatible published version, cooldown and feature requirements,
   local extension points, and the tests needed before removing a copy.
   Check the installed API and behavior against the published revision.
   Use `docs/xtask-library.md` for the xtask migration procedure and
   `crates/rustbase-updater/README.md` for the updater adapter contract.
2. **Look for code to share.** Inspect local extensions, patches, and
   related implementations or needs in other downstreams. Recommend
   keeping each candidate local, extending an existing shared crate, or
   proposing a new crate. A new crate proposal names concrete consumers,
   the proposed API and extension points, dependencies, platforms,
   migration and compatibility tests, and an owner and release plan.
   Record uncertain reuse as a hypothesis. Ask before filing a proposal,
   extracting code, changing a shared API, or publishing.

The Git pin supplies agent workflows. Compiled reuse goes through
versioned Cargo dependencies. Check build behavior separately from the
workflow pin and preserve the downstream package and release boundaries.

## Preview and apply

Present one inventory table naming each item, evidence, ownership, and
action, plus a crate table covering both directions of reuse. Show which
files and local behaviors would change, which duplicates would be removed,
and which decisions or follow-ups remain. Wait for the operator to approve
the selected scope before editing either repository.

Use the pin arrangement in `docs/ai-agents/shared-review.md`. Record
a reachable, reviewed Rustbase commit and the canonical remote. Keep
the downstream review policy explicit, preserve its local entry points,
and use the resolved checkout as the execution root for its commands.
Move shared content upstream before removing the downstream copy. Delete
only confirmed duplicates after their replacements are wired up. Update
template-sync guidance so a later sync does not restore removed copies.

## Verify and feed back

Check a fresh checkout with the pin initialized. Verify Claude and Codex
discovery, matching links, the missing and stale pin failures, and that
both Stop hooks target the consuming worktree. Run the downstream's
read-only validation and the product checks required by its instructions.
For crate migrations, compare the effective features, public behavior, and
failure paths. Exercise setup, validation, and rollback of the pin without
changing the unrelated checkout. Report checks that could not run.

Record only decisions that would change the next migration. With approval,
add a short example in Rustbase or capture a follow-up through the project's
existing feedback or issue workflow. Keep downstream-only details there.
