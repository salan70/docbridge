# AGENTS.md

Rules for coding agents. The [Contributor guide](docs/contributing/README.md) applies to you too. Read its section on
[verification](docs/contributing/README.md#verification),
[pull requests](docs/contributing/README.md#git-and-pull-requests), or
[documentation](docs/contributing/README.md#documentation) before that kind of work.

## Environment

- In a cloud session, read [Cloud sessions](docs/contributing/README.md#cloud-sessions) first.
- Use the `justfile` recipes. If a tool is missing or the shell is stale, prefix
  the command with `nix develop -c`, even when `IN_NIX_SHELL` is set.
- In this checkout, `cargo run -p kokoronome --` replaces `kokoronome`.
- If access is denied, find the cause before you retry.
- For recent GitHub Actions runs, fetch the list once and filter it locally.

## Rules

- **Merging a pull request requires explicit human approval.** You may branch,
  commit, push, and open pull requests through the `git-workflow` skill. Only a
  maintainer publishes a release.
- Write the test first for a logic change, and report the observed RED and GREEN
  results. Run `just verify` before you report completion.
- Fix the code instead of weakening a quality gate. Get the user's approval for
  each lint or formatter suppression, disabled or downgraded rule, new exclusion, or raised limit.
- Keep dependencies minimal and pinned through `Cargo.lock`.
- Write everything in the repository, and every commit, issue, and pull request,
  in English.
- Never make a build, test, or pull request depend on a secret or a private
  repository, and keep the maintainer's private infrastructure details out of this
  one. See [External resources](docs/contributing/README.md#external-resources).
- Before you call a pull request ready to merge, get the
  [review](docs/contributing/README.md#review-before-merge) if it needs one.
- When `tool/hooks/command_guard.py` blocks a command, do not work around it. Fix
  the cause, or hand the exact command to the user.
- A user's explicit instruction overrides a skill's default behavior, but not
  the approval requirements above.
- For multi-step work, follow [pstack rules](.agents/rules/pstack.md) and the
  [model table](.agents/rules/pstack-models.md). Design, investigation, and new
  features also use the light [reframe](.agents/rules/pstack.md#reframe-default).
  These repository rules take precedence over global user rules on conflict.
- Start work that decides a public contract, shared types, or module boundaries
  from the [design default](.agents/rules/pstack.md#design-default).

## Communication

- Talk with the user in the user's language.
- When you report completion, list the skills and the MCP servers or tools you
  used, or `None` for each.
- Ask the user when review feedback needs a scope, security, or compatibility
  decision. If you may handle GitHub feedback, reply to and resolve each thread
  that you addressed.
