# Merging

A coding agent may merge a pull request that meets every condition below. If one is unmet or in doubt, the owner decides.

## Conditions for an agent

1. The author has write access, and the branch is in this repository, not in a fork.
2. `just merge-class <head>` prints `agent`.
3. `ci` passed on the head commit, which contains the current `main`.
4. An agent that did not write the change [reviewed](README.md#review-before-merge) that commit, and no P0 or P1 is open. After a later commit, the same reviewer checks the new head, unless the commit only merges `main` without a conflict.
5. The change stays within what the owner asked for, in person or in an issue that the owner accepted.

Record the class, the reviewed commit, and the review result in the pull request. Then merge the exact head that you checked:

```sh
gh api -X PUT repos/{owner}/{repo}/pulls/<number>/merge -f merge_method=merge -f sha=<head>
```

If `main` moved, merge it into the branch and check the conditions again.

## Changes that need the owner

`just merge-class` prints `owner` and the reasons for these changes:

- checks, lints, agent rules, and the merge rules
- code that decides which user files `init` and `deinit` change
- dependencies, versions, the release process, the security model, and the license
- a breaking change, fewer tests than before, or a new lint or formatter suppression
- a removed or changed line in `crates/kokoronome/tests/public_contract.*`, which lists the commands, options, diagnostic codes, and JSON fields
- any path that the command does not know

The `merge class` job in CI shows the result for the head and the `main` that it ran on, and does not replace this command. The command judges only what Git records. The reviewer also asks for the owner when a change does one of these without saying so:

- removes or changes the meaning of an option, exit code, diagnostic code, or JSON field
- removes, disables, or weakens a test, even if it adds another

A reviewer can raise `agent` to `owner`, but never the reverse.

## Limits

An agent that uses the owner's account looks like the owner to GitHub, so nothing on the server enforces these rules.
`just merge-class` runs the command's code from `main`, so a change to that code does not judge itself. The recipe comes from your checkout, but a change to `justfile` needs the owner anyway.
Publishing a release always needs the [release approval](releasing.md#release-a-version).
