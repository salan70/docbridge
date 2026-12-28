# Releasing

Only a maintainer releases. Merging a pull request publishes nothing.

## Release a version

1. Run `just release X.Y.Z`, open a pull request with the result, and merge it. During `0.x`, a feature or a breaking change bumps the minor version.
2. Dispatch the **Release vNext** workflow (`release-vnext.yml`) from `main` with that version.
3. Approve the `release` environment deployment.

The workflow publishes only after it has built, smoke-tested, attested, and re-checked every executable.

## Recover from a failure

- `prepare` or `build` failed: nothing was created. Fix the cause and dispatch again. If a job got no runner, wait for the **Rerun** workflow first.
- `publish` failed: check the release first. If it is published, do not delete it. If it is a draft, delete it with `gh release delete vX.Y.Z --yes` and dispatch again from the same commit. To release another commit, delete the tag first.
- A published release is wrong: release a higher version. Do not delete or edit the assets.

## Branch protection

`main` has these settings:

- A pull request is required, with `0` required approvals.
- The `ci` check must pass on an up-to-date branch.
- Only merge commits are allowed. "Require linear history" is off.
- Force pushes and branch deletion are blocked.
- Administrators cannot bypass the rules. To recover from a stuck state, relax a setting temporarily instead of force-pushing.

## Required configuration

The workflow needs a GitHub environment named `release`, restricted to `main`, with required reviewers. It needs no secret or variable.

## Infrastructure ownership

This page documents every setting that the workflows depend on, so a fork can reproduce them.
The maintainer keeps accounts, credentials, access, and expiry dates in private records.
Never copy those records, links to them, or credential values into this repository, its issues, or its pull requests.

If a change adds, renames, or stops using a secret, environment, or external account, update this page in the same pull request. The maintainer updates the private records before the merge.

## npm package

The npm package `docbridge` is deprecated. Never run `npm unpublish`.
If its settings still list the Trusted Publisher for `release-publish.yml`, remove it.
