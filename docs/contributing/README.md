# Contributing to Kokoronome

You need no secret, cloud account, or private repository to build, test, or open a pull request.
Open an issue first only for a large change or for an [external resource](#external-resources).

## Report a problem or an idea

Open one issue per finding, in English. Search the open and closed issues first, and comment on a match instead.

- **Problem:** the command, the output you got, and what you expected. For an idea, the task you were doing and what you did instead.
- **Version:** the output of `kokoronome --version`. Check that the latest release still has the problem.
- **Example:** the smallest configuration, Markdown, and file names that show it.

Issues are public. If your project is private, rebuild the example with invented names, and leave out its name, code, documents, paths, and links. If you cannot explain the finding without them, do not open an issue.

## Development environment

Install [Nix](https://nixos.org/download/) and run `nix develop`, or `direnv allow` if you use direnv.
The shell has the pinned tools for `just verify` and turns on the Git hooks, unless your clone has its own.
You also need Git, and Python 3 for `just agent-check`.
Outside the shell, prefix a command with `nix develop -c`.

Without Nix, install the packages that `flake.nix` lists, then run `just setup` to turn on the hooks. Only `just audit` cannot run without Nix.

## Verification

Run `just verify` before you report a change complete. `just format` fixes formatting.

| If you change                                  | Also run                                     |
| ---------------------------------------------- | -------------------------------------------- |
| The Nix package                                | `nix build .#kokoronome`, `just flake-check` |
| `tool/`, agent hook settings, or vendored text | `just agent-check`                           |
| Dependencies                                   | `just audit`                                 |

CI also tests the five release targets natively. A pass on your machine does not cover Windows.

If you change the Skill text in `crates/kokoronome/src/lifecycle.rs`, run `cargo run -p kokoronome -- init --force --yes` to update the checked-in copy.

### Where a check belongs

Prevent a mistake at the highest layer that can express it:

1. **Names, types, and structure.** Make the wrong thing impossible to write. For example, only `paths.rs` reads managed paths, so callers need no symlink checks.
2. **Lints and structural checks.** Reject a whole class of mistakes mechanically. For example, `lib.rs` denies `clippy::print_stdout`.
3. **Behavior tests.** Prove the rest through the CLI. Do not count or list call sites instead.

### Test conventions

- For a bug fix or logic change, write the test first and watch it fail for the expected reason.
- Refactor only while the tests pass. If nothing covers the code, first add a test of its current behavior.
- Never delete, skip, or weaken a test to pass. Explain a correction to a wrong test.
- Put behavior tests in `crates/<crate>/tests/`. Use a module test only for a private helper that they cannot reach.
- Do not write a test that only freezes wording.

## Git and pull requests

Every change reaches `main` through a pull request that passes CI. Use the PR template.

- Branch: `<feat|fix|chore>/#<issue>-<kebab-desc>`, without `#<issue>-` if there is no issue.
- Commit subject: `<gitmoji> <type>(<optional-scope>): <summary>`, such as `🐛 fix(links): Keep the order`. The `commit-msg` hook checks it, and names the known types if yours is not one.
- PR title: the same format without a scope.
- Breaking change: `!` after the type or scope, and a `BREAKING CHANGE:` footer.
- User-facing change: an entry under `## [Unreleased]` in `CHANGELOG.md`.

Write summaries in imperative English. Keep unrelated changes in separate pull requests.

### Review before merge

If an agent wrote a PR that changes behavior, a workflow, or an agent rule, an agent that did not write it reviews the whole diff once.
Look for unmet acceptance criteria, regressions in normal use, and data loss.
Leave out unlikely inputs and design improvements outside the change.

| Severity | Meaning                                                  | Before merge   |
| -------- | -------------------------------------------------------- | -------------- |
| P0       | Data loss, a security breach, or a blocked release       | Fix            |
| P1       | An unmet acceptance criterion or a regression users see  | Fix            |
| P2       | A defect that needs rare conditions or has little effect | Fix or note it |
| nit      | A preference that does not affect behavior               | Optional       |

The author verifies each fix and records the result in the PR. There is no second review, and a human still approves the merge.

## Documentation

Write everything in the repository, and every commit, issue, and pull request, in English,
and keep it to what the reader needs.
State each fact once and link to it. If a type, lint, test, or error message already enforces a rule, do not repeat it in prose.

- [Guides](../../crates/kokoronome/guides/) own what a user runs and sees. They ship in the CLI, so they link only to each other.
- [Public contracts](../specs/contracts.md) own JSON shapes, diagnostic codes, and safety rules. Put `@code` links above each section that code implements.
- Issues own problems, pull requests own results, and `CHANGELOG.md` owns history. Leave released entries unchanged, except that a link to a deleted file points to its last version.

Before you commit, send the changed paths to `just links --stdin --ignore-unmanaged` in one batch, as the [Automation guide](../../crates/kokoronome/guides/automation.md) shows.
Read both sides of each link and update the one that is wrong. A nonzero exit code means that the list is incomplete.

### Code comments

Write a comment only for what names, types, and tests cannot say: a surprising path, a constraint from a platform or dependency, or the contract of a public item.
Do not narrate the code or its history. If a comment explains a surprise in our own code, change the code first.

## External resources

Pull request CI runs without secrets and with a read-only token, so a fork gets the same checks.
Keep it that way: do not use `pull_request_target`, and do not make a required check depend on a secret.

If a change needs a cloud resource, a credential, or an external account, open an issue.
State what you need, the permissions, the reason, and any deadline, but never a value.
See [Infrastructure ownership](releasing.md#infrastructure-ownership).

## Coding agents

Agents read `AGENTS.md`, which `CLAUDE.md` imports. Skills live in `.agents/skills/`, and `.claude/skills` is a symlink to it.

`.claude/settings.json` and `.codex/hooks.json` register the same guards. Codex asks you to trust them once, through `/hooks`.

| Hook                          | Effect                                                                                                        |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------- |
| `tool/hooks/command_guard.py` | Blocks commands that bypass the Git hooks, stage everything, discard or force-push work, or publish a release |
| `tool/pstack/spawn_guard.py`  | Advises when a subagent spawn omits its model or effort                                                       |
| `pstack.py models show`       | Adds the personal model overrides to a new Claude Code session                                                |

The command guard catches slips. It is not a permission boundary.
Add a rule only when GitHub cannot enforce it, with examples in `tool/hooks/test_command_guard.py`.

### Cloud sessions

This section is for maintainers who run Claude Code in the cloud. Give the environment this setup script. It fills the cache and turns on the Git hooks:

```sh
export PATH="/nix/var/nix/profiles/default/bin:$PATH"
if [ -f kokoronome/flake.nix ]; then
  (cd kokoronome && nix develop -c cargo fetch --locked) || echo "kokoronome setup failed" >&2
fi
```

- A project thread does not run the hooks in `.claude/settings.json`, so the command guard does not protect it. The Git hooks still run.
- Print the model overrides with `python3 tool/pstack/pstack.py models show` before the first delegation.
- `gh pr` and `gh issue` do not work through the GitHub proxy. Use `gh api`.
- The container is temporary. Push the branch before you stop.

## pstack assets

`.agents/skills/` also holds skills vendored from Cursor's pstack plugin, plus `deslop` from the sibling cursor-team-kit plugin (both MIT).
`tool/pstack/manifest.json` pins the upstream commit and the SHA-256 of every vendored file.
`tool/pstack/NOTICE` records provenance; `tool/pstack/upstream/` holds the upstream licenses and vendored reference files such as the harness doc and the `comment-sicko` brief.
Everything in `tool/pstack/` uses only the Python 3 standard library.

- `just agent-check` verifies the vendored files offline and runs the tooling tests. It needs `python3`, so it is not part of `just verify`; CI runs both.
- Never edit a vendored file. `python3 tool/pstack/pstack.py sync` restores every file from the pin and needs network access.
- The formatters skip the vendored skills. `.oxfmtrc.json` and `.rumdl.toml` list each one, because reformatting breaks the hashes. A new vendored skill needs its own entry, with the approval that `AGENTS.md` requires.
- To move the pin, run `python3 tool/pstack/pstack.py propose-update --pin <40-character SHA> --output <file>`. It writes a candidate manifest and lists the added, changed, and removed files. Review them, replace `manifest.json`, then run `sync` and `status`.
- A project overlay lives in `tool/pstack/overlays/` and is registered under `overlays` in the manifest. `sync` appends it after a `<!-- pstack project overlay: ... -->` marker. Change the overlay, never the vendored text.
- `.agents/rules/pstack.md` holds the rules that override the vendored skills. `.agents/rules/pstack-models.md` maps work to a model level (`high`, `mid`, `low`) and an effort range per provider: pick the level by the difficulty of the work, then an effort inside its range.
- Personal model choices stay outside git; see [Overrides](../../.agents/rules/pstack-models.md#overrides).
