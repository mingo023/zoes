# Zoes Bots: product requirements

Draft 4, 2026-12-22: takes in the answers of Engineering, UI/UX and QA. Evidence is in `research.md`; the keep / change / new marks are checked against the code.

## The product in one paragraph

A Zoes bot is a resident teammate that works on your machines through Claude Code, Codex and the other agents you already use. Whenever it works, it opens a **task**. The task holds everything about that piece of work: what you asked, what the bot did, what changed, proof, questions. When the bot thinks it is finished it hands the task in, and **only you can approve it**. If it isn't right, you send it back with a comment and the bot continues on the same branch.

## Who it is for

A developer who already runs coding agents in Zoes, on one or more machines, and wants work to continue without steering each session. They come back after an hour or a night and need to know quickly what to accept, what to fix and what is stuck.

## Jobs to be done

| # | When… | I want to… | So that… |
|---|---|---|---|
| J1 | I have work I don't want to drive | give it to a bot in a sentence | it goes on without me |
| J2 | I come back after being away | see what waits on me, across all bots | I clear it in minutes |
| J3 | a bot says it is finished | see what changed and the proof in one place | I can trust it or reject it without redoing it |
| J4 | the work isn't right | say what's wrong, once, on the work itself | the bot fixes it with nothing lost |
| J5 | a bot is stuck | see the exact question and answer it there | it goes on at once |
| J6 | work repeats | have it done on a schedule | I only hear about what matters |
| J7 | I correct a bot | have it remember | I don't say it twice |

## Words

These belong to bots and are used in the UI. `CONTEXT.md` gets the same entries; its Team, Software house, PM and Request entries describe the older product and are for the lead to retire.

| Word | Meaning | Not |
|---|---|---|
| **Task** | One piece of work a bot answers for, with one outcome to review | a Ticket (Board), a session, a Goal |
| **Run** | One session's work on a task: the bot's own, a worker's, or another bot's. This widens the `CONTEXT.md` entry: an automation's firing is the first run of the task it opens | a task |
| **Round** | The work between two hand-ins. Sending back starts the next | a retry the bot starts itself |
| **Hand-in** | What the bot submits: summary, checks, proof, open points | a chat reply |
| **Check** | One claim about the result: passed, failed or not checked | |
| **Proof** | An image, file, link or command output attached to a hand-in | |

**Task states.** A task is in exactly one. pocketd derives it; clients only draw it.

| State | Means | Leaves when |
|---|---|---|
| **Planned** | Not started: waiting its turn, for you to press Start, or for a paused bot | it starts |
| **Working** | A run is active, or its last run ended without a hand-in while the bot is paused (R12) | hand-in, question, failure or Stop |
| **Needs you** | It can't go on without you. Always carries a reason: question, permission, failed, stopped without handing in, stopped by you, can't continue, reopened | you answer, retry, send back or close |
| **To review** | Handed in | you approve, send back or close |
| **Approved** | You accepted it | you reopen it |
| **Closed** | Ended without approval: you closed it, or there was nothing to review | you reopen it |

"To review" is used because "In review" already means two other things in Zoes (Activity and Board). "Needs you" and "Working" keep the meaning they have for sessions.

## The model the build uses

Agreed with the Engineering lead, from reading the code. The contract in `contract.md` decides the details.

- A task is a **new record**. A goal stays underneath, one per task, and supplies the criteria, checks and the bot's own retry rules. The owner never sees the word.
- Workers and hand-offs are runs linked to the task.
- What was a bot marking its goal done becomes a hand-in. Done is the owner's word.
- A task keeps **its own copy** of each result, because worker records are deleted 15 days after their chat closes.
- A task in To review keeps its worker open, so that sending back is cheap and nothing is lost.

## Requirements

**M** = Must, **S** = Should. Both are built now. Must means the product is wrong without it; Should means it is good without it and better with it.
**Keep** = Zoes has it, **Change** = has it differently, **New** = lacks it.
No criterion needs an external account; GitHub is a stubbed `gh`.

**Where the criteria are proven.** Two harnesses exist, and neither covers everything:

| Tag | Harness | Proves |
|---|---|---|
| **P** | `packages/pocketd/e2e`: real pocketd, scripted `fakeclaude` and `fakecodex` ("the fake agent" below) | States, tools, queue, rounds, limits, survival |
| **D** | `verify-zoes`: the real app against a fake pocketd | Screens, keys, drafts, empty and failed states |
| **F** | Real app and real pocketd with the fake agent, in a scratch home. Doesn't exist yet: Engineering and QA build it, by joining the two above | The night test, and that P and D agree |

By default sections A, C and G are P; B, D and E are both P (the data) and D (the screen); F is P. Model judgement, such as how good a summary is, isn't provable with a scripted agent and has no criterion here.

How screens look, in light and dark, is checked on headless screenshots (`cage` and `grim`), which QA has shown to work on this machine. What it can't prove is reported as **unverified**, never as passed: notifications arriving on a real desktop, system file dialogs, files and links opening in another app (browser, editor, viewer), and anything on macOS, Windows or iOS, since only Linux runs here.

**Build order.** Everything here ships together. The order only says what must stand before the rest is worth having:

1. **The loop:** R1, R5, R7, R8, R11 to R19, R32, R33, R35. A review with no diff, no proof or no list to find it in isn't a review, so those are part of the loop.
2. **Work flowing into it:** R2, R3, R4, R6, R9, R20, R23, R24, R25, R28, R29, R34. The messages of step 1 are designed to be forwarded (R34) from the start.
3. **The rest:** R10, R21, R22, R26, R27, R30, R31.

R36 and R38 hold after every change. R37 is done with each screen, not at the end.

### A. Tasks open themselves

**R1. Every piece of bot work has a task.** M · Change (today only worker runs are listed)
pocketd opens the task; it doesn't depend on the bot remembering to.
- A bot starts a worker without naming a task → a task exists before the worker's first turn, titled from the worker's title.
- A bot starts a second worker naming that task → still one task, with two runs.
- A bot's schedule or webhook fires → a task exists for that firing and names the automation.
- The bot calls the "open a task" tool for work it does itself (research, a report) → a task exists with no worker.
- A bot answers a plain question in chat with no worker and no such call → no task is opened.
- Another bot hands it a job that belongs to no task → a task opens for the bot that handed it on.
- No task for upkeep: the first greeting, look-around, memory tidy-up.
- No task for Board work: a ticket change that wakes a bot, or a ticket it files or starts, opens no task and stays on the Board. This includes bots with "File Board tickets" on, whose code work goes to tickets as today. A worker the bot starts in a turn the Board woke it for has no task either. Your next turn with the bot opens tasks as usual.
- Repeating the same open request with the same request id opens nothing new.

**R2. You can give a bot a task directly.** M · New
From the task list: bot, what to do, project; optionally acceptance criteria and files, picked or dropped on the form.
- *(D)* A file dropped on the form is listed there, can be removed, and goes with the task.
- Creating one shows it at once as Planned or Working, and it survives a restart of pocketd.
- An empty description can't be sent. Text typed in the form survives closing and reopening it.
- The bot's first turn on it contains the description, the criteria and the paths of the files.

**R3. Planned work runs in order.** M · Change (a message queue exists, with no task order)
- A task from the list runs in a session of its own, so a question on it never blocks the bot's chat.
- That session counts as attended: a command that needs approval asks you on the task, and isn't refused as it is in a scheduled run.
- Three tasks given to an idle bot: the first starts and the others are Planned, in the order given.
- The order applies to tasks from the list and suggestions. Work you ask for in the bot's chat, and schedules, start at once.
- You can reorder Planned tasks, start one now, or close one before it starts.
- When a task leaves Working for any reason, the next Planned one starts. A task in Needs you or To review doesn't hold up the queue.
- With the bot not paused, a task you answer or send back goes on at once, even at the limit of R31; no Planned task starts until the bot is under the limit again.
- Pausing the bot starts nothing new and leaves active runs alone. Resuming continues in the same order.
- While paused, answering a question lets the run that asked go on, since it is already active. Sending back is accepted, and the task waits as Planned, first in line, until you resume.
- A bot set to ask before starting leaves its own tasks Planned with a Start button; tasks you created start without asking.

**R4. Hand-offs stay on the task.** M · Change
- Bot A hands part of a task to bot B → the same task shows B's run, and A still answers for it.
- When B's run ends, its report is on the task and A gets a turn.
- Two bots handing work to each other in a loop is refused, as today.

### B. What a task shows

**R5. A task explains itself in one page.** M · Change
In order: title; one line with state, reason, who asked and the request, which expands to its full text; the latest hand-in's summary with its open points, and its first image beside or below them; checks; what changed; the rest of the proof; decisions; second opinion; runs; activity; comments.
- For a task in To review, all of the above is reachable without opening the bot's chat or a session.
- A section with nothing in it is left out. A missing PR, diff or proof is never drawn as an error.

**R6. What the bot did, as it happens.** M · Keep, extended to every run
A timeline from open to close: starts, steps, commands, files touched, questions and answers, hand-ins, decisions, comments.
- While the fake agent works, a new step appears within 2 seconds without reopening the page.
- Each entry names who did it: you, the bot, a worker or Zoes.
- After pocketd restarts, the timeline has the same entries in the same order.
- With 1,000 entries, the captured layout holds fewer than 100 of their rows.

**R7. What changed.** M · Change (today the diff is in chat only, and needs a PR)
Files with added and removed lines, and the diff itself, from the task's branch against where it started. Read from the worktree while it exists, else from the branch, else from the PR. A task's changes are those of its workers' worktrees. Bots are told not to edit projects themselves; if one does, that change isn't on the task.
- A worker commits to its branch without opening a PR → the task shows the right files, counts and diff.
- With two workers on two branches, each branch's changes are shown under its own name.
- From round 2 you can switch between "everything" and "since you sent it back"; the second shows only later commits.
- If the bot rewrote history since then, by a rebase or a force-push, the task shows everything and says so.
- Worktree removed, branch still there → the same files and diff.
- Branch and PR both gone → the files and counts saved at hand-in, and a line saying the diff is no longer available.
- Uncommitted edits left in the worktree are listed as uncommitted, not hidden.
- If a PR exists, its number, state and check results show. *(Rust test)* Pressing it asks to open the PR's address.

**R8. Proof.** M · New on tasks (today only the bot can send a file, only to its Home chat; workers can't)
A bot or a worker, from any of its sessions, attaches images, files (up to 8 MB each), links and command output to its task.
- *(P)* A worker attaches a screenshot from its own session, and it is on the task.
- *(D, with screenshots)* An attached image shows inline and opens large; output shows in fixed-width text with its command.
- *(Rust test)* Open and Save on a file fetch it, and the saved copy is byte-identical.
- Proof stays with its round. Round 2 doesn't overwrite round 1.
- Deleting the worktree doesn't remove proof already attached.
- The rule is the one for sending files today, plus the run's own worktree. Refused, with the reason: a file over the limit or missing, one the guard doesn't let a bot read (such as logins and keys), and one in Zoes's own state outside that worktree, the bot's folder and its groups' folders. Links are followed first.

**R9. Checks that don't overstate.** M · Change (criteria and checks exist on goals)
Each acceptance criterion shows passed, failed or not checked, how it was checked, and on which commit.
- A criterion the bot says nothing about shows "Not checked", never passed.
- A check recorded before a later commit is marked out of date.
- A check says who vouches for it. **"Zoes saw this command finish without an error"** when a Claude or Codex run of this task recorded that command, finished and without an error, after the last commit. The two must be the same text, apart from space at the ends. Everything else, and every run on another agent, says **"Bot's word"**.
- That line is never worded as a pass: `npm test || true` also finishes without an error. The command itself is shown beside it.
- *(P)* A Claude run whose command exits non-zero doesn't get the line. This is expected from the code and not yet tested.
- The page never sums checks into a score or percentage.

**R10. Cost.** M · Change (usage shows under replies only, #979)
Must: time worked, per task and per run. Should: tokens used. Today only agents run over ACP, and Pi, record usage on their replies. Claude and Codex send usage figures that Zoes reads for other purposes but doesn't record there, so a useful total means recording it for those two.
- With fake ACP runs reporting known usage twice, the task shows their sum.
- (Should) A Claude run and a Codex run with known usage each show exactly that usage.
- An agent that reports no usage shows "not reported", not 0. If only some runs report it, the total says so.
- Calls Zoes makes around the work (compaction, titles, side questions) aren't counted.

### C. The hand-in

**R11. Finishing is explicit.** M · New
A bot hands in with a tool call: a summary of what changed and why, checks, proof, what it decided on its own, and what it is unsure about.
- The hand-in is stored at once. The task becomes To review when the turn that made it ends, and Zoes gathers its facts then, so nothing done in the rest of that turn is missed. Until then it is Working, "Handing in". If that turn crashes, the stored hand-in wins: the task becomes To review, not Failed, and the crash is in its activity.
- The summary is the first section under the title and its line.
- Waiting on others isn't Working: a bot whose PR waits on CI hands in, and the PR's check results keep updating on the task.
- A hand-in is refused, with the reason, while **another** run of the task is still working, or with no summary.
- **Zoes adds the facts itself** (branch, commits, files, PR). If the summary claims a PR and none exists, the task says "No pull request found".
- No tool lets any bot approve or reopen a task, or close another's; the only task it can end is its own, by R13. Calling pocketd's owner actions with a bot's identity is refused.

**R12. No silent endings.** M · New
- All runs of a Working task end with no hand-in → the bot is asked to hand in, once per round. A run you stopped never leads to this. If it still doesn't, the task becomes Needs you, "Stopped without handing in", with its last reply.
- A run that crashes, can't start or loses its machine, with no hand-in stored this round → Needs you, "Failed", with the error text and Retry.
- The same task failing to start twice in a row isn't started again on its own.
- Restarting pocketd in the middle of a run leaves no task whose run it killed in Working for more than 60 seconds, paused bot or not.
- A paused bot isn't reminded: a task whose run ended without a hand-in stays Working until the bot resumes, then the first rule applies. Until then the list and the task say "{bot} is paused" in place of the latest step, and the task offers Wake. A run that fails while the bot is paused still goes to Needs you.

**R13. Quiet when there is nothing.** M · Change (quiet runs exist for schedules)
A bot can end a task with "nothing to review" and a reason. The task goes straight to Closed: no notification, no place in the review list.
- A scheduled run that finds nothing appears only under Closed, with its reason.
- Zoes refuses a quiet end when the task has commits or uncommitted edits (R7), a PR, proof or an open question; the bot must hand in.
- Tasks you created yourself can't end quietly.

### D. Your review

**R14. One review list for all bots.** M · Change (the list is per bot)
Every task of every bot on every connected machine: Needs you, then To review, Working, Planned, Approved, Closed. The first two are oldest first, the rest newest first. Filter by bot, project and state; search titles and descriptions. The list lives inside Bots, as a Tasks row above the bots.
- With one bot chosen, its Planned tasks are in the order they will run, and can be moved. Across all bots they are newest first, each with its place in its bot's queue.
- Tasks that ended quietly (R13) show only when Closed is chosen as the filter.
- With tasks in all six states across two bots, the order and groups match the above.
- Answering or approving moves on to the next task that waits on you; when none is left, the list says so.
- With 1,000 tasks, the captured layout holds fewer than 100 of their rows.
- The list for one bot is the same list with the bot filter on.

**R15. Approve.** M · New
- Approve moves the task to Approved, records when, and tells the bot in its next turn without starting one.
- Approving never merges, pushes or deletes anything. An open PR stays open, and the task offers the existing merge step beside Approve, with its own confirmation.
- Merging the PR from the task approves it too, and the confirmation says so. If it was merged on GitHub, the task says "Merged" and still waits for your approval, since someone else may have merged it.
- A decision names the revision you saw: the round, its hand-in, the state and the newest commit of each branch. If any of these changed, Approve and Send back are refused, the page refreshes and says what changed, and you can then decide on what is there. Comments, activity and CI results don't change the revision.
- A commit made after the hand-in marks the task "Changed since hand-in" and its checks out of date.
- A failed or unchecked criterion doesn't block Approve, but is named on the button's confirmation.

**R16. Send back.** M · Change (today "Request changes" in chat needs a PR and an open worker, and isn't recorded)
Say what is wrong in a comment, in notes on lines of the diff, or both, and send them together.
- The task becomes Working, round 2. The bot's turn contains your comment, each line note with its file and line, and the criteria that failed.
- Work continues **on the same branch**, with earlier commits intact. The same worker and worktree are used when they are still there.
- Worker closed, worktree still there → a new worker starts in that worktree, uncommitted edits included.
- Both gone → a new worker starts on that branch in a new worktree.
- A new worker is told what was asked, what the last round handed in and what you sent back. The task shows "Continued by a new worker".
- If the branch is gone, or is checked out in a folder that isn't the task's own worktree, such as your project folder, no worker starts there. The task becomes Needs you, "Can't continue", naming the branch or the folder, and keeps what you wrote. Retry sends it again.
- A worker isn't closed by Zoes while its task is in To review. Closing its session yourself is allowed, and sending back still works by the rule above.
- A task with no worker goes back to the bot in the session that did it, or in a new one if that has closed.
- Sending back with no comment and no note isn't possible.
- When the PR's checks fail, "Send back the failing checks" fills in their names and links for you to send.
- There is no limit on your rounds; the bot's own retries keep their limit.
- Line notes not yet sent survive closing the page, and a saved draft loads back the same. *(The second by a Rust save-and-load test; capture mode doesn't write the app's settings file.)*

**R17. Comment.** M · Change (comments are stored but the bot isn't told)
Ask or tell the bot something without a decision.
- While Working: the comment reaches the bot at its next turn boundary, and its answer appears on the task.
- While To review: the bot gets a turn to answer and the state doesn't change. If that turn starts new work, the task returns to Working.
- A comment never approves, answers a permission or closes anything.
- The first comment opens a 10-second window. All comments sent in it reach the bot in one turn when it closes; the next one opens a new window.
- Sending the same comment twice after a dropped connection stores one.

**R18. Answer where the question is.** M · Change (today only a worker's questions; a bot's own run has no task record)
Questions and permission requests show on the task with their options, and can be answered there.
- Answering on the task also settles it in chat and in the session, and the reverse.
- With two questions open, answering one leaves the other open and the task in Needs you.
- A question that expired or was answered elsewhere says so and can't be answered again.
- A question or permission request from any run of a task waits 24 hours for you, then is denied, and the task's activity says it expired. Plain chats keep today's 10 minutes.

**R19. Stop, close, reopen.** M · Change
- Stop ends every active run of the task and leaves it in Needs you, "You stopped it", with Send back and Close.
- Close works from any state, stops active runs, asks first if there are unmerged commits, and keeps branch and worktree.
- Reopen on an Approved or Closed task returns it to To review if its **current round** has a hand-in, else to Needs you, "Reopened", with Send back and Close. A hand-in you already sent back never returns to To review.
- No review action deletes a branch, worktree or file.

**R20. Step in.** M · Change ("Bring into the project" on the Tasks tab does nothing today)
From a task, open any run's session or its worktree (editor, terminal, changes).
- "Bring into the project" works from the task, or isn't shown there.
- The opened session is the one that did the work. It shows a "Back to task" breadcrumb, which returns to the same task, run and scroll position; Cmd+[ on macOS and Ctrl+[ on Linux and Windows do the same. Back from a worktree returns there too.

**R21. A second opinion.** S · New
On a task in To review, ask another agent, by default a different one from the author, to review it. It reads the diff and can't change the branch; its findings land on the task with file and line.
- Starting one shows it as a run on the task; the task stays To review.
- A finding can be added to your send-back in one action.
- After it ends, the task's branch has the same commit as before.

**R22. Keyboard review.** S · New
Next, previous, open, approve, send back and comment without the mouse.
- With focus in a text field, no shortcut fires. Approve by key shows the same confirmation as by mouse.

### E. Hearing from bots

**R23. Notifications that deserve it.** M · Change
A desktop notification for Needs you and To review only, naming the bot and the task; pressing it opens the task.
- *(Rust tests)* Which notifications fire depends only on the change of state, focus, mute, time and the Bots setting.
- One notification per change of state; none for Working, Planned, Approved, Closed or quiet ends.
- None while that task is open in a focused window. The first arrives at once. Any others in the next 30 seconds arrive as one at the end, leaving out tasks that no longer wait on you.
- Each bot can be muted.

**R24. Task cards in chat.** M · Change (worker and goal cards today)
In a bot's chat, work appears as one card per task with its title and live state; pressing it opens the task.
- One task with three runs is one card.
- The card changes state without a new message. Its questions can be answered on it.

**R25. The bot list shows who needs you.** M · Change (the highlight comes from worker records today)
- A bot with a task in Needs you or To review is highlighted, without a number, and the highlight clears when none is left.

### F. The bot itself

**R26. Make a bot in one step.** M · Keep, plus starters
Name, look, and optionally a starter: Bug fixer, CI watcher, Reviewer, Dependency updater, Docs keeper, Release notes. A starter fills in the bot's purpose and may bring a schedule, switched off.
- A name and one press make a bot that greets you.
- Each starter creates its purpose text and, if any, its schedule in the off state. Nothing runs until you turn it on.
- A bot proposed by another bot isn't made until you accept.

**R27. Identity, agent and access.** M · Keep
Purpose, model and agent, machine, projects, permission mode, allowed commands, folders it keeps to.
- Each setting changes and survives a restart. Changing the agent keeps the chat, memory and tasks.
- The guard still refuses merges, pushes to the default branch, tags, releases and production deploys by bots and workers where it does today.

**R28. Schedules and webhooks.** M · Keep, results become tasks
- A schedule set for the next minute fires and opens a task (R1). A webhook call to the local address does the same.
- A bot can propose a schedule; it stays off until you turn it on.
- If the last firing's task is Planned, Working, or in Needs you with an open question or permission or because you stopped it, the new firing is skipped and recorded, and the task says how many were skipped.
- If it is in Needs you because it failed or stopped without handing in, the new firing runs, so one bad night doesn't end the schedule. The old task closes as "Replaced by the next run", unless it has commits, uncommitted edits, a PR or proof; then it stays.
- A task in To review never blocks the next firing.
- A schedule's firing for a bot on a linked machine opens its task on that machine, by the same skip and replace rules, and the task shows here too. If that machine runs an older Zoes without tasks, the prompt goes to the bot's Home chat and no task opens.

**R29. Memory that learns from review.** M · Change (suggestions come only from chat)
- When the bot suggests a memory in a turn started by your send-back or comment, the suggestion shows on that task, quoting you. It is in no prompt until you accept.
- The turn that carries a send-back or comment tells the bot to suggest one when your words should hold next time.
- An accepted fact is in the bot's next turn. You can edit and remove facts, and undo the nightly tidy-up, as today.

**R30. Skills, connectors, suggestions.** M · Keep
Connectors are the tools a bot can use: MCP servers added by address and token, as today. Reaching a bot from Slack and the like is a different thing and a non-goal.
- Existing pages and approvals keep working and their tests pass.
- Accepting a suggested next step opens a Planned or Working task for it.

**R31. How much a bot does at once.** S · New
Per bot: how many tasks from its queue run at once, 1 unless you change it.
- With a limit of two, two of three tasks work and one is Planned.
- Lowering the limit stops nothing that is running.

### G. Holding up

**R32. pocketd owns it all.** M · Keep, for every new record
- Two clients on one pocketd show the same task state within 2 seconds of a change by either.
- Tasks, hand-ins, proof, rounds and decisions survive a restart of pocketd and of the app.
- *(P)* A client that doesn't offer the new capability gets no new message types, and its `bot.tasks.v1` replies are unchanged.
- *(D)* The new app on a pocketd without the capability hides Tasks, and chat works. iOS is covered by the shared golden files only.
- Create, start, reorder, approve, send back, stop, close, reopen and delete, sent twice with one request id, happen once.
- When two clients decide on the same revision, the first counts. The second is refused, changes nothing, and is shown the first.

**R33. History is kept.** M · Change (today it goes 15 days after a session closes)
- A task, its hand-ins, proof, checks, decisions and comments stay until you delete the task or its bot, even after its sessions are pruned.
- Only an Approved or Closed task can be deleted. It asks first, then removes the task with its proof and comments, and leaves branch, worktree and PR alone.
- *(P: with the clock moved 16 days past the close of its sessions.)* The task still has all of the above.
- For a pruned run the task says the full log is no longer available, and still shows summary, changed files and proof.
- Deleting a bot says how many tasks go with it and how many are still working. On confirming, its runs stop first, then the bot, its tasks and their files are removed. Branches with commits and worktrees with uncommitted work stay.

**R34. Bots on other machines.** M · Change (the bots work there; each new task action must be forwarded)
- For a bot on a linked machine, its tasks are in the same list and each action works and is tested one by one: create, reorder, start, approve, send back, comment, answer, stop, close, reopen, open proof. *(Two isolated pocketds on one computer.)*
- When that machine is offline, its tasks stay visible from a copy kept on this computer, marked offline with "Last updated" and the time, since the copy may be out of date. Actions are off, with the reason.
- What the copy doesn't hold, such as a diff or a file never opened here, says it needs that machine.
- Within 5 seconds of the link reconnecting, the list shows the real state and the mark goes away. How soon a dropped link is tried again stays as it is for every linked machine.

**R35. What is there now survives.** M · New
- On first start with existing data, no bot, chat, memory, schedule or worker record is lost.
- Worker runs started from a bot's Home chat that ended, whether done, failed or stopped, appear as Closed, "From before tasks", with how they ended. None is ever To review, and none sends a notification.
- Unfinished ones from the Home chat appear in the state they are in.
- Worker runs started by an automation before this change aren't turned into tasks; they stay in that automation's history, where they are today.

**R36. The Board is untouched.** M · Keep
- No changed file has `board` in its path, and Board's tests pass unmodified.
- Filing, starting, commenting on and being woken by tickets work as today. A bot task never creates, links to or moves a ticket, and a session started from the Board isn't a run of a task.

**R37. Empty, loading, failed.** M · New
*(D)* Each cell is a state with its own element id:

| Screen | States |
|---|---|
| Tasks list | no bots; no tasks; nothing waits on you; no match for the filter; loading; couldn't load, with Retry; some machines offline |
| Task page | loading; couldn't load, with Retry; deleted elsewhere; its machine offline; no changes; diff no longer available; log no longer available |
| Send back, Comment, Answer | sending; failed, with the text kept and Retry; refused because the task changed |
| Approve, Merge, Stop, Close, Reopen, Delete | in progress; failed, with the reason; refused because the task changed |
| New task | nothing to send yet; sending; failed, with the text kept |
| Task card in chat | each of the six states; task deleted |

- All new text is in the product's voice, says Zoes, and works in light and dark. *(Screenshots of each screen in both.)*

**R38. Bots stay opt-in.** M · Keep
The feature stays behind Settings › Experiments › Bots, off by default. The setting's text describes tasks and review.
- Off: nothing of bots or tasks shows, and no bot notification arrives. Turning it on shows existing bots and tasks without a restart; turning it off deletes nothing.
- It is a setting of this app, not of pocketd, as today. Off hides bots here, while their queues and schedules keep running, since another client may be using them. The setting's text says so, and that pausing a bot is what stops it.
- The lead's morning note says, first, how to turn it on.

## Non-goals

| Not building | Why |
|---|---|
| Any change to the Board, or turning tasks into tickets | The owner's rule. A ticket is work you hand to a session; a task is work a bot answers for |
| A task board with columns | The Board is that. Review is a list you work through |
| Approval by a bot, or auto-approval | It would remove the point of the product. Quiet ends (R13) handle the noise |
| Group chats between bots | The owner decided groups are sidebar folders |
| Talking to a bot from Slack, Discord, Telegram and similar | They need external accounts and a relay service, can't be verified in this run, and pull the product toward a chat assistant |
| Voice, avatars that talk, personality features | Doesn't help anyone review work |
| Marketplace, sharing or importing bots | Doesn't serve J1–J7 |
| New iOS screens | iOS can't be built or tested on this machine. Wire changes are additive so the app keeps working |
| Token or money budgets per bot | Nothing to build on, and not every agent reports usage, so a limit would hold for some bots and silently not for others. R10 shows the cost instead |
| Progress bars and percentages | Not knowable; the owner already rejected them |
| Video recording made by Zoes | A bot can attach a video file as proof; Zoes doesn't record one |

## Departures from earlier decisions

- **"Unread is a highlight, never a number."** Kept. Group headings in the task list still show a count, as the current list does.
- **"New bot = mascot, colour and name."** Still all that is required. Starters are one optional row.
- **"A comment never starts a turn" (2026-12-18).** Changed: a comment the bot never sees is a dead end. It still decides nothing.
- **Goals.** The word leaves the UI. Request, criteria, checks and retries become part of the task, so there is one object to understand.

## The night test

The product is right if this works from start to finish on an isolated build (F), with Bots turned on:

1. In the evening, give one bot three tasks. A second bot has a schedule.
2. Close the app. pocketd keeps going.
3. In the morning, open the review list. One task waits with a question, two are To review, and the scheduled run that found nothing isn't there.
4. Answer the question. That task goes back to work and is still Working when the review ends.
5. Open the first To review task: read the summary, the diff, a screenshot, and one check marked "Not checked". Approve it.
6. Send the second back with a line note. Round 2 comes in on the same branch, showing only what changed since.
7. Approve it. The list says nothing waits on you, and shows the task from step 4 as Working.

## Decisions

1. *Owner-only approval, with a quiet way out.* Without the second, nightly runs would bury the first.
2. *One task, many runs.* Listing each worker makes the owner assemble the story themselves.
3. *pocketd opens tasks and gathers facts.* Work a bot forgot to mention, or misreported, is the work most worth seeing.
4. *Approve and merge are separate.* Accepting work and shipping it carry different risk, and not all work has a PR.
5. *"To review" rather than "In review".* Two meanings of that phrase already exist.
6. *A new record, with goals underneath.* The Engineering lead's call. Goals are tested and hold the criteria and retry rules; the owner's decision doesn't belong in them.
7. *Promise the branch, not the worktree.* Closing a worker deletes its worktree, so a promise to keep it would break. The branch holds the commits.
8. *Token budgets are cut, token display stays.* The Engineering lead found no base for a budget. Showing what an agent reported is honest even when some report nothing; enforcing a limit on it isn't.
9. *Old runs are history.* Backfilling them as To review would hand the owner a pile of fake reviews on the first morning.
10. *Off by default.* Turning bots on for every user is a release decision the owner hasn't made. Bots also start with automatic access, and the guard that blocks merges and pushes to main runs only on Claude.
11. *"Finished without an error" is not "passed".* Zoes knows how a command ended, not what it proved.
12. *A failed scheduled run doesn't block the next.* Skipping on every Needs you would let one failure silently end a schedule; letting each failure stay would pile them up.
13. *A decision counts for what you saw.* A commit after the hand-in doesn't forbid approval, it asks you to look again.
14. *A task answers only for its workers' worktrees.* In a folder you share with the bot, its commit can't be told from yours, and blaming the task for your commit is worse than missing one the bot was told not to make.
