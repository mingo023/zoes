# Zoes bots: the first version

Open: `python3 -m http.server 8791` in `.ui-review/prototypes`, then http://localhost:8791/bots-layout/

To see one state: `?state=empty`, `?state=loading`, `?state=lost`, `?bot=specs` (its computer is offline), `?thread=9` (the agent stopped), `?thread=8` (asks before a command), `?screen=home`, `?theme=light`.

## Where it lives

- Bots are their own page, opened from the bot icon on the rail. Nothing about bots shows in the sessions sidebar.
- A new Home icon at the top of the rail goes back to the sessions screen.
- Activity, Board, Automations and Settings stay as they are.

## What is in

| Part | What it does |
|---|---|
| List of bots | Folders with a color that fold up; each bot shows when it last did something and one line: what it needs, what is running, or the last thing said. Drag a bot into a folder. The grid button shows every bot at once |
| New bot | Name, what it is for, computer, project, agent (Claude Code or Codex), access (Auto unless changed) |
| Main chat | One per bot, and it reads like a messenger: bubbles on both sides, the time only after a pause. What the agent did sits behind the message it led to (hover, then “steps”); while it works, one line says what it is doing. Model at the top, access in Settings, so the box is one line. It answers short things in place, adds to an open thread, or starts a new one |
| Thread | Its own session: own branch and worktree, access starts as the bot’s. Only the bot starts one. Opens in a tab of its own, and reads the same as the main chat |
| Talking to each other | `?play` walks through it. The bot starts one thread per separate job, each with a brief that stands on its own; a follow-up goes to the open thread. What they write to each other is folded to a centred line in both places (“Answer from”, “Passed to”, “Scout asked”): press the line to read it there, press the name to open the thread. Three or more answers in a row become one. The bot always says a thread’s result in its own words under its line, so nothing is only in a folded one. Questions, commands to allow and errors are never folded. A question comes to the main chat and can be answered in either place. What you ask in a thread stays there |
| Side panel | Its own card beside the chat, like Sessions and Ports. Threads, Memory, Automations, Settings. A thread clicked in the list opens in a tab; the list stays |
| Tabs | Each bot has its own row. `+` opens Pull requests and Changes |
| Pull requests, Changes | Only the ones from this bot’s threads |
| Memory | Soul (who it is, how it works) and the lines it remembers, each with where it came from |
| Automations | A time and what to do. Runs report in the main chat |
| Settings | Name, agent, access, project, notifications, pause, delete |

A thread is not a Board ticket: it has no column, priority or owner. The two are not linked in this version.

## What a message looks like

`?bot=quill` (links, quotes, tasks), `?bot=patch` (diagram, code, table), `?bot=broom` (everything once). The same in the main chat, an opened line and a thread.

| Part | Look | In the app |
|---|---|---|
| Bubble | Quieter fill and a thin edge. 600 wide for words; one with a diagram, code or a table takes the chat's width, at most 720 | Style |
| Link | The words' own colour, a thin soft underline, led by a small icon: GitHub, a pull request, or a globe. A long bare address is cut to its site and its end; the whole one is in the tooltip | New code |
| Pull request | Its icon has its state's colour when it is one of the bot's own; otherwise grey | New code |
| Quote | Only a thin rule on the left, words a little dimmer | Style |
| Your own bubble | Links, `code` and `>` quotes are drawn; the rest stays as typed | New code |
| Lists | Small dots, hollow inside another list, dim numbers, checkboxes | Style, dots maybe new code |
| Code | No border, language on top, wrap and copy on hover | Style, buttons new code |
| Table | Lines between rows only; a wide one scrolls sideways | Style |
| Mermaid | The session chat's own card, its error too. Fits the width; press to see it large | The app's `Mermaid` plugin |

Not in it: replying to one message.

## States

Needs you (a question, or a command to allow), stopped by an error, working, waiting for its computer, not started, stopped, done. For the page: no bots, loading, connection lost, bot paused.

## Later

Colors and accessories for bots, groups and rooms, Slack, Linear and other connections, sharing, templates and import, skills and files, suggestions, hand-off between bots, automations started by events, memory tidying.

## Settled

- Only the bot starts threads. You ask for one in the chat.
- Claude Code and Codex first; other agents later.
- While a bot’s computer is offline, or the bot is paused, sending is off.
- Threads do not show in Home’s sessions list.
- A bot’s automations live only in the bot. The rail’s Automations page is separate.
- No choosing how a bot looks yet: every bot wears Zoe’s face.
- The home and open folder icons are new and need to go into the theme.
