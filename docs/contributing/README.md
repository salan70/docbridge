# Contributing to DocBridge

Setup, pull request conventions, and documentation policy for DocBridge contributors.

## Development environment

Use the pinned Nix flake shell (`direnv allow` or `nix develop`). It provides the
toolchain pinned by `rust-toolchain.toml`, `just`, and every formatter and linter
in the shared quality gate. `just doctor` confirms that the required tools are
visible.

Entering the shell sets `core.hooksPath` to `.githooks` when it is unset, so the
Git hooks also run in a fresh clone or container. A clone that has its own hooks
in `.git/hooks` keeps them. Without Nix, run `just setup`; the hooks then use the
tools on your `PATH`.

- `pre-commit` runs only fast read-only checks and never modifies files.
  `just content-check` looks for credentials and unresolved merge conflicts in
  the index. `just format-check` and `just validate` run over the working tree,
  not only the staged snapshot.
- `commit-msg` checks the subject format in
  [Git and pull requests](#git-and-pull-requests).

When Nix is installed, both hooks use `nix develop` outside the shell or when a
required tool is missing.
They report failed checks without retrying them.

Without Nix, `flake.nix` is the authoritative tool list; install all of its
packages yourself. The repository does not maintain a second set of unpinned
setup instructions.

Coding agents read `AGENTS.md`. `CLAUDE.md` only imports it, because Claude Code
project threads do not load `AGENTS.md` by themselves. This repository keeps its canonical skills,
`docbridge` and `git-workflow`, in `.agents/skills/`.
`.claude/skills` is a symlink to `../.agents/skills`; Windows may check it out as a plain file.
`init` resolves such in-project ancestor links, so `--claude` writes the same
single canonical copy.

After changing the distributable skill embedded in
`crates/docbridge/src/lifecycle.rs`, regenerate the canonical copy with
`cargo run -p docbridge -- init --force --yes`. Keep skill bodies tool-neutral.
`just skill-check` fails when the canonical copy has drifted.

### Cloud sessions

Claude Code cloud sessions and project threads use the same Nix shell. The image
has Nix but not `just`, so prefix commands with `nix develop -c`. The default
network access is enough for the shell, crates, and `just audit`.

Give the cloud environment this setup script. It downloads the toolchain and
crates and turns on the Git hooks; Claude Code caches the result, so later
sessions skip the download:

```sh
export PATH="/nix/var/nix/profiles/default/bin:$PATH"
if [ -f docbridge/flake.nix ]; then
  (cd docbridge && nix develop -c cargo fetch --locked) || echo "docbridge setup failed" >&2
fi
```

- A project thread loads `CLAUDE.md`, which imports `AGENTS.md`, but does not run
  the hooks in `.claude/settings.json`. The command guard does not protect it, so
  follow the rules in `AGENTS.md` without that reminder. The Git hooks still run.
- Print the model overrides with `python3 tool/pstack/pstack.py models show`
  before the first delegation.
- The container is temporary. Push the branch before you stop.
- `gh pr` and `gh issue` do not work through the GitHub proxy; use `gh api`.
- macOS and Windows behavior is checked by the native CI jobs, not in the session.

## Issues

Issues are optional. Open one to report a problem or to agree on scope before
you invest in a large change.

## External resources

Building, testing, and opening a pull request need no secret, cloud account, or
access to a private repository. Pull request CI runs without secrets and with a
read-only token, so a pull request from a fork gets the same checks as one from
a branch here. Keep it that way: do not use `pull_request_target`, and do not
make a required check depend on a secret.

If a change needs a cloud resource, a credential, or an external account, open an
issue first. State what is needed, the permissions, why, and any deadline, but
never a value. A maintainer decides and provisions it; see
[Infrastructure ownership](releasing.md#infrastructure-ownership).

## Verification

Run the full read-only gate before you report a change complete:

```sh
just verify
```

It covers `just content-check`, formatting checks, lint, the workspace tests, `docbridge validate`
on this repository, and `just skill-check`, which fails when the checked-in
skill differs from what `init` emits. `just format` applies deterministic
formatting.

Run additional checks when the affected area requires them:

| Area                | Commands                                    |
| ------------------- | ------------------------------------------- |
| Nix package         | `nix build .#docbridge`, `just flake-check` |
| Repository coverage | `just unlinked`                             |
| Agent tooling       | `just agent-check`                          |
| Dependencies        | `just audit`                                |

CI runs `just verify` and `just agent-check`, and lints, tests, builds, and
smoke-runs the five release targets natively; see [Releasing](releasing.md). A
weekly workflow runs `just audit`, which checks `Cargo.lock` against the RustSec
advisories.

When run as root on Linux, `just test` uses `setpriv` from `util-linux` to drop
the capabilities that let test binaries ignore file permissions. Cargo keeps
its build permissions even if another user owns the checkout.

If a command must be run outside an activated shell, prefix it with
`nix develop -c`.

### Where a check belongs

Prevent a violation at the highest layer that can express it, and add a lower
layer only for what the higher one cannot:

1. **Names, types, and structure.** Make the wrong thing impossible to write.
   Managed-path reads go through `paths.rs`, whose functions refuse symlinks
   and mismatched spelling, so callers need no checks of their own.
2. **Lints and structural checks.** Reject a whole class of mistakes
   mechanically. `lib.rs` denies `clippy::print_stdout`, `clippy::print_stderr`,
   and `clippy::exit`, which keeps terminal and process I/O in `main.rs`.
   `just skill-check` compares the checked-in skill with the `init` output; it
   runs only in a checkout, because the Nix package build excludes `.agents/`.
3. **Behavior tests.** Prove what the layers above cannot, through the CLI. The
   symlink tests show that unsafe paths are rejected, which counting `std::fs`
   call sites could not.

Do not add a test that counts or lists call sites to stand in for a behavior
test.

## Git and pull requests

Every change lands through a pull request after required CI passes, as
[branch protection](releasing.md#branch-protection) enforces.
Use `<feat|fix|chore>/#<issue>-<kebab-desc>` for branches, omitting `#<issue>-` when no issue exists.
Dependabot branch names are exempt.

Commit subjects use `<gitmoji> <type>(<optional-scope>): <summary>`.
PR titles use `<gitmoji> <type>: <summary>`, without a scope or issue number, and describe the whole PR.
Write imperative English summaries without a trailing period, under 72 characters when practical.
Use `feat` (✨), `fix` (🐛), `docs` (📝), `style` (💄), `refactor` (♻️), `perf` (⚡️), `test` (✅), `build` (📦), `ci` (👷), `chore` (🔧), or `revert` (⏪).
Keep unrelated changes separate; retain generated Dependabot titles.
Breaking changes use `!` after the type/scope and a `BREAKING CHANGE:` footer.

Use the PR template.

### Review before merge

A PR that an agent wrote and that changes behavior, a workflow, or an agent rule
gets one review by an agent that did not write it. Wording and formatting changes
do not need one. The review covers the whole diff once: the acceptance criteria,
the changed behavior, regressions in normal use, and data loss. Leave unlikely
inputs and design improvements outside the change alone unless the request asks
for an adversarial review.

| Severity | Meaning                                                  | Before merge   |
| -------- | -------------------------------------------------------- | -------------- |
| P0       | Data loss, a security breach, or a blocked release       | Fix            |
| P1       | An unmet acceptance criterion or a regression users see  | Fix            |
| P2       | A defect that needs rare conditions or has little effect | Fix or note it |
| nit      | A preference that does not affect behavior               | Optional       |

The author fixes the findings and verifies each fix; do not request a second
review. Record the result under Verification in the PR. The review does not
replace the human approval to merge.

A PR with a user-facing change adds its entry under `## [Unreleased]` in
`CHANGELOG.md`; other PRs leave versions and the CHANGELOG unchanged.

A release is one PR that runs `just release X.Y.Z`. It sets the workspace
version in the root `Cargo.toml` and rolls `## [Unreleased]` into
`## [X.Y.Z] - <date>`. During `0.x`, new features and breaking changes bump the
minor version; `major` is reserved for 1.0. Publishing it after the merge is
described in [Releasing](releasing.md#releasing-1).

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

## Agent hooks

`.claude/settings.json` and `.codex/hooks.json` register the same hooks for Claude Code and Codex.
Every hook does nothing when `python3` or its script is missing, and a failure inside a hook never blocks the agent.
Codex asks you to trust the project hooks once, through `/hooks`.

| Hook                          | Effect                                                                                                                          |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| `tool/hooks/command_guard.py` | Blocks shell commands that bypass the Git hooks, force-push, run `git reset --hard`, stage the whole tree, or publish a release |
| `tool/pstack/spawn_guard.py`  | Advises when a subagent spawn omits its model or effort                                                                         |
| `pstack.py models show`       | Adds the personal model overrides to a new Claude Code session                                                                  |

The command guard reads the command text only. It catches slips and is not a permission boundary; branch protection and the `release` environment are.
Add a rule there only when GitHub cannot enforce it on the server, and add its blocked and allowed examples to `tool/hooks/test_command_guard.py`.

## Documentation

Write repository artifacts in English.
Keep one authoritative explanation per fact and link to it instead of copying it.
Issues own problems and acceptance criteria; PRs own delivered results and verification; CHANGELOG owns release history.

| Location                            | Owns                                               |
| ----------------------------------- | -------------------------------------------------- |
| `AGENTS.md`                         | Agent rules loaded every session                   |
| `.agents/skills/git-workflow/`      | Agent git procedure: branch, push, merge, clean up |
| `.agents/rules/`                    | pstack override rules and model table              |
| `tool/hooks/`                       | Command guard for agent shell commands             |
| `README.md`                         | Installation, readiness, and routes to guides      |
| `crates/docbridge/guides/`          | Canonical offline user tasks                       |
| `docs/specs/contracts.md`           | Single developer behavior contract                 |
| `docs/contributing/README.md`       | Contributor workflow and documentation policy      |
| `docs/contributing/architecture.md` | Module responsibilities and dependencies           |
| `docs/contributing/releasing.md`    | Detailed release operations and pending work       |

Embedded guides link only to each other by filename because `docbridge docs` prints them without a checkout.
They have no active `@code` annotations and stay outside `include.docs`.
The distributable Skill follows the [project asset rules](../specs/contracts.md#project-assets).
Link normative sections and design references to the Rust file implementing them, using `@code` before a heading.
Tests, re-export modules, process prose, and overviews can remain unlinked; zero unlinked items is not a goal.
Send changed paths to `just links --stdin --ignore-unmanaged` in one batch.
Empty stdin selects nothing. Check stderr and treat exit 2 as a partial result.
Read the linked files and sections directly or request their text with `just links <path> --include-content`.
Confirm that both sides agree and update them if needed.
See the [automation guide](../../crates/docbridge/guides/automation.md) for a Git diff example.
Released CHANGELOG entries stay unchanged, except that a link to a deleted file points to its last version.

### Code comments

Write a comment only for what names, types, and tests cannot say: why the code
takes a surprising path, a constraint from a platform or dependency, or the
contract of a public item. Do not narrate the code, record its history, or keep
commented-out code. When a comment explains a surprise in our own code, change
the code first.

### Test conventions

Write a regression test before a bug fix or logic change and observe its failure
for the expected reason before implementing the smallest passing change.
Refactor only while green. Behavior-preserving refactors need no new failing
test when coverage exists; otherwise add a characterization test first.
Never delete, skip, or weaken tests to pass; explain corrections to wrong tests.
Avoid content-existence tests that merely freeze wording.
Put behavior tests at crate boundaries in `crates/<crate>/tests/*.rs`; reserve module-local tests for private helpers inaccessible there.
Use temporary scratch projects for small inputs; larger copied fixtures belong in `tests/fixtures/<name>/`.
Deliberately invalid CLI fixtures are excluded from Markdown lint and formatting.
Host tests do not establish native Windows validation or minimum OS support.
