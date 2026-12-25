---
name: tells
description: List the facts an edit changed, and point at worn phrases in a draft. Use after rewriting or shortening docs, emails, posts, READMEs or PR text.
---

# tells

1. Before you edit, save the original.
2. After the edit, run `tells verify old.md new.md`. Restore every fact it lists, unless the change was asked for. It misses about one change in eight, so read both versions too.
3. Run `tells check new.md` once. Take a suggestion only when it makes the sentence better. Keep a phrase that is exact, quoted or the writer's own. Always delete a chatbot leftover.

There is no score to pass. Silence from `check` does not mean a draft is good.
