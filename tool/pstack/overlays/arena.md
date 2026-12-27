## Project overrides (Kokoronome)

Read `.agents/rules/pstack.md` first; it overrides this skill.

- Take runner and judge seats from `.agents/rules/pstack-models.md` and its overrides, never from `~/.cursor/rules/pstack-models.mdc` or the default slugs above. Every seat runs on the thread's provider unless the user asks for another one. Design and judgment candidates run at `high`.
- Run two runners unless the risk of the task earns more. A seat that cannot start drops out.
- Run the cross-judge only when the user asks, on a provider other than the thread's. Otherwise skip Phase C, pick the base alone in Phase D, and say so.
- Put each candidate in its own git worktree or in the session scratchpad, not `/tmp`. A runner never touches another worktree.
- The principle skills named above that are missing from `.agents/skills/` are not installed. Follow the sentence that names them, without the skill.
