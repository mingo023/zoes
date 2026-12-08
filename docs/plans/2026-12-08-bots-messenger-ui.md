# Bots page as a messenger

The Bots page becomes a messenger: a chat list with search, All and New tabs and project folders; a bubble chat with a pill composer; a Settings panel on the right that holds the bot's profile and the views that used to be inspector tabs; and a Create bot screen in place of the New bot dialog. Desktop only. pocketd, the wire and the iOS app don't change (ADR 0009, plan 2026-12-07).

## Decisions

- **Scope is the Bots page.** The app rail, the Sessions sidebar and the global tokens stay as they are; P9 restyles the app separately. Every colour comes from `theme` tokens, so light and dark both work.
- **Folders are projects.** A folder per `BotInfo.project` (its folder name), sorted by name, then bots with no project under no header. Folders collapse; which ones are collapsed is page state. pocketd's groups are teams, not folders, so there is no "New folder".
- **New is the home chat's status.** A bot is new when its home chat's `Summary.status` is `done` (finished, not yet seen) or it needs you. The New tab lists those and counts them. "Mark as seen" sends `agent.seen`.
- **A row** is the face (46px), the name, a role chip (the bot's pocketd template, humanised, when it has one; the wire has no other role line), the time of the home chat's `updated_at` (`h:mm` today, else `Mon d`), and one preview line: `recap.said` of the home chat, else the status line. Needs you, working, failed and done show as a badge on the face. Paused dims the face.
- **Search filters the list in place** by name and role. No funnel menu: the tabs cover it.
- **Right-click on a row**: Mark as seen, Pause or Resume, Settings, Delete…
- **Title bar**: face, name, `· role` muted; clicking it opens Settings. At the right, the panel toggle.
- **The home chat** is a one-to-one chat: the bot's replies sit in a left bubble (`BUBBLE`), your prompts in a right bubble, steps stay folded above the reply as now. A day separator ("Today 7:34 AM") opens each day. The composer is a pill with placeholder "Message <name>". Only bot home chats change; other sessions look as before.
- **Settings panel** (360px, beside the chat, over it below 1200px). Root: face (62px, click to change eyes and tone), Name, then grouped rows: *Brain* (Model, Effort, Access), *Knows* (Instructions = SOUL.md, Skills `n`, Memory `n saved`), *Does* (Wakes `n`, Activity), *Rules* (Code work, Open at once, Ticket wakes), then action cards: Pause or Resume, Delete bot. Each row opens a sub-page with a back arrow; the sub-pages are today's Soul, Memory, Wakes and Activity views. The inspector's four title-bar buttons go.
- **Create bot** replaces the chat pane (and the empty page): a live face (72px), tone and eyes rows, Name, "What should it do", Project (optional; `bot.create` already takes it, and it is what puts the bot in a folder), "When it needs code changed", Create; under it a strip of template cards that fill the form. It handles Turn into a bot too. `⌥⌘B` and the list's plus open it. The New bot dialog goes.
- **Kept logic**: `status`, `origin`, `inspector`, the `*/logic.rs`, `wakes/form`, `soul/settings`, `soul/file_doc`, `new_bot/draft`. New pure logic gets tests beside it.

## Shape

- `bots/list/logic.rs`: folders, tabs (`All`, `New`), search filter, which bots are new, the row clock. Pure, tested.
- `bots/inspector.rs`: `Inspector { open, view }`, with `View::Settings` as the root page and `back()`.
- `bots/settings.rs`: the panel's header and which page it shows; `bots/soul/root.rs` draws the root.
- `modals/new_bot.rs`: the Create bot screen, shown in the pane while `BotScreens.create` is set.
- `chat`: a `HomeBot { name, face }` on the transcript's side data turns a chat into a bot home chat: bubble replies, day lines, the pill composer.

## Done when

1. The list shows project folders with bots inside, each row with face, name, role chip, time and preview; folders collapse.
2. Typing in search narrows the list; New shows only new bots with a count on the tab.
3. Right-click Mark as seen sends `agent.seen` for the home chat; Pause sends `bot.update {paused}`.
4. A bot's home chat shows replies in left bubbles, prompts in right bubbles, a day separator, and a pill composer reading "Message <name>"; a normal session's chat is unchanged.
5. The title bar opens Settings; each Settings row opens its sub-page and Back returns; Pause and Delete work from Settings.
6. `⌥⌘B` opens Create bot; picking a template fills it; Create sends `bot.create` and lands in the new bot's chat. Turn into a bot opens the same screen with the automation.
7. No bots: the page shows Create bot.
8. `cargo fmt`, build, clippy `-D warnings` and tests pass.
