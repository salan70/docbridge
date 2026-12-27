# pstack model configuration

Pick a level by the difficulty of the work, then an effort inside that level's range.

- Provider: the provider of the model that started the thread (Claude Code is `claude`, Codex is `codex`). A delegate keeps the provider it was given.
- Use another provider only when the user says so in the session, or when an override or the `implement` line below routes the work.
- A model name without a version (`opus`, `sonnet`, `astra`, ...) means the newest version of that family. In T3 Code, resolve it with `orchestrator_capabilities` (`search` is the family name) once per thread.
- The table holds defaults, not an allow-list. When the user names a model outside it, use that model as named and state the effort in that provider's values.
- When the chosen provider is out of quota, say so in one line and stop. Do not switch providers unless the user says so.

## Overrides

Model choices follow each person's subscriptions, so personal choices stay out of git. An override line replaces the line with the same name in this file. Precedence, strongest first:

1. The user's choice in the session.
2. The repository override, `pstack-models.local.md` in the git common directory, shared by every worktree.
3. The machine-wide override, `~/.config/pstack/pstack-models.md`.
4. This file.

A Claude Code session gets both files from a SessionStart hook. Other agents run `python3 tool/pstack/pstack.py models show` before the first delegation. Write a line with `python3 tool/pstack/pstack.py models set [--global] <name> <value>`, only when the user asks.

## Levels

Format: `<provider>: <level>=<model> (<low effort>-<high effort>, *<default>)`.

```text
claude: high=opus (low-high, *medium), mid=sonnet (low-high, *medium), low=haiku (low-max, *medium)
codex: high=astra (low-high, *medium), mid=terra (low-high, *medium), low=luna (low-max, *xhigh)
```

## Implementation delegates

```text
implement: thread
```

`implement` names the provider for code changes and fixes at the `mid` level, small implementations at the `low` level, and check runs whose command and acceptance are fixed in advance. `thread` means the thread's provider. Location searches, judgment, reviews, and work the main agent does itself always stay on the thread's provider.

## Which level

- high: design, bugs of unknown cause, judgment and prose, panels and reviews.
- mid: implementation and fixes to a settled spec.
- low: location searches, verification runs, mechanical rewrites, and small implementations that the spec fully pins down (exact files, behavior, and acceptance command).
- A pstack skill that names a role (arena runners, swarm workers, ...) maps the same way: judgment roles to high, code work to mid, routine fan-out to low.

## Which effort

- Start at the default. Go one step up for an unknown cause, wide impact, an earlier failure, or a large open judgment. Go one step down for a fixed procedure, a small diff, or a cheap retry.
- Mechanism design, hard root-cause investigation, and important reviews run at `high`.
- If the top of the range is not enough, move up a level instead of past the range.
- Write the reason in one line when you delegate ("effort: high, one failed attempt").
- Codex names the same setting `reasoningEffort`. Pass the value your tool calls `effort`.
