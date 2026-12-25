# Downstream adoption decisions

These examples accompany `/rustbase-adopt`. Add a short example when a
migration reveals a distinction that would change the next decision.

| Example | Decision | Evidence to check |
|---|---|---|
| Keybred review timing and native desktop checks | Share the review procedure and keep the policy and evidence requirements local. | Keybred selects `before-commit` and requires native checks on affected platforms. |
| Bombyx reviewer hooks and VM onboarding | Share the Stop checks and reviewer briefs. Keep architecture and onboarding local. | The hook calls the consuming repo's gates. Onboarding depends on Bombyx VM and vault behavior. |
| Bombyx release verification | Share the release procedure when it can take the necessary inputs. Keep signing, archives, and VM checks in Bombyx. | Compare the release checklist and verify the actual signing and publication gates before deleting any local procedure. |
| A copied xtask gate | Compare with the published `rustbase-xtask` gate before replacing the local copy. Keep named local configuration and test gate parity. | Verify the locked version, features, options, failure behavior, and CI integration. |
| A self-updater for a different product | Use `rustbase-updater` only if its transaction engine fits. Keep release trust, download, activation, and recovery policy in the adapter. | Verify the app's signed-tag and archive contracts plus rollback on its supported platforms. |
| A downstream utility with a proposed second consumer | Prefer a small extension of an existing crate when the API belongs there. Propose a new crate only with a distinct boundary and a credible adoption plan. | Cite consumers, compare their requirements, and record tests, ownership, and release cost before extraction. |

See [desktop release and recovery checks](desktop-releases.md) for a
worked example of the adapter boundary.

## Inherited backlog entries

Keybred found 11 inherited items that duplicated Rustbase work during
its pilot. Before removing an entry, identify the upstream owner and
the corresponding open issue or backlog record. Check downstream
references, dependencies and any local acceptance criteria. Keep
downstream work with its own owner. Record the upstream references
and the removal in the adoption review.

Keybred's pin is documented in [the pilot][pilot]. Bombyx's adoption is
tracked in [the migration issue][bombyx]. Treat examples as evidence about
those projects and check each new target before applying the same choice.

[pilot]: https://github.com/breki/keybred/pull/12
[bombyx]: https://github.com/breki/bombyx/issues/199
