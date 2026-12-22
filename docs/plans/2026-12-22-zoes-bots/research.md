# Bot products: research

Read on 2026-12-22. Primary sources (READMEs, official docs, issue trackers) unless marked *secondary*. "Asked for" lists are the open and closed issues with the most 👍 on that day.

**"openmausebot" is [OpenMausBot](https://github.com/milind-soni/OpenMausBot)** by milind-soni: "Open-source Grok Bot alternative", 33k stars, Apache-2.0. Other repositories of that name are forks or clones.

## What this means for Zoes

1. **In the docs I read, no product on the owner's list has an owner review on the task itself.** OpenBot and OpenMausBot are chat apps: work ends as a message. Orca has items, and review happens on the PR. Hermes comes closest: its cards have a review state with approve and request changes, but it is CLI-first and by default another agent reviews. "The bot submits, a person approves or sends back, on the task, with proof" is open ground, and Zoes already owns the worktree, diff and PR it needs.
2. **Finishing must be an explicit act with evidence.** Hermes ends a run with a tool call carrying a summary and metadata: changed files, verification, residual risk. A worker that exits without it leaves the card stalled ([#137597](https://github.com/NousResearch/hermes-agent/issues/137597)).
3. **Proof beats prose.** Cursor's agents return screenshots, video and logs so a change is judged without checking out the branch.
4. **States are derived, not declared.** Linear computes a session's state from its last activity and marks a silent agent unresponsive.
5. **The loudest complaint about always-on agents is unseen spend and unseen action** (OpenClaw). Show the cost of each task, bound it, and keep quiet runs quiet.
6. **Piles of finished work are a complaint of their own.** Orca users ask to close, archive and prune finished bot chats. Closing out must be one action.

## Products

### OpenBot (nightly-labs, now `openbot-hub/openbot`)
[README](https://github.com/openbot-hub/openbot) · 18.8k stars · PolyForm Noncommercial 1.0.0, so no code may be copied.

- **Does:** desktop workspace of resident agents, each with its own conversation and folder, on Codex, Claude Code, Grok, OpenCode, Gemini, Cursor and others. FIFO message queues with pause, resume, cancel and crash-safe persistence. Agent-to-agent messages and file transfers. Channels where a task has one owner, explicit delegation, and Stop, Resume, Reassign, Archive. Routines, webhooks, memories, local skills, embedded browser, proactive follow-ups.
- **Trust:** agents run with `danger-full-access` and never ask, after one consent at first launch.
- **Asked for:** messaging across servers ([#3286](https://github.com/openbot-hub/openbot/issues/3286), 17), other machines' computers ([#2569](https://github.com/openbot-hub/openbot/issues/2569), 10), one list for local and remote agents ([#3309](https://github.com/openbot-hub/openbot/issues/3309), 8), **a project view to review an agent's changes as diffs** ([#2952](https://github.com/openbot-hub/openbot/issues/2952), 3).
- **Praised:** one long-term user recommends it after a month (*secondary*, [Bitdoze](https://www.bitdoze.com/openbot-review/)); no user threads found.
- **Take:** the durable queue and one owner per task. Zoes already answers #2569, #3309 and #2952.

### OpenMausBot
[README](https://github.com/milind-soni/OpenMausBot) · 33k stars · Apache-2.0

- **Does:** bots as contacts in a Telegram-style chat. A model per bot, a cloud desktop, local VM or your own computer per bot, inline Allow / Deny cards, 500+ apps through Composio, channels, voice. A whole team installs from one Markdown file, with routines paused and connections off.
- **Asked for:** a pool of computers ([#508](https://github.com/milind-soni/OpenMausBot/issues/508), 3), more engines, no repeated approvals on delegation ([#1883](https://github.com/milind-soni/OpenMausBot/issues/1883), 2). Recent reports mention freezes ([#10415](https://github.com/milind-soni/OpenMausBot/issues/10415)) and usage limits reached fast ([#10430](https://github.com/milind-soni/OpenMausBot/issues/10430)).
- **Praised:** nothing usable found; listings only.
- **Take:** starters arrive with schedules paused. Skip the chat-app shape.

### OpenClaw
[Automation docs](https://docs.openclaw.ai/automation/cron-jobs) · 397k stars · MIT

- **Does:** a personal assistant reached from messaging apps. Automations (cron, interval, one-shot, webhooks) with run history, retries and failure notices. Active hours, idle-only runs and `NO_REPLY` when there is nothing to say. Standing orders, sub-agents, and [Lobster](https://docs.openclaw.ai/tools/lobster) workflows that pause for approval and resume without re-running steps.
- **Praised** (*secondary*, [review](https://fast.io/resources/openclaw-review-2026/)): memory that persists across projects.
- **Complaints** (*secondary*): [cost](https://www.notebookcheck.net/From-hype-to-wallet-drain-OpenClaw-can-quietly-burn-hundreds-of-Dollars-per-day.1219925.0.html), [security](https://www.theregister.com/2026/02/03/openclaw_security_problems/), set-up time. **Asked for:** desktop apps for Linux and Windows ([#75](https://github.com/openclaw/openclaw/issues/75), 82), a "stabilisation mode" ([#5799](https://github.com/openclaw/openclaw/issues/5799), 52).
- **Take:** the quiet outcome, and approval before side effects.

### OpenManus
[README](https://github.com/FoundationAgents/OpenManus) · 59k stars · MIT

- **Does:** a Python agent run from a terminal, one prompt at a time, with browser use and MCP tools. The README calls it "a simple implementation". It documents no resident bots, task list or review.
- **Complaints:** repeats itself and can't deliver ([#749](https://github.com/FoundationAgents/OpenManus/issues/749), 9), dependency conflicts ([#1224](https://github.com/FoundationAgents/OpenManus/issues/1224), 11), an unsandboxed shell with no confirmation ([#1516](https://github.com/FoundationAgents/OpenManus/issues/1516)).
- **Praised:** step-by-step execution that works well overall in a hands-on test, which also got wrong figures from its browser tool (*secondary*, [besthub](https://www.besthub.dev/articles/first-hands-on-exploration-of-openmanus-installation-architecture-and-real-world-tests-56df98012a84)).
- **Take:** nothing to copy; a warning about loops.

### Hermes Agent (Nous Research)
[Kanban](https://hermes-agent.nousresearch.com/docs/user-guide/features/kanban) · [Goals](https://hermes-agent.nousresearch.com/docs/user-guide/features/goals) · [Memory](https://hermes-agent.nousresearch.com/docs/user-guide/features/memory) · [Curator](https://hermes-agent.nousresearch.com/docs/user-guide/features/curator) · 275k stars

- **Does:** the most complete task model here.
  - Durable tasks: triage, todo, ready, running, blocked, review, done, archived. One assignee, dependencies, comments that every later run reads, attachments, a workspace per task.
  - Runs are separate from tasks, so each attempt keeps its actor, summary and outcome: `review_requested → changes_requested → review_requested → completed`.
  - Optional PR contracts refuse completion while required checks are missing or red.
  - Two failed spawns in a row block the task. A goal loop judges the work against its criteria.
  - Bounded memory (2,200 characters) with optional write approval. Unused skills are archived.
- **Praised:** skills it writes itself, and memory (*secondary*, guides more than user reports).
- **Complaints:** workers that crash or end silently ([#173847](https://github.com/NousResearch/hermes-agent/issues/173847), [#137597](https://github.com/NousResearch/hermes-agent/issues/137597)), noisy notices ([#154634](https://github.com/NousResearch/hermes-agent/issues/154634)), tokens spent replaying context ([#5563](https://github.com/NousResearch/hermes-agent/issues/5563)).
- **Take:** task separate from run, structured hand-in, stall detection. Leave the CLI-first board and its many states.

### Orca
[Quickstart](https://www.orca.dev/docs/bots) · [Use cases](https://www.orca.dev/docs/bots/use-cases) · [Security](https://www.orca.dev/docs/bots/security) · 204k stars · MIT · earlier notes in `.ui-review/prototypes/zoes-bot/ORCA-FEATURES.md`

- **Does:** the closest product to Zoes. A bot has a purpose, memory and automations on one computer. Code goes to workers in their own worktree and comes back as PRs. Items show Needs you, In progress, Waiting with a reason, Planned, Done. Reassign, 24 templates, read-only "look around" suggestions, nightly memory upkeep with Undo, connectors, import, groups.
- **Asked for:** voice ([#47597](https://github.com/stablyai/orca/issues/47597), 36), an account per bot ([#47020](https://github.com/stablyai/orca/issues/47020), 26), Discord and Feishu, closing and pruning finished chats ([#47183](https://github.com/stablyai/orca/issues/47183), 10; [#48303](https://github.com/stablyai/orca/issues/48303), 6), links to items from messages ([#47036](https://github.com/stablyai/orca/issues/47036), 7). Recent: bots should need a matching Needs you item before asking the owner to act ([#77497](https://github.com/stablyai/orca/issues/77497)).
- **Praised:** one workspace, branch and agents per task (*secondary*, one [daily user](https://hackernoon.com/worktrees-let-ai-agents-work-in-parallel-your-repo-may-not-be-ready-and-your-head-cant-keep-up), about Orca itself rather than its bots).
- **Take:** waiting always carries a reason, and any item can be stepped into. Beat it on review: its docs send you to the PR.

## Products that lead on one point

- **Cursor cloud agents: proof.** [Screenshots, videos and log references](https://cursor.com/docs/cloud-agents/capabilities) attached to the PR; take over the agent's desktop. The agent can also wait on CI and wake when it fails, up to 10 times per PR. Users notice when it is missing ([forum](https://forum.cursor.com/t/getting-video-demos-out-of-cloud-agents/157217)). The docs now carry the Grok Build name.
- **Linear agents: legible state.** [Six derived states](https://linear.app/developers/agent-interaction) and typed activities: thought, action, elicitation, response, error. An agent must react within 10 seconds or shows as unresponsive. A person stays the assignee and the agent is the delegate.
- **Devin: reading a big change.** [Devin Review](https://docs.devin.ai/work-with-devin/devin-review) groups related edits, puts findings beside the diff, and on a new push checks whether earlier findings were fixed. [Side chats](https://docs.devin.ai/work-with-devin/devin-session-tools) ask about the work without interrupting it.
- **GitHub Copilot agent: the PR loop.** [Copilot docs](https://docs.github.com/en/copilot/concepts/agents/coding-agent/about-coding-agent): session logs beside the PR, and Agent Merge works on failing checks, conflicts and review feedback. They say logs don't replace your own review.

## Feature matrix

● yes · ◐ partly · ○ not in the sources read · — doesn't apply. "Zoes today" comes from this repo's code.

| | OpenBot | OpenMausBot | OpenClaw | OpenManus | Hermes | Orca | Cursor | Devin | Zoes today |
|---|---|---|---|---|---|---|---|---|---|
| Resident named bots | ● | ● | ● | ○ | ● | ● | ○ | ○ | ● |
| Several coding agents | ● | ● | ● | ○ | ◐ | ● | ○ | ○ | ● |
| Durable task per piece of work | ◐ channels | ○ | ◐ job runs | ○ | ● | ● | ◐ run | ◐ session | ◐ worker runs only |
| Isolated worktree or machine | ○ | ◐ VM | ● | ○ | ● | ● | ● | ● | ● |
| Structured hand-in with evidence | ○ | ○ | ○ | ○ | ● | ○ | ● | ◐ | ◐ criteria checks |
| Visual proof | ○ | ○ | ○ | ○ | ◐ files | ○ | ● | ○ | ◐ files in chat |
| Diff beside the task | ○ asked for | ○ | ○ | ○ | ○ | ● | ◐ | ● | ◐ |
| **Owner approves or sends back on the task** | ○ | ○ | ○ | ○ | ◐ CLI-first, agent by default | ○ on the PR | ○ on the PR | ◐ on the PR | ○ |
| Rounds kept as history | ○ | ○ | ○ | ○ | ● | ○ | ○ | ◐ | ◐ retries |
| Comments reach the worker | ● | ● | ○ | ○ | ● | ● | ● | ● | ○ stored only |
| Schedules | ● | ● | ● | ○ | ● | ● | ● | ● | ● |
| Quiet when nothing found | ○ | ○ | ● | ○ | ○ | ○ | ○ | ◐ preflight | ● |
| Memory the owner can edit | ● | ◐ | ● | ○ | ● | ● | ◐ automations | ● | ● |
| Asks before risky actions | ○ | ● | ● | ○ | ● | ● | ○ | ○ | ● |
| Bot-to-bot hand-off | ● | ● | ● | ○ | ● | ● | ○ | ● | ● |
| Several machines | ◐ | ◐ | ◐ | ○ | ○ | ● | ● | — | ● |

## Limits of this research

- User praise was hard to find for most products: searches returned vendor pages and reviews, not user threads.
- Docs and trackers were read; none of the products was run. ○ means "not found in what I read", not "proven absent".
- Issue votes are low for some products and lean to vocal users. Praise and complaints marked *secondary* come from articles.
- OpenClaw's old "background tasks" address now serves its Automation page, so its current task tracking may be under-described.
