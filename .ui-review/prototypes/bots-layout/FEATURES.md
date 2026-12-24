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
| Main chat | One per bot. It answers short things in place, adds to an open thread, or starts a new one |
| Thread | Its own session: own branch and worktree, access starts as the bot’s. Only the bot starts one. Opens beside the chat or in a tab |
| Side panel | Its own card beside the chat, like Sessions and Ports. Threads, Memory, Automations, Settings; an open thread takes its place |
| Tabs | Each bot has its own row. `+` opens Pull requests and Changes |
| Pull requests, Changes | Only the ones from this bot’s threads |
| Memory | Soul (who it is, how it works) and the lines it remembers, each with where it came from |
| Automations | A time and what to do. Runs report in the main chat |
| Settings | Name, agent, access, project, notifications, pause, delete |

A thread is not a Board ticket: it has no column, priority or owner. The two are not linked in this version.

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
