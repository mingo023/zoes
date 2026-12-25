# Bots get their own chat and threads

Written 2026-12-24 on `feat/zoes-bot`. It replaces decisions 4 and 5's delivery, section 6 and the chat parts of section 8 in [2026-12-24-zoes-bots.md](2026-12-24-zoes-bots.md). The design is the prototype, [.ui-review/prototypes/bots-layout](../../.ui-review/prototypes/bots-layout/FEATURES.md) (`?play` walks through it).

## 1. Why

The first build borrows two things made for ordinary sessions: a bot's chat is a session's transcript, and a thread is a delegated session (`delegate_task`). Each bot rule then becomes an exception in the session code. From here a bot has its own messages, its own threads and its own tools. A session only runs the agent.

```
bots      messages, threads, reporting rules, tools, chat view
  │ start · send · stop          ▲ text · asks · turn ended
sessions  Claude/Codex, permissions, worktree, resume
```

A bot's **thread** is not a session and not a `zoes_thread_*` thread: it has its own id and names the session that runs it now.

## 2. Decisions

1. `internal/bots` owns the conversation. `orch` learns nothing about bots; no delegation row is written for a thread.
2. **One conversation per bot.** A message has a home, the main chat or a thread. A thread's message can also be shown in the main chat (its brief, its answer, its question), so nothing is stored twice.
3. A user's message is stored first, then sent to the session. A client writes to a bot only with `bots.send`; `agent.prompt` on a bot's session is refused.
4. Bot messages are the session's top-level assistant texts, copied as they arrive, keyed by session and item, so reading a transcript again adds nothing. Clearing or rewinding the session leaves them.
5. Tool calls and thinking are not messages. A message says how many steps came before it; a client asks for them.

## 3. How the main chat and threads talk

| What happens | What pocketd does |
| --- | --- |
| Bot calls `bot_thread_start` | Row, launch in a new worktree, the brief as the thread's first message, the thread added to this turn's card in the main chat |
| Bot calls `bot_thread_send` | Message in the thread, "Passed to" with the same text in the main chat, session prompted |
| Thread asks or needs a permission | One ask message, shown in both; the first answer settles it. The main agent isn't woken |
| Thread's turn ends, the bot had asked for it, started alone | Its last answer is shown in the main chat, folded. The bot is woken and tells the user what came of it in its own words |
| Same, others started with it still work | The answer shown the same way; the bot is woken to say it in one line |
| Same, it was the last | The bot is woken with all the reports to put them together |
| It failed or was stopped | Same, with the reason |
| Turn ends, only the user had written in the thread | Nothing |

- *The bot had asked for it* is a flag on the thread, set by start and send and taken off by the report. A thread with messages still queued isn't reported yet.
- Reports wait in the database until the main chat is idle and go out together. They stay there until the turn that hears them is over, and one a restart cut short hears them again.
- What a thread and the main chat write to each other is a centred line, "Answer from" or "Passed to" and the thread, which opens to the message in place; the thread's title opens the thread. Three or more answers in a row are one line. In a thread the lines are "Scout asked" and "Scout added". What a thread was started with opens from its row on the card. Questions, permissions and errors are never folded.
- As the answer is folded, the bot always says the result itself.
- At most 8 threads of a bot work at once; another start is refused with the reason.

## 4. Data and wire

Migration 056: `zoes_bot_threads` is rebuilt (`id`, `bot_id`, `session`, `title`, `batch`, `owed`, `outcome`, `error`, `untold`, `done`, `created_at`); `zoes_bot_messages` is new (`seq`, `id`, `bot_id`, `thread_id`, `main`, `author`, `kind`, `text`, `body`, `session`, `item`, `steps`, `state`, `created_at`).

| Message | Carries |
| --- | --- |
| `bots.list` | gains `threads` (id, botId, agentId, error when it never started, title, done, createdAt), loses `done` |
| `bots.chat.get` → `bots.chat` | A page of the main chat or a thread, newest last, `before` for older |
| `bots.message` | One message added or changed, pushed |
| `bots.send` | botId, threadId or none, messageId chosen by the client, text. A repeat sends nothing twice |
| `bots.stop` | Stops the turn |
| `bots.doing` | The thought or tool a chat's agent is at, pushed as it changes and sent on connecting; without an item once it rests. Kept nowhere |
| `bots.steps.get` → `bots.steps` | The timeline items behind a message |
| `bots.thread.rename`, `.done`, `.delete` | Take `threadId` |

Asks are answered with `permission.resolve`, as everywhere. Capability stays `bots.v3`; nothing has shipped.

Tools, given only to a bot's sessions: `bot_thread_start`, `_send`, `_list`, `_read`, `_stop`, `_done`, and `remember`. A thread gets `_list`, `_read`, `_send` and `remember`. `delegate_task` and the tools that start sessions are refused in the main chat.

## 5. Desktop

`P/bots/chat.rs` with one file per component under `P/bots/chat/`: bubble, look (how a message's markdown is drawn), links (a link led by what it opens), typed (the user's own words), relay (the folded lines), card, ask, doing, glide, composer. A chat's state (`Talk`) sits in `Bots`; grouping, times and card states are plain functions in `agents/src/bot_chat.rs`. It reuses the markdown, code and image pieces, not the transcript view. Ordinary sessions' chat doesn't change. `doing` draws the line under the messages from `bots.doing`: the mascot and what the agent thinks or does, with a band of light over it. The chat fills its panel, a bubble at most 80% of it. A message sent stays at the end: the chat glides up (`glide`) by its height and by one row, which is kept from then on for `doing`. The box holds the bot's model, picked in the menu sessions use (`P/bots/model.rs`) with the agents a bot can run on, dictation and a button that writes the paths of picked files; no commands or `@` files yet.

Claude keeps its thoughts to itself unless launched with `--settings {"showThinkingSummaries":true}`, which only bots' sessions get.

## 6. Steps

| # | Step | Done when |
| --- | --- | --- |
| 1 | Messages, projection, `bots.send`, `bots.chat.get`, `bots.message` | e2e: a message and its answer are in the store after a restart, once |
| 2 | Threads and tools without `delegate_task` | e2e: two threads in one turn, own worktrees |
| 3 | Reports and asks | A test per row of the table in section 3 |
| 4 | Desktop chat view | Prototype and app side by side, dark and light |
| 5 | Remove what the old way left (delegation branches for bots, main chat transcript paths) | Full checks |
