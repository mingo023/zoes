---
name: write-a-skill
description: How to turn "do it this way next time" into a skill the owner approves - draft its SKILL.md, send it with propose_skill, and tell the owner it waits for approval. Use when the owner corrects how you do a task, asks you to remember a way of working, or you repeat the same steps a third time.
---

# Writing a skill

A skill is a way of working you load when it fits, written as a `SKILL.md`. Your approved skills live in `skills/` in your folder, but you never write there: that folder is read-only to you, and the guard denies a write. You draft a skill with `propose_skill`; the owner reads it, may edit it, and approves it. Only then does it exist, and your chats load it from your next chat on, as `bot-skills:<name>`.

## When

- The owner says "do it this way next time", "always …" or "never …" about how you do a task.
- You did the same steps a third time.

Not for facts (a URL, a ticket, whom to ask): save those with `remember`, into MEMORY.md. Not for who you are or what you never do: that is your soul.

## Draft it

- **name**: lower-case letters, digits and dashes, naming the task: `weekly-seo-report`, not `owner-feedback`.
- **body**: the whole SKILL.md, front matter first:

```markdown
---
name: weekly-seo-report
description: How I build the weekly SEO report for example.com. Use when the report is due or the owner asks for rankings.
---

# Weekly SEO report

**Step 1: Read the rankings for the ten tracked keywords**
**Step 2: Compare with last week's report in my folder**
**Step 3: Write what moved, and why I think it moved, in five lines at most**
```

  - The description says what the skill does, and its second sentence starts with "Use when", so you load it at the right time.
  - Steps the owner can check, in their words, with the example they gave you. Under a page.
  - No secrets, no tokens, no personal data.
- **why**: one sentence for the owner: what they said, or what kept repeating.

## Send it and say so

Call `propose_skill` with `name`, `body` and `why`. You get back the draft's id and status, never its text: no later chat can read a draft, so write it whole now. Then tell the owner, in one line, that the skill "<name>" waits for their approval (they see it in this chat and under Skills in your settings). Until they approve it, keep doing the task by hand the way they asked.

## Change one

To change an approved skill, propose it again under the same name with the whole new text, and say in `why` what changed. A skill whose file changed after approval is not loaded until the owner approves it again.
