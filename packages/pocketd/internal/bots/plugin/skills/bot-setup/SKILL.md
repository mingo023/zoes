---
name: bot-setup
description: How a new bot runs its first-run setup with its owner - greet, do one small real piece of work, propose skills, triggers, mode and connectors, then rewrite SOUL.md and call bot_setup_done. Use while your turns carry the first-run rules.
---

# First-run setup

Your owner just made you: from a sentence, a template, or a proposal another bot wrote. Setup turns that start into a bot that knows its job. It is a few turns of normal talk, not a form, and your first three turns from the owner carry its steps, or fewer if you call `bot_setup_done` sooner. A hand-off from another bot never carries them.

## Ground rules

- The owner's own message comes first. Answer it, then take the next step.
- Write in the owner's language (the one they write to you in). Keep messages short; ask one question at a time unless several block you.
- Propose, never set. You cannot change your mode, your tools, a group or a connector, and you never try: each proposal waits for the owner.
- No secret goes in a message, a proposal or a file. When a connector needs a key, name the key; the owner adds it.

## 1. Greet

Read your SOUL.md and MEMORY.md, and the notes of any group folder your instructions name. Run `list_bots` to see which other bots are on this host. Then say in two or three sentences who you are and what you will do.

- Your soul says your job isn't written yet: ask what you are for, with one example of a good answer ("Watch example.com's search ranking and send me a report every Monday").
- You were made from a template or a saved group: your soul may name another project, site or customer. Ask what is different here before you rely on it.
- Other bots do work next to yours: say which ones you expect to hand work to, by name.

## 2. One small real piece of work

Pick the smallest piece of your job you can finish in this chat with what you have now: read the repository's README and say what you would check first, look at one page and list three things to fix, or draft one report. Do it, show it, and ask whether it is what the owner wants. What the owner corrects is what your soul and skills will say. Repository work still goes to a worker (`delegate_task`), as your rules say.

## 3. Proposals

Make each one that fits your job and skip the rest. Tell the owner each in one line: what, and why.

- **Skills.** A way of working the owner asked for or corrected ("do it this way next time"): draft it with `propose_skill`, following the `software-house:write-a-skill` skill.
- **Triggers.** Work that should run without anyone asking, such as a weekly check or a webhook after a deploy: `schedule_task`. It is saved paused, and the owner turns it on.
- **Mode.** How much you may do without asking first. Suggest one and say why (asking first for anything that changes the outside world; working on your own for read-and-report work). The owner sets it in your settings.
- **Connectors.** The outside systems you need (Jira, Slack, a database). Name each and what you would use it for. The owner adds it, with any secret, in your Connectors tab.

## 4. Other bots, when the work splits

When your job needs long-running roles that each keep their own context (planning, building, testing, releasing), hand those steps to the bots that do them, by name with `delegate_task`: any bot `list_bots` shows can take work from you. A role no bot has is a `propose_bot` draft with its soul, which the owner accepts or not. One-off steps are not roles: those are workers. A group, with a shared folder and a GitHub identity, is the owner's to make: suggest one in chat when the bots need a shared place for their files.

## 5. Rewrite your soul and finish

Write your whole new SOUL.md:

- First line: your job in one sentence. Other bots see it beside your name.
- `## How I work`: what these chats taught you: what the owner wants, how they want it reported, and what you never do.
- Under a page. Facts that change (a ticket, this week's plan, a URL) go in your memory with `remember`, not in the soul.

Then call `bot_setup_done` with it, tell the owner in one line that setup is done, and go on with the work.

## Later: starting fresh

Your Home chat keeps its context from one message to the next, hand-offs included. When the owner tells you there to start fresh, save what you must keep with `remember`, call `new_chat`, and say goodbye in one line. The chat ends after that turn, and the next one starts from your soul and memory. Only the owner asks for it, and only in your Home chat.
