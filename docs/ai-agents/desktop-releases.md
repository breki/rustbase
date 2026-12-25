# Desktop release and update checks

Use this sequence for projects shipping desktop archives. Keybred's
[release workflow](https://github.com/breki/keybred/blob/1c7d84d2f24d47528622399aec1481163e90d56a/.github/workflows/release.yml)
provides the Linux and Windows example. The project owns its platform
list, signing policy and archive format.

## Verify the candidate

1. Run the release workflow manually on the candidate. Verify its
   commit SHA, quality gates and Clippy on each supported target.
   Build the packages and check the installed executable version.
   Keep publishing jobs restricted to tag pushes.
2. After the operator pushes the annotated tag, fetch the remote tag
   object into a separate ref. Check its type with `git cat-file -t`
   and peel it to a commit. Match the checkout and event commit.
   Require ancestry on `origin/main` and a verified commit signature
   from the GitHub commits API. Apply any additional project tag policy.
3. Build the locked Linux and Windows binaries on their target runners.
   Generate licence notices for the explicit application package and
   target. Include the project licence and the notices in each archive.
   Test archive integrity and run the extracted executable with
   `--version`. Record the source commit alongside each package.
4. Match both source records to the verified commit. Check the release
   notes and create or resume a draft for the expected tag. Compare
   the SHA-256 of each local archive with the uploaded asset digest.
   Keybred checks the remote tag's peeled commit again before
   publishing. For stricter verification, retain the tag object ID
   from the first fetch and compare both the object ID and the peeled
   commit on the final fetch. Stop on any mismatch.

## Test recovery in the desktop adapter

Keep release selection, trust policy, download limits, archive layout,
process locks and the launch health check in the application adapter.
Keybred verifies size and digest before opening a staged archive.
The adapter must identify the executable and its matching notices as
one installation and retain the prior pair through launch verification.

Test each supported platform with a disposable installation.

- Interrupt staging and restart. Verify the running installation stays
  usable and incomplete files cannot activate.
- Reject a bad digest, incorrect size or missing notices before replacing
  either installed file.
- Interrupt replacement and exercise recovery. Verify that the executable
  and licence notices belong to the same version after restart.
- Force a failed launch and verify restoration of both files. Check that
  a failed candidate stays blocked until an explicit retry.
- Confirm a successful launch retires the backup only after the health
  check and that an ordinary restart selects the new version.

See the [updater contract](../../crates/rustbase-updater/README.md) for
the shared transaction engine and its recovery state.
