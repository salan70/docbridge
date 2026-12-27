---
name: reframe
description: "Teach the expert words for what the operator is building, borrow words from neighboring fields that solved the same problem, then rewrite their description with them. Use for /reframe."
disable-model-invocation: true
---

Teach the operator the expert words for what they are building. Start from their own files, code and description, not a summary.

If their description could name more than one problem, first list the two or three problems it could be, each with the one term that names it and the sign that would tell it apart from the others. Then teach the words for the most likely one and say why you picked it.

1. Give 8 to 12 terms, ranked by how much each would change what gets built. For each, give the word and its meaning in one plain sentence, the part of their description it names, one real project, paper or system that uses it that way, with a link, and what it lets them ask an agent for.
2. Pick 2 or 3 neighboring fields that solved the same shape of problem under other names. For each, say what carries over, where the analogy breaks, and which terms come back.
3. Name what they didn't mention but should care about.
4. Rewrite their description with the new words.

Open every link and confirm it uses the term that way. Cut any citation you can't confirm. No padding.

<!-- pstack project overlay: tool/pstack/overlays/reframe.md -->
## Project overrides (Kokoronome)

Read `.agents/rules/pstack.md` first; it overrides this skill.

- Reply in the user's language. Keep each term in its original English and explain it in one sentence of that language.
- When the user asks for `/reframe`, run steps 1 to 4 in full.
- When "Reframe default" in `.agents/rules/pstack.md` calls this skill, run the light version: 3 to 5 terms in step 1, one point in step 3, and no step 2 or 4.
- List only sources you opened and confirmed. Drop a term whose source you cannot confirm.
