# AGENTS.md

Shared rules for every coding agent in this repository.
Contributor procedures are owned by [Contributor guide](docs/contributing/README.md):
[Verification](docs/contributing/README.md#verification),
[Git and pull requests](docs/contributing/README.md#git-and-pull-requests), and
[Documentation](docs/contributing/README.md#documentation).

## Environment

- Keep dependencies minimal and pinned through `Cargo.lock`.
- In a cloud session, read
  [Cloud sessions](docs/contributing/README.md#cloud-sessions) first.
- Use the `justfile` recipes. Check for `just` and the tools the recipe needs
  once per shell. If a tool is missing or the shell is stale, use
  `nix develop -c` even when `IN_NIX_SHELL` is set.
- Before a network request or a write, check the session's permissions for
  that operation. If access is denied, resolve the cause before retrying.
- In this checkout, `cargo run -p docbridge --` replaces `docbridge`.

## Batch reads

- For changed files, follow the [link review procedure](docs/contributing/README.md#documentation).
- For recent GitHub Actions runs, fetch the list once and filter it locally.
  For example, `gh api 'repos/{owner}/{repo}/actions/runs?per_page=20' --jq '.workflow_runs[] | [.id, .head_sha, .status, .conclusion] | @tsv'`
  shows the latest 20 runs. For a full time window, filter by `created` and
  use `--paginate`. Fetch individual jobs or logs only when you need details.

## Rules

- Logic changes are test-first; follow
  [test conventions](docs/contributing/README.md#test-conventions) and report
  observed RED/GREEN results.
- Run `just verify` on changed work before you report completion.
- Fix the underlying code instead of weakening a quality gate. Get explicit
  user approval for each specific exception before you add a lint or formatter
  suppression, disable or downgrade a rule, expand an ignore or exclusion, or
  raise a complexity, size, depth, or parameter limit.
- Write deliverables in English, including documentation, code comments,
  commits, and pull requests. Use Japanese only for content explicitly marked
  as Japanese.
- Agents may branch, commit, push, and open pull requests through the
  `git-workflow` skill. **Merging a pull request requires explicit human
  approval.** Only a maintainer publishes a release; see
  [Releasing](docs/contributing/releasing.md).
- Never make a contributor's build, test, or pull request depend on a secret or a
  private repository. Request cloud resources and credentials as
  [External resources](docs/contributing/README.md#external-resources) describes,
  and keep the maintainer's private infrastructure details out of this public
  repository.
- A user's explicit instruction overrides a skill's default behavior, but not
  the approval requirements above.
- For multi-step work, follow [pstack rules](.agents/rules/pstack.md) and the
  [model table](.agents/rules/pstack-models.md). Design, investigation, and new
  features also use the light [reframe](.agents/rules/pstack.md#reframe-default).
  These repository rules take precedence over global user rules on conflict.
- Have a separate agent [review](docs/contributing/README.md#review-before-merge)
  a pull request that changes behavior, a workflow, or an agent rule before you call it ready to merge.
- Start work that decides a public contract, shared types, or module boundaries
  from the [design default](.agents/rules/pstack.md#design-default).
- When `tool/hooks/command_guard.py` blocks a command, do not work around it. Fix
  the cause, or hand the exact command to the user.

## Communication

- Talk with the user in the user's language.
- When you report completion, list the skills and the MCP servers or tools you
  used, or `None` for each.
- When review feedback requires a scope, security, or compatibility decision,
  ask the user. When authorized to handle GitHub feedback, reply to and resolve
  each thread after addressing it; do not approve unresolved findings.
