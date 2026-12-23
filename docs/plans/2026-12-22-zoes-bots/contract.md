# Contract: bot tasks

Engineering lead, 2026-12-22. Built from PRD Draft 4 and `design.md` Draft 1, on `7c19cf84`. This is what the workers share: names, shapes and rules here are literal. If the code forces a change, change this file in the same edit and tell the other workers. Everything is planned; nothing here is built yet.

Three corrections to PRD Draft 4 are assumed (sent to the Product designer, no answer yet): the 5 seconds in R34 count from the link reconnecting; R16 covers a branch checked out elsewhere; R18 and R25 are Change.

## 1. Names

| Thing | Name |
|---|---|
| Cap | `bot.tasks.v2` (`CapBotTasksV2`). `bot.tasks.v1` stays served, unchanged |
| Wire prefix | `bottask.` (the `bot.task.*` names belong to v1) |
| Go package | `internal/bottask`: store, state machine, service. It imports `orch`; `orch` never imports it |
| Host side | `internal/orchhost/bottask.go` implements `bottask.Host` (sessions, projects, pull requests) |
| Wire handlers | `internal/wsserver/bottaskv2.go`, `internal/proto/bottaskv2.go` |
| Tables | `bot_tasks`, `bot_task_*` in `orchestrator.db`, migrations `022_bot_tasks.sql`, `023_bot_task_reason_branch.sql` |
| Rust model | `agents/src/bots/work.rs` (`WorkTask`, `WorkRow`, …). It replaces v1's `tasks.rs`, which nothing shows any more |
| Rust views | `pocket/src/bots/tasks/*`, replaced in place |

**Ids.** Task `bt_<16 hex>`, run `br_…`, hand-in `bh_…`, proof `bp_…`, finding `bf_…`, event `be_…`. On the wire `taskId` is always a bot task. A worker's delegation id, which v1 calls `taskId`, is `workerId` in v2. No file, table or verb may contain `board`.

**Identity.** `(botId, taskId)`. A bot's id is unique on a pocketd, which knows where the bot runs, so clients never send a host. Replies about a linked host's bot carry session and request ids tagged with `hosts.Tag`, as `retagTask` does. Times are unix ms.

## 2. States

`state`: `planned`, `working`, `needs`, `review`, `approved`, `closed`. Clients draw an unknown state or reason as its plain text, never crash.

| state | `reason` values |
|---|---|
| `planned` | `queued` (waits its turn), `start` (waits for Start), `paused` |
| `working` | `running`, `handing_in`, `reminded` (asked once to hand in), `paused` (no run is active and the bot is paused; only rows say it, the task keeps the reason it had) |
| `needs` | `question`, `permission`, `failed`, `start_failed` (twice in a row), `not_handed_in`, `stopped`, `branch_gone`, `branch_elsewhere`, `reopened` |
| `review` | `""` |
| `approved` | `""` |
| `closed` | `owner`, `nothing`, `before` (from before tasks), `replaced` |

`reasonText` carries the exact error, question, folder or the bot's reason.

### Transitions

`bottask.Step(Task, Event) (Task, []Effect, error)` is a pure function. Anything not listed is refused with `conflict` and changes nothing. A verb that carries a `revision` is checked for that first: a different one is `stale`, whatever the state. So the second of two decisions on one revision is `stale`, and the re-read shows the first in `decision`.

| From | Event | To | Also |
|---|---|---|---|
| – | opened by a bot, worker start, hand-off, schedule, webhook | `working/running` | |
| – | created by the owner, or a suggestion accepted | `planned/queued`, or `planned/paused` | pump the queue |
| – | opened by a bot whose `NewWork` is `ask` | `planned/start` | |
| `planned` | its turn comes, or Start / Start now | `working/running` | refused while the bot is paused |
| `planned` | bot paused / resumed | `planned/paused` / `planned/queued` | `start` keeps its reason |
| `planned/start` | Start, or its held worker is started from its card | `working/running` | ignores the limit |
| `working` | question or permission opened | `needs/question` or `needs/permission` | the run stays active |
| `review`, `needs` but `stopped` | question or permission opened by a comment's turn or a second opinion | `needs/question` or `needs/permission` | the hand-in still stands |
| `needs/question`, `needs/permission` | last open request settled | `review` if the hand-in still stands and its turn is over; `working/handing_in` if its turn still runs; else `working/reminded` if reminded this round; else `working/running` | allowed at the limit and while paused |
| `working` | hand-in stored | `working/handing_in` | |
| `working/handing_in` | that turn ended, **even by a crash or by Stop** | `review` | gather facts first; a crash goes to activity |
| `working` | no active run, no hand-in, not yet reminded this round | `working/reminded` | one turn asking for a hand-in |
| `working/reminded` | that turn ended with none | `needs/not_handed_in` | `lastReply` |
| `working` | a run crashed, or its host was lost, with no hand-in this round | `needs/failed` | a worker that never started, and a run cancelled though nobody asked, count as crashed |
| `working` | a start of Zoes's own (the bot's session, a send back, a retry) failed | the first: stays `working/running`, Zoes tries once more after 5 s; the second in a row → `needs/start_failed` | a start that works, or the owner's Retry, clears the count |
| `working` | quiet end by the bot | `closed/nothing` | refused with commits, uncommitted edits, a PR, proof, an open request, or a task the owner created |
| `needs/failed`, `start_failed`, `branch_gone`, `branch_elsewhere` | Retry | `working/running` | same round; sends what was not delivered again, a send back's notes included |
| `working` but `handing_in`, `needs` with an active run | Stop | `needs/stopped` | open requests are withdrawn; never reminds |
| `review` with an active run | Stop | `review` | ends a second opinion or a comment's turn |
| `needs` but a question or permission | hand-in stored, then its turn ended | `review` | as from `working` |
| `needs` but a question or permission | the owner prompts a run's session directly, or a worker is started | `working/running` | same round |
| `working`, `needs`, `review` | comment | unchanged | the bot gets a turn; only what that turn does can change the state |
| `review` | a run starts a worker, or the branch gains a commit **a run is seen to make** | `working/running` | same round; it must hand in again |
| `review` | a commit from anywhere else | `review` | `changedSince: true` |
| `review`, `needs` but a question or permission | Send back | `working/running`, round + 1 | bot paused → `planned/paused` with the lowest `queue_ord`; on resume it starts at once, even at the limit |
| `review` | Approve, or merge from Zoes | `approved` | |
| any but `approved`, `closed` | Close | `closed/owner` | stops active runs |
| `approved` | merge from Zoes | `approved` | event `merged` |
| `approved` | Close | `closed/owner` | |
| `approved`, `closed` | Reopen | `review` with a hand-in **in this round**, else `needs/reopened` | same round; an earlier round's hand-in stays readable and can't be approved |
| `approved`, `closed` | Delete | gone | |
| `needs/failed`, `start_failed`, `not_handed_in` | next firing of the same schedule | `closed/replaced` | only with no commits, edits, PR or proof |

What a client may offer (`actions` on the wire), from the same table:

| State | `actions` |
|---|---|
| `planned` | `start` (not while paused), `move` (owner's and suggested tasks), `close` |
| `working` | `comment`, `stop`, `close` |
| `needs/question`, `needs/permission` | `comment`, `stop`, `close` |
| `needs/failed`, `start_failed`, `branch_gone`, `branch_elsewhere` | `retry`, `sendback`, `comment`, `close`; `stop` with an active run |
| `needs/stopped`, `not_handed_in`, `reopened` | `sendback`, `comment`, `close`; `stop` with an active run |
| `review` | `approve`, `sendback`, `comment`, `close`; `review` with a diff; `merge` with an open PR; `stop` with an active run |
| `approved` | `reopen`, `close`, `delete`; `merge` with an open PR |
| `closed` | `reopen`, `delete` |

Rules that go with it:

- **Active run:** its turn runs, its session has a queued or held prompt for this task, a worker of it is unsettled, or its background work is held. A run in the Home chat counts only for the turn that opened, named or was woken for the task.
- **A hand-in stands** until its task is sent back, a run starts a worker, or an active run commits.
- **When a task goes idle** (no active run, no open request) the outcome comes from facts, never from the reason it had: a standing hand-in → `review`; else a crash → `needs/failed`; else reminded this round → `needs/not_handed_in`; else remind. A reminder turn that asks, crashes or is retried therefore can't strand a task. Test: every event sequence up to four long, and no `working` task without an active run lacks a next event.
- **The next firing of a schedule**, by its last task: `planned`, `working`, `needs/question`, `needs/permission` or `needs/stopped` → skipped, `skipped` + 1, event `skipped`. Anything else → the firing runs. The old task closes as `replaced` only by the row above. For a bot on a linked computer the same holds there, by its last task on that host (section 6).
- **Waits** (20 s sweep, 60 s without a live run, 10 s comments, 5 s start retry) are fields of one `bottask.Timing` with these defaults, so tests can shorten them. A pocketd under test runs with the defaults: nothing shortens a wait there today.
- **A question beside other work:** any open request puts the task in `needs`, even while another run works.
- **Queue:** one `queue_ord` per bot over `planned` tasks made by the owner or from a suggestion. The pump starts the first when the bot isn't paused and fewer than `tasksAtOnce` queue tasks are `working`. Only tasks that came through the queue count, also after an answer or a send back put them back to work. Work from chat and schedules starts at once and doesn't count.
- **Sweep:** every 20 s, and at start, a `working` task with no active run gets the event it missed.
- **Zoes closes no session of an open task** (not `approved` or `closed`). Today a closing chat cancels and closes the workers it started (`orch.dropChildren`), so a new Home chat would end a worker in review. Add `Engine.Keep func(session string) bool`; `dropChildren` skips a child it says yes to. The owner closing a worker's session themselves is allowed, and send back then goes on by the branch.
- **Live steps:** `orch.Sink.OnWork` hears every written tool and task-list item, a bot's own session included; it already has a listener, so add to it. `bottask` maps the session to its task and pushes `get` and `activity`, which keeps R6's 2 seconds.

## 3. Storage

`internal/orch/migrations/023_bot_task_reason_branch.sql` adds `bot_tasks.reason_branch TEXT NOT NULL DEFAULT ''`.

`internal/orch/migrations/022_bot_tasks.sql`:

```sql
CREATE TABLE bot_tasks (
	id            TEXT PRIMARY KEY,
	bot_id        TEXT NOT NULL,
	title         TEXT NOT NULL,
	request       TEXT NOT NULL,
	files         TEXT NOT NULL DEFAULT '[]',
	project       TEXT NOT NULL DEFAULT '',
	origin        TEXT NOT NULL,              -- owner bot schedule webhook suggestion
	origin_id     TEXT NOT NULL DEFAULT '',   -- the automation or suggestion
	origin_name   TEXT NOT NULL DEFAULT '',
	goal_id       TEXT NOT NULL DEFAULT '',
	state         TEXT NOT NULL,
	reason        TEXT NOT NULL DEFAULT '',
	reason_text   TEXT NOT NULL DEFAULT '',
	round         INTEGER NOT NULL DEFAULT 1,
	reminded      INTEGER NOT NULL DEFAULT 0, -- the round it was last reminded in
	start_fails   INTEGER NOT NULL DEFAULT 0,
	standing      INTEGER NOT NULL DEFAULT 0, -- its last hand-in still stands
	skipped       INTEGER NOT NULL DEFAULT 0, -- firings skipped because of it
	changed_since INTEGER NOT NULL DEFAULT 0,
	queue_ord     INTEGER,
	owes          TEXT NOT NULL DEFAULT '',   -- what a step left to do: start, again, remind, stop or tell, and its key
	last_reply    TEXT NOT NULL DEFAULT '',
	decision      TEXT NOT NULL DEFAULT '',   -- JSON Decision
	created_at    INTEGER NOT NULL,
	state_at      INTEGER NOT NULL,
	updated_at    INTEGER NOT NULL
);
CREATE INDEX bot_tasks_list ON bot_tasks (bot_id, state, state_at);
CREATE UNIQUE INDEX bot_tasks_goal ON bot_tasks (goal_id) WHERE goal_id != '';

CREATE TABLE bot_task_runs (
	id          TEXT PRIMARY KEY,
	task_id     TEXT NOT NULL,
	round       INTEGER NOT NULL,
	kind        TEXT NOT NULL,              -- own worker handoff review
	actor       TEXT NOT NULL,              -- the bot's id for own and handoff, else the worker's title
	actor_name  TEXT NOT NULL,
	agent       TEXT NOT NULL,
	session_id  TEXT NOT NULL DEFAULT '',
	worker_id   TEXT NOT NULL DEFAULT '',   -- delegations.task_id
	branch_id   TEXT NOT NULL DEFAULT '',
	state       TEXT NOT NULL,              -- starting working asking done failed stopped
	report      TEXT NOT NULL DEFAULT '',
	error       TEXT NOT NULL DEFAULT '',
	worked_ms   INTEGER NOT NULL DEFAULT 0,
	usage       TEXT NOT NULL DEFAULT '',   -- JSON proto.TurnUsage; '' = not reported
	last_turn   INTEGER NOT NULL DEFAULT 0, -- the last turn counted in worked_ms and usage
	turn        INTEGER NOT NULL DEFAULT 0, -- the turn of a Home chat that named the task
	told        INTEGER NOT NULL DEFAULT 0, -- the bot knows how this worker ended
	continued   INTEGER NOT NULL DEFAULT 0, -- a new worker on an old branch
	counted     INTEGER NOT NULL DEFAULT 0, -- how it ended is part of the task's state
	started_at  INTEGER NOT NULL,
	ended_at    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX bot_task_runs_task ON bot_task_runs (task_id, started_at);
CREATE INDEX bot_task_runs_session ON bot_task_runs (session_id);

CREATE TABLE bot_task_branches (
	id       TEXT PRIMARY KEY,
	task_id  TEXT NOT NULL,
	project  TEXT NOT NULL,                 -- the main checkout, read when the worktree is gone
	host     TEXT NOT NULL DEFAULT '',      -- the linked host its worker ran on; '' = here
	tree     TEXT NOT NULL DEFAULT '',
	branch   TEXT NOT NULL,
	base     TEXT NOT NULL,                 -- the commit it started from
	returned TEXT NOT NULL DEFAULT '',      -- its head at the last send back
	pr       TEXT NOT NULL DEFAULT ''       -- JSON proto.PRRef
);
CREATE INDEX bot_task_branches_task ON bot_task_branches (task_id);

CREATE TABLE bot_task_handins (
	id         TEXT PRIMARY KEY,
	task_id    TEXT NOT NULL,
	round      INTEGER NOT NULL,
	run_id     TEXT NOT NULL,
	summary    TEXT NOT NULL,
	decisions  TEXT NOT NULL DEFAULT '[]',
	open       TEXT NOT NULL DEFAULT '[]',
	checks     TEXT NOT NULL DEFAULT '[]',
	facts      TEXT NOT NULL DEFAULT '',    -- JSON Facts, set when the turn ends
	created_at INTEGER NOT NULL
);
CREATE INDEX bot_task_handins_task ON bot_task_handins (task_id, round, created_at);

CREATE TABLE bot_task_proof (
	id         TEXT PRIMARY KEY,
	task_id    TEXT NOT NULL,
	round      INTEGER NOT NULL,
	run_id     TEXT NOT NULL,
	kind       TEXT NOT NULL,               -- image file link output
	caption    TEXT NOT NULL DEFAULT '',
	name       TEXT NOT NULL DEFAULT '',
	size       INTEGER NOT NULL DEFAULT 0,
	file_id    TEXT NOT NULL DEFAULT '',    -- botstore.KeepFile
	url        TEXT NOT NULL DEFAULT '',
	command    TEXT NOT NULL DEFAULT '',
	output     TEXT NOT NULL DEFAULT '',
	created_at INTEGER NOT NULL
);
CREATE INDEX bot_task_proof_task ON bot_task_proof (task_id, round, created_at);

CREATE TABLE bot_task_comments (
	task_id    TEXT NOT NULL,
	id         TEXT NOT NULL,
	round      INTEGER NOT NULL,
	kind       TEXT NOT NULL,               -- comment sendback reply
	author     TEXT NOT NULL,               -- owner, or a bot's id
	body       TEXT NOT NULL,
	notes      TEXT NOT NULL DEFAULT '[]',
	created_at INTEGER NOT NULL,
	sent_at    INTEGER NOT NULL DEFAULT 0,  -- when it reached the bot's queue
	PRIMARY KEY (task_id, id)
);

CREATE TABLE bot_task_findings (
	id         TEXT PRIMARY KEY,
	task_id    TEXT NOT NULL,
	run_id     TEXT NOT NULL,
	branch_id  TEXT NOT NULL,
	head       TEXT NOT NULL,
	path       TEXT NOT NULL,
	line       INTEGER NOT NULL,
	side       TEXT NOT NULL,               -- old new
	body       TEXT NOT NULL,
	created_at INTEGER NOT NULL
);
CREATE INDEX bot_task_findings_task ON bot_task_findings (task_id, created_at);

CREATE TABLE bot_task_events (
	seq        INTEGER PRIMARY KEY AUTOINCREMENT,
	task_id    TEXT NOT NULL,
	id         TEXT NOT NULL UNIQUE,
	at         INTEGER NOT NULL,
	body       TEXT NOT NULL                -- JSON Event
);
CREATE INDEX bot_task_events_task ON bot_task_events (task_id, at, seq);

-- What a linked host last said of its bots' tasks, read while it is offline.
CREATE TABLE bot_task_mirror (
	host       TEXT NOT NULL,
	bot_id     TEXT NOT NULL,
	task_id    TEXT NOT NULL,
	part       TEXT NOT NULL,               -- row get activity comments changes request
	body       TEXT NOT NULL,
	updated_at INTEGER NOT NULL,
	PRIMARY KEY (host, bot_id, task_id, part)
);

CREATE TABLE bot_task_requests (
	bot_id TEXT NOT NULL,
	id     TEXT NOT NULL,
	hash   TEXT NOT NULL,
	result TEXT NOT NULL,
	at     INTEGER NOT NULL,
	PRIMARY KEY (bot_id, id)
);

-- One-time work that is done, by name.
CREATE TABLE bot_task_marks (name TEXT PRIMARY KEY, at INTEGER NOT NULL);

ALTER TABLE delegations ADD COLUMN bot_task TEXT NOT NULL DEFAULT '';
-- It was cancelled though nobody asked for it: its session died.
ALTER TABLE delegations ADD COLUMN lost INTEGER NOT NULL DEFAULT 0;
CREATE INDEX delegations_bot_task ON delegations (bot_task) WHERE bot_task != '';
```

`internal/statedb/migrations/051_bot_tasks_at_once.sql`:

```sql
ALTER TABLE bots ADD COLUMN tasks_at_once INTEGER NOT NULL DEFAULT 1;
```

- **Two databases, no shared transaction.** The bot id is plain text here. On start, tasks of a bot that no longer exists are dropped.
- **Opening then delegating** is two steps: open the task, then dispatch with `DelegatePayload.BotTask`. If the dispatch is refused, the new task is removed. If pocketd dies between them, the sweep finds it.
- **Prune** (`orch/store.go`) is not changed: no `bot_task_*` row hangs off a session. When a session is pruned, a run's log is gone (`logGone: true`).
- **Delete a task:** its rows, its proof files (`bot-files/<bot>/<fileId>`), its goal. Never a branch, worktree, session or PR.
- **Delete a bot** (`bots.Dropped` in `cmd/pocketd/bots.go`): stop its runs first, then its tasks, their files and mirror rows.
- **Lines not in SQL:** `botstore.KindTask = "task"`, a new run kind. It is attended. Check every place that switches on a kind: `botstore/{botstore,runs}.go`, `bots/session.go:54`, `daemon/needsyou.go:118` and `:136`, `bots/preamble.go:89` (add its line: "This run is one task your owner gave you. Ask them here; hand it in when you are done."), `mcp/tools_memory.go:175`, `mcp/tools_cards.go:44`.

### First start with old data (R35)

Runs once, in Go, as it reads both databases. The row `old_workers` in `bot_task_marks` says it is done, so a deleted old task doesn't come back:

- Each worker delegation whose parent is a Home chat of a bot → task `bt_w_<delegation id>`, `origin: bot`, one run, created and settled times kept.
- Settled ones → `closed/before`, `reasonText` "Done", "Failed: …" or "Stopped". Live ones → the state they are in. No notification: clients never notify from a first load.
- Workers whose parent is an automation run are left out. Follow-ups on one session (`reactors.go followUp`) join as runs of one task.

## 4. Wire

Requests carry `id` as every message does. **Every verb that changes something carries `requestId`**, minted by the client and kept across retries. `bottask` keeps it in `bot_task_requests`, written in the same transaction as the revision check and the state change: the same id returns the first answer, and the same id with other content is refused with `invalid_request`. Rows last 7 days. `orch`'s receipts can't do this, since approve, move, reopen and delete send no engine command. Engine commands a change leads to use ids derived from the request id.

Go decodes all of them into one struct, `proto.BotTaskRequest`, held in one new field `ClientMessage.BotTask`. Forwarding re-marshals that struct, so a new field can't be forgotten on the way.

Each example below becomes a golden with the name in its heading, in `internal/proto/testdata/golden/{client,server}/`. Where an example is shortened (`{}`, `{…}`), the golden is written in full, and **once slice 0 lands the goldens are the truth**, not this page. Fields marked `?` are left out when empty.

### Reading

**`bottask.list`** — client `bottask_list.json`

```json
{"type":"bottask.list","id":"1","botIds":["bot-1"],"taskIds":[],"projects":["p-1"],"states":["review"],"query":"cart","cursor":"","limit":200,"countOnly":false,"unwatch":false}
```

All fields but `type` and `id` are optional. `limit` 1 to 200, default 200. No `botIds` means every bot of this computer and its linked hosts. `query` matches title and request, ignoring case. `taskIds` reads just those rows. Any `bottask.list` without `unwatch` starts this connection's watch; it covers every task, and `unwatch` ends it. A connection with `bots.host.v1` must name `botIds`.

server `bottask_list.json`

```json
{"type":"bottask.list","id":"1","rows":[{
  "botId":"bot-1","taskId":"bt_1","title":"Keep the cart after sign-in",
  "state":"review","reason":"","reasonText":"","reasonBranch":"","stateAt":1766444400000,"createdAt":1766440800000,
  "origin":"owner","originName":"","project":"p-1","projectName":"store","round":2,
  "preview":"The cart now follows the buyer across sign-in.",
  "queue":{"position":1,"of":3},
  "changedSince":false,"quiet":false,"host":"","copy":false}],
 "counts":{"planned":1,"working":1,"needs":1,"review":2,"approved":4,"closed":9},
 "hosts":[{"host":"studio","name":"Studio","state":"offline","updatedAt":1766444000000}],
 "cursor":"c2"}
```

`project` is the registry project id (`bot.list`'s `projects` are paths). `queue?` only for `planned`. `quiet` is `closed/nothing`. `copy` means the row comes from the mirror. `hosts[].state` is `online`, `connecting`, `offline` or `outdated` (no `bot.tasks.v2` there: "Update Zoes on {name} to review tasks."). `preview` is the question, the summary, the error, the reason or the latest step, 512 bytes at most.

**Order.** `needs`, `review` (both oldest `stateAt` first), `working`, `planned`, `approved`, `closed` (newest first); ties by `taskId`. For one bot, `planned` follows `queue.position`. The server sends this order and the client keeps it with the same rule. All filters are the server's. `counts` covers what matches `botIds`, `projects` and `query`, in every state. Tasks that ended quietly are in `rows` and `counts` only when `states` is `["closed"]`.

**`bottask.get`** — client `bottask_get.json`

```json
{"type":"bottask.get","id":"2","botId":"bot-1","taskId":"bt_1","round":1}
```

`round?` asks for an earlier round's hand-in and proof. server `bottask_get.json`

```json
{"type":"bottask.get","id":"2","botId":"bot-1","taskId":"bt_1","row":{},
 "request":{"text":"Keep the cart after sign-in","criteria":[{"id":"c1","text":"Guest items survive sign-in"}],"files":[{"fileId":"f1","name":"flow.png","path":"/…/flow.png"}]},
 "revision":"9f2c…","runsRevision":"41d0…","rounds":[{"round":1,"handinId":"bh_1","at":1766442000000,"by":"Mira"},{"round":2,"handinId":"bh_2","at":1766444400000,"by":"Mira"}],
 "handin":{"id":"bh_2","round":2,"at":1766444400000,"by":"Mira","summary":"The cart now follows the buyer.",
  "decisions":["Kept guest orders for 30 days"],"open":["Safari wasn't tested"],
  "claimedPr":false,
  "checks":[{"criterion":"c1","text":"Guest items survive sign-in","status":"passed","how":"bun test cart","command":"bun test cart","commit":"a1b2c3d","outdated":false,"source":"seen","runId":"br_2","itemId":"br_2:tool:t9"},
            {"criterion":"c2","text":"No new requests","status":"unchecked","source":""}]},
 "proof":[{"id":"bp_1","round":2,"kind":"image","caption":"Cart after sign-in","name":"cart.png","size":48211,"fileId":"f7","by":"Fix cart","at":1766444300000},
          {"id":"bp_2","round":2,"kind":"output","caption":"","command":"bun test cart","output":"4 pass","by":"Fix cart","at":1766444310000},
          {"id":"bp_3","round":2,"kind":"link","caption":"Preview","url":"https://example.test","by":"Mira","at":1766444320000}],
 "asks":[{"requestId":"r1","agentId":"a7","actor":"Fix cart","kind":"question","at":1766444390000}],
 "runs":[{"id":"br_2","kind":"worker","actor":"","name":"Fix cart","agent":"claude","state":"done","round":2,"sessionId":"a7","sessionOpen":true,"tree":"/…/fix-cart","treeOpen":true,"branch":"fix/cart","workerId":"task9","startedAt":1766442100000,"endedAt":1766444200000,"workedMs":310000,"usage":{"inputTokens":1200,"outputTokens":800},"report":"Done.","error":"","continued":false,"logGone":false}],
 "totals":{"workedMs":620000,"usage":{"inputTokens":2400,"outputTokens":1600},"reported":2,"runs":3},
 "findings":[{"id":"bf_1","runId":"br_3","agent":"codex","branchId":"bb_1","path":"src/cart.ts","line":42,"side":"new","text":"This drops the coupon.","outdated":false}],
 "memory":[{"id":"d1","quote":"Always keep guest carts","text":"Guest carts are kept for 30 days","project":"store"}],
 "latest":{"text":"Ran bun test cart","at":1766444200000},"lastReply":"","skipped":0,
 "decision":{"kind":"sendback","round":1,"at":1766442050000},
 "commentCount":3,"unmerged":2,"unmergedBranches":[{"branch":"fix/cart","unmerged":2}],"actions":["approve","sendback","comment","close","review","merge"],
 "copy":false,"updatedAt":1766444400000}
```

- `row` is a full list row. `handin`, `asks`, `findings`, `memory`, `latest`, `decision` are left out when there are none.
- `checks[].status`: `passed`, `failed`, `unchecked`. `source`: `seen` ("Zoes saw this command finish without an error"), `word` ("Bot's word"), `""` for unchecked. Every criterion has a row. A `seen` check's `itemId` is the id of its command in `bottask.activity`, and its `commit` is the branch's head when the bot named none.
- `decision.kind`: `approve`, `sendback`, `merge`, `close`, `reopen`, `stop`.
- `asks[]` only points at open requests; the client draws them from the session's own request, and answers with today's `permission.resolve`. No new answer verb.
- `actions` lists what the state allows now, so clients hold no copy of section 2. Values: `start`, `move`, `approve`, `sendback`, `comment`, `stop`, `close`, `reopen`, `delete`, `retry`, `review`, `merge`. Empty when `copy` is true.
- `revision` is sha256 over round, latest hand-in id, state and each branch's id and head, sorted. Opaque to clients.
- `runsRevision` is sha256 over the ids of the active runs and each branch's unmerged count, those with none left out. Opaque too; only `get` carries it.
- `row.reasonBranch` is the branch's name when `reason` is `branch_elsewhere` or `branch_gone`, else `""`.
- `unmergedBranches` is `unmerged` by branch name, those with none left out.

**`bottask.changes`** — client `bottask_changes.json`

```json
{"type":"bottask.changes","id":"3","botId":"bot-1","taskId":"bt_1","round":0,"scope":"all"}
```

`scope`: `all`, or `round` (since the last send back). `round` above 0 reads what was saved at that round's hand-in. server `bottask_changes.json`

```json
{"type":"bottask.changes","id":"3","botId":"bot-1","taskId":"bt_1","scope":"all","rewritten":false,"added":7,"removed":2,
 "branches":[{"id":"bb_1","branch":"fix/cart","base":"11aa22b","head":"a1b2c3d","source":"tree",
  "commits":[{"sha":"a1b2c3d","parents":["11aa22b"],"author":"Mira","at":1766444100,"subject":"Keep the cart"}],
  "files":[{"path":"src/cart.ts","status":"M","added":7,"removed":2}],
  "uncommitted":[{"path":"notes.md","status":"?"}],
  "pr":{"repo":"acme/store","number":184,"url":"https://github.com/acme/store/pull/184","state":"OPEN","draft":false,"runs":[{"name":"ci","outcome":"passed","url":"https://…"}],"problem":""}}],
 "noPr":false,"copy":false}
```

`source`: `tree`, `branch`, `pr`, `saved` (only names and counts are left: "The diff is no longer available."). `rewritten`: the send-back point is no longer an ancestor, so everything is shown. `noPr`: the summary claims a PR and none exists. `pr.problem` uses `bot.proof`'s values. `files` stops at 2,000 and `more: true` is added.

**`bottask.diff`** — client `bottask_diff.json`

```json
{"type":"bottask.diff","id":"4","botId":"bot-1","taskId":"bt_1","branchId":"bb_1","path":"src/cart.ts","scope":"all","uncommitted":false}
```

server `bottask_diff.json`: `{"type":"bottask.diff","id":"4","botId":"bot-1","taskId":"bt_1","branchId":"bb_1","diff":{…}}`, where `diff` is a `proto.GitDiff` body, drawn by `git_ui/diff`.

**`bottask.activity`**, **`bottask.comments`** — client: `botId`, `taskId`, `cursor?`, `limit?` (1 to 100, default 50). Newest first. server `bottask_activity.json`, `bottask_comments.json`

```json
{"type":"bottask.activity","id":"5","botId":"bot-1","taskId":"bt_1","cursor":"",
 "events":[{"id":"be_9","at":1766444400000,"kind":"handed_in","actor":{"kind":"bot","name":"Mira"},"runId":"br_1","round":2,"text":"The cart now follows the buyer.","file":"","result":"","requestId":""}]}
```

```json
{"type":"bottask.comments","id":"6","botId":"bot-1","taskId":"bt_1","cursor":"",
 "comments":[{"id":"cm-1","round":1,"kind":"sendback","author":"owner","name":"You","at":1766442050000,"text":"Keep the coupon too",
  "notes":[{"branchId":"bb_1","path":"src/cart.ts","side":"new","line":42,"head":"a1b2c3d","snippet":"restoreCart(buyer)","text":"Coupon is lost here"}]}]}
```

`events[].kind`: `opened`, `queued`, `started`, `step`, `command`, `file`, `question`, `permission`, `answered`, `expired`, `handed_in`, `sent_back`, `commented`, `reported`, `reminded`, `skipped`, `approved`, `merged`, `stopped`, `failed`, `closed`, `reopened`, `crashed`. `actor.kind`: `owner`, `bot`, `worker`, `zoes`. Lifecycle events are stored; `step`, `command` and `file` are read from the session's items and go when the session is pruned. Sorted by `at`, then stored before read, then id, so the order survives a restart.

**`bottask.file`** — client `botId`, `taskId`, `fileId`. server: `{"type":"bottask.file","id":"7","botId":"bot-1","taskId":"bt_1","fileId":"f7","name":"cart.png","data":"<base64>"}`. For a linked host the file is kept here once opened (`botstore.PutFile`).

**`bottask.pr`** — client `botId`, `taskId`, `branchId`. server: `{"type":"bottask.pr","id":"8","botId":"bot-1","taskId":"bt_1","branchId":"bb_1","proof":{…}}`, a `proto.BotProof` body for the merge sheet.

**`bot.starters`** — client: nothing more. server `bot_starters.json`

```json
{"type":"bot.starters","id":"9","starters":[{"key":"ci-watcher","name":"CI watcher","purpose":"Find failing checks, explain the cause and suggest a fix.","schedule":"Every hour"}]}
```

### Changing

Every one answers `bottask.done`, golden `bottask_done.json`: `{"type":"bottask.done","id":"10","botId":"bot-1","taskId":"bt_1","row":{…}}`. After a delete `row` is left out. `skipped: true` on a create says that a firing opened no task, and `taskId` names the one still open.

| Verb | Fields besides `botId`, `taskId`, `requestId` |
|---|---|
| `bottask.create` | no `taskId`; `project`, `text` (1 to 8,000 bytes), `criteria?` (strings, 20 at most), `fileIds?` (from `bot.attachment.put`, 20 at most). `automation?` is only for a linked computer (section 6), and is dropped from any other client |
| `bottask.start` | – |
| `bottask.move` | `before`: a planned task of that bot, or `""` for last |
| `bottask.approve` | `revision` |
| `bottask.sendback` | `revision`, `text`, `notes` (100 at most, as in comments). One of them must be non-blank |
| `bottask.comment` | `text`; `requestId` is the comment's id |
| `bottask.stop`, `bottask.close` | `revision?`, `runsRevision?`: refused stale when the task moved past either |
| `bottask.reopen`, `bottask.retry`, `bottask.delete` | – |
| `bottask.review` | `branchId`, `agent` (a harness bots run on: `claude`, `codex` or an ACP one; any other is refused with `invalid_request`) |
| `bottask.merge` | `revision`, `branchId`, `number`, `proofRevision` (from `bottask.pr`). Squash only, by `mergeWorker`'s checks |

One golden per verb: `bottask_create.json`, and so on. For `bottask.approve`:

```json
{"type":"bottask.approve","id":"11","botId":"bot-1","taskId":"bt_1","requestId":"q-1","revision":"9f2c…"}
```

**Refusals** are the existing error frame with a code. `invalid_request`: bad fields. `not_found`: deleted elsewhere. `conflict`: the state doesn't allow it. **`stale`** (new, `CodeStale`): the revision changed; the client refreshes and says what changed. `unavailable`: the host is offline. `unknown_bot`, `host_outdated`, `bot_paused` as today. `message` in the frame is ready to show.

### Push

golden `bottask_changed.json`

```json
{"type":"bottask.changed","botId":"bot-1","taskId":"bt_1","sections":["list","get","activity"]}
```

`sections`: `list`, `get`, `activity`, `comments`, `changes`. `botId` or `taskId` empty: read everything again. It says what to re-read and never carries data. Coalesced for 150 ms. A client that sees `list` reads that row by `taskIds`; it re-reads the open task's named sections. Only connections with `bot.tasks.v2` get it.

### Additions to existing messages, all optional

| Message | Field |
|---|---|
| `bot.update`, and a bot in `bot.list` | `tasksAtOnce` (1 to 20) |
| `bot.create` | `starter` (a key). pocketd saves the purpose, and the schedule switched off |
| bot in `bot.list` | `attention`: `needs`, `review` or left out (R25) |
| timeline `Work` cards, hand-off items and `Delegation` | `botTask`: the task's id, so Chat can draw one card per task |
| automation run | `botTask`, and `why: "previous"` for a skipped firing |
| memory draft | `botTask`, `quote` |
| suggestion accepted | its reply gains `botTask` |
| `proto.TurnUsage` | recorded for Claude and Codex too |

### Client-only state

In `desktop.json`: filters, drafts (new task, comment, send back with notes, keyed by bot, task and round), scroll and selection, muted bots. Notifications (R23) are the client's: it compares a row's old and new `state`, never on first load.

## 5. Bot tools (MCP)

For bots and their workers. `task` may be left out when the calling session belongs to exactly one open task.

| Tool | Who | Input | Does |
|---|---|---|---|
| `bot_task_open` | bot | `title`, `request`, `criteria?`, `project?`, `clientRequestId?` | Opens a task for work the bot does itself. Returns `task` |
| `bot_task_attach` | bot, worker | `task?`, one of `path`, `url` or `command` + `output`; `caption?` | Adds proof to this round. `path` goes through `bots.MaySend` with the run's worktree added |
| `bot_task_submit` | bot | `task?`, `summary`, `checks?` `[{criterion, status, how, command?, commit?}]`, `decisions?`, `open?` | Hand-in. Refused while another run of the task is active |
| `bot_task_nothing` | bot | `task?`, `reason` | Quiet end |
| `bot_task_findings` | the review run only | `findings` `[{path, line, side, text}]` | Second opinion |
| `bot_task_read` | bot, worker | `task?` | Request, criteria, last hand-in, what was sent back, comments |
| `delegate_task` | bot | new `botTask?` | Without it: the session's task, else the task of the hand-off behind the turn, else a new one |

- `goal_open` opens a task too and returns its id. `goal_check`, `goal_retry` and `goal_status` keep working on the goal beneath. `goal_update` with `state: done` is refused for a task's goal: "Hand the task in with bot_task_submit". Approve sets the goal done, Close closes it.
- A scheduled run told to report only what it finds replies `Quiet: …` today (`automation.QuietAsk`). That reply counts as `bot_task_nothing` with its reason, under the same refusals. If refused, the run is treated as ended with no hand-in, so the bot is reminded. Every schedule's prompt also names both tools.
- `task_comments` and `task_comment` accept a `bt_` id.
- **No tool approves, reopens, deletes or closes another task.** Every changing verb is `Own` in `peer/check.go`; a bot's identity isn't the owner.
- No task opens for: the greeting, look-around, tidy-up, or a turn with `OriginTicket`. In a ticket turn `bot_task_open` is refused, and `delegate_task`, `goal_open` and adoption open none; the calls work as for a bot without tasks. The same holds for what continues it (`orch.Store.ForTicket`): its workers' turns, their questions and wakes, and what it hands to another bot. A wake that also brings other work is an ordinary turn, as is the owner's next one. Naming a task that exists still works. A prompt sent to a session on a linked computer says so with `aboutTicket` on `agent.prompt`; the pocketd there takes it only from its linked parent, queues it as `OriginTicket` and answers from its own record. A pocketd that doesn't know the field ignores it: one without `bot.tasks.v2` has no tasks to open.

### What a turn is told

To a bot's own session: `CmdMessageSend`, `Mode: queue`, new `Origin: OriginTask` (`"task"`), `Refs: [taskId]`. To a worker: see "Who hands in". `WakeBot` isn't touched.

- **First turn:** request, criteria with ids, file paths, project, "Hand it in with bot_task_submit".
- **Comments:** all within 10 s of the first, or at once when the task is `working` with nothing running, in one turn, to the active run's session or else the session that handed in.
- **Send back:** your comment, each note as `path:line` with its snippet, criteria that failed, and "suggest a memory if this should hold next time".
- **Approval:** a line in front of the bot's next turn. It starts none.
- **Reminder:** once a round.

### Who hands in

**Always the bot that answers for the task, every round.** A worker only reports. So a prompt to a worker (send back, comment) goes out as `goal_retry`'s does: `CmdMessageSend` with `Origin: OriginContext` and `Refs: [orch.RefFollowUp]`. That ref makes `orch.followUp` open a follow-up delegation, which carries `bot_task` over, and its settling wakes the bot. A prompt with `OriginTask` would start a turn nobody tracks (`prompted` in `reactors.go`), so `OriginTask` is only for the bot's own sessions.

The wake's text names the task, says what was sent back, and asks for a hand-in. If the bot's session that started the worker has closed, `bottask` sends that turn itself: to the task's own session if open, else the bot's Home chat, else a new `KindTask` session. A new worker (2 and 3 below) is started from that same session.

### Where a send back goes

1. The worker's session is open → a prompt there.
2. It is closed, its worktree exists → a new worker in that worktree (`existing_worktree`), uncommitted edits kept.
3. The worktree is gone, the branch exists → a new worktree on it (`NewWorktree.Branch`).
4. The branch is checked out in another folder → `needs/branch_elsewhere`, `reasonText` names the folder.
5. No branch → `needs/branch_gone`. A branch no hand-in had commits on doesn't count: pocketd removes a dead worker's empty one, so a new worker starts afresh.
6. The task never had a worker → the bot's session that did it, or a new `KindTask` session.

In 2 and 3 the new worker is told the request, the last hand-in and what was sent back, and its run has `continued: true`. `DelegatePayload` gains `Branch` and `Worktree` for this, and `Started` for work its owner already let start; only pocketd may set them. Tasks with several branches send each note to its branch's worker, and the comment to all.

### "Zoes saw this command"

At hand-in, `source: seen` needs all of: the run is on Claude or Codex; an item of this task has the same command text after trimming the ends; it ended without an error; it ended after the branch's last commit. Otherwise `word`.

### Diff

`base` is the commit the worker's branch started from, saved when the worker starts. Everything = `merge-base(base, head)..head`, or from the merge base with the mainline when that is newer, so commits a rebase or merge took in aren't the task's. Since sent back = `returned..head` when `returned` is an ancestor. Read from the worktree, else the branch in `project`, else `gh pr diff`, else what the hand-in saved. A worker that ran on another machine is read from its branch in `project` or on `origin`, else from the PR.

## 6. Linked hosts

- The bot's host owns its tasks. Every verb is forwarded there with the same `requestId`; replies are retagged: `runs[].sessionId`, `asks[].requestId`, `asks[].agentId`, `events[].requestId`.
- One keeper per linked host with bots here: a connection with `bots.host.v1` and `bot.tasks.v2` that lists with `botIds`, watches, and writes each row to `bot_task_mirror`. It saves `get` for tasks in `needs` and `review`, and any part a client opened. Once the host shows online, it reads each task's request once, beside the watch, and keeps it as the `request` part, so an offline search matches it. Nothing waits for that read; a dropped link stops it and the next takes what is missing.
- It wakes on `Manager.Changed()`. It must not reuse `relayTasks`' fixed 5 s wait, or R34's 5 seconds after the link returns can't hold.
- Offline: reads answer from the mirror with `copy: true` and `updatedAt`; a part it lacks and every change answer `unavailable`.
- A bot moved to another computer: tasks stay where they were opened, readable here from the mirror. Its queued tasks are created again on the new host and closed on the old one. A task that waits for Start or was sent back stays, as creating it again would lose that. A task that stayed takes only `close`, `reopen`, `approve` and `delete`, and `get` lists only those in `actions`.
- **A firing opens its task on the bot's host.** The schedule stays here and fires here. This computer sends the host `bottask.create` with the whole automation, over the keeper's connection, once the host announced `bot.firings.v1`. The host does what it does for its own bots: the skip and replace rules, the project of that name (none for one that reports to the Home chat), the bot's access, the session and the quiet rule. The task's origin is the schedule, and here it shows as a copy. The run in the automation's history names that task and ends as it does: `waiting` on a question or permission, `failed` when it needs the owner for another reason, `cancelled` when it is stopped or deleted.
- The project sent is the one the automation's folder belongs to, also when the folder is a worktree. A folder in no project sends none.
- A firing is sent once. When the link drops before the answer, the run fails here, though the host may have opened the task.
- **A move stops what the bot is running, where it runs**, both when it moves off a host and when it moves to one, as the owner's Stop would: each task at work, asking or with a run still going, whatever the task came to, ends as `needs` with `stopped` there, and one already handed in goes to review. The old host opens nothing more from the bot's queue. A host that is offline is told once it is back. A firing's run counts as stopped at once.
- The computer the bot moved to never stops a task it only shows, so two gaps stay: a run that goes on after its task went to review ends by itself when nothing else of the bot is at work on that host, and so does a task opened there so shortly before the move that this computer hadn't heard of it.
- **A host without `bot.firings.v1`** gets the prompt in the bot's Home chat and opens no task. The run's history can then say "Session closed" while the turn still goes, as on `main`.

## 7. Who builds what

Shared files have one owner. Nobody else edits them; ask the owner.

| Slice | Worker | Owns |
|---|---|---|
| **0. Wire** (first; lands `proto/bottaskv2.go` before anything else) | Wire | `internal/proto/{bottaskv2,messages,version}.go` and all goldens, `internal/peer/check.go`, `packages/protocol/src`, `ZoesKit/Sources/Wire`, `agents/src/{caps,event}.rs`, `agents/src/outbox/bots.rs`, `agents/src/bots/work.rs`, `.ui-review/fixture/fixture.ts` with every verb and state of R37. Also the optional fields: `internal/proto/{bots,botverbs,orchestrator,automation}.go`, `agents/src/{bots,agents,delegations,items}.rs`, `hosts/src/session.rs` |
| **1. Core** (starts with 0; lands `bottask`'s types and the `Service` interface first, so slice 2 can compile) | Go | Both migrations, `internal/bottask`, `internal/orch` changes, `internal/orchhost/bottask.go`, `internal/mcp/tools_bottask.go`, `delegate_task`, rules in `internal/bots`, `internal/botstore` (`KindTask`, `tasks_at_once`), `internal/automation` skip and quiet rules |
| **2. Serving** | Go, after 1's store compiles | `internal/wsserver/bottaskv2.go`, the switch in `wsserver.go`, `wsserver/bots.go`, `internal/hosts` keeper and mirror, `cmd/pocketd` wiring, usage for Claude and Codex, starters |
| **3. Desktop** | Desktop, after 0 | `pocket/src/bots/**` but `origin.rs`, `bot_chat/cards.rs`, `capture/bots.rs`, `desktop/alerts.rs`, `settings/experiments.rs`, `modals/new_bot*`, `modals/bot_settings*`, a hook for notes in `git_ui/diff*`, `store/src/prefs/bots.rs`, one `Overlay` variant for the task sheets (`desktop/chrome.rs`, `modals.rs`), the card call sites in `bot_chat.rs` and `bot_chat/{message,workers}.rs`, and the `botTask` line in `automations/logic.rs` |
| **4. End to end** | Wire worker again, with QA | `e2e/bot_task_*_test.go`, the real app on a real pocketd. **Starts now:** a script mode for `e2e/fakeclaude` and `e2e/fakecodex` |

**Script mode of the fake agents** (QA's shape). When a prompt contains `<match>` anywhere, the fake runs the lines of `$HOME/fake-script/<match>`: `put-file <path> <text>`, `exec <command>` (really runs, real exit code, recorded as a command item), `mcp <tool> <json>`, `ask <question>`, `await <word>`, `usage <in> <out> <cached>`, `say <text>`, `crash`. Existing one-line prompts keep working.

**All slices share this one working tree.** A compile error in a file you don't own is its owner's: wait or tell them, never edit it. Nobody commits, stashes, checks out or resets.

**Screens (owner, 23:30):** the UI/UX designer decides the whole bot UI. Slice 3 builds a screen once `design.md` marks it Final, exactly, motion included. Until then it does logic, state, wiring and capture steps. Old layouts bind nobody.

**Build order otherwise** is the PRD's: the loop, then what flows into it, then the rest.

**Reuse** (answers `design.md`): `git_ui/diff` rows and gutter, `bot_chat/{ask,question,proof,merge}`, `bots/tasks/{list,detail,composer}` layout and width probe, `modals/new_bot`. `bot_chat/review.rs` sends to a worker directly, so its send path is not reused. Captures: the UI/UX designer records motion on this machine themselves, so no new capture API. Slice 3 gives them the capture build's path and the fixture steps as soon as Tasks draws.

### Checks before a slice is done

- Go: `gofmt`, `go vet`, staticcheck, tests of the packages it touched, then `scripts/go-test-shard.sh unit`. Desktop: `cargo fmt`, build, `clippy -D warnings`, tests of the workspace.
- Board gate, untracked files too: `(git diff --name-only origin/main; git status --porcelain) | grep -i board` prints nothing. Board's tests in Go and Rust pass.
- `bot.tasks.v1` goldens unchanged.
- One cargo build at a time: one `target/`, 15 GB of RAM.

## Decisions

- **New package, not a bigger `orch`.** The state machine is a pure function over plain data and is tested without an engine. `orch` gains one column, one origin and three payload fields.
- **`bottask.*` verbs** rather than new meanings for `bot.task.*`: an old client gets v1 exactly as before.
- **State is stored, not derived on read.** The list spans bots and hosts, sorts by when a state began, and drives notifications; v1's read of every delegation can't do that.
- **The push only says what to re-read.** Two clients then can't disagree about order, and a lost push costs one read.
- **The outcome of an idle task is computed from facts**, after QA showed that rows keyed on the reason could strand it.
- **A failed start is tried once more by Zoes, then never again on its own** (R12).
- **`actions` comes from pocketd.** The rules in section 2 exist once.
- **Files for a new task are uploaded**, not named by path. The bot may run on another computer.
- **Mute is the app's**, like the Bots switch: it is about this desktop's notifications.
- **A comment on a task never uses `WakeBot`.** That is the Board's path.
- **A comment doesn't wait its 10 s on a `working` task with nothing running.** The wait kept the bot's place, so a queued task started up to 10 s late.
- **Go reply types are `Work*`** (`proto/bottaskv2.go`), requests one `BotTaskRequest`; Rust and Swift use the same names.
- **Accepting a suggestion** is `bottask.create` with `suggestionId`. `project` may be empty for a bot of no project.
- **`bottask.file` replies with `taskId` and `bottask.pr` with `botId`**, as every other task reply does.
- **A commit's `at` is unix seconds**, as `git.log`'s. Every other time is unix ms.
- **`cursor` is always sent** on list, activity and comments replies; `""` is the last page. Unmarked optional check fields are left out when empty.
- **`bot.starters` is part of `bot.tasks.v2`**, decoded into `BotTaskRequest`, `Own` in `peer`.
- **A refusal's text is the error frame's `message`**, not `text`.
- **`bot.tasks.v2` joins `ServerCaps` with the handlers** (slice 2), never before.
- **An unknown state in `states` is refused.**
- **A `taskIds` read returns quiet tasks too**, so a chat card can draw one; clients hide them unless `states` is `["closed"]`. `counts` isn't narrowed by `taskIds`.
- **Planned order:** a list whose `botIds` is exactly one bot sorts planned by `queue.position` (unqueued after, newest first); any other sorts newest first.
- **A row's `project` and a list's `projects` are the registry project id.** `bot.list`'s `projects` and `bottask.create`'s `project` are paths.
- **Slice 0 also owns** `agents/src/{agents,delegations,items}.rs`, `hosts/src/session.rs` and `.ui-review/fixture/bottask.ts` (the fake tasks, imported by `fixture.ts`).
- **A host's copy of a bot follows its pause and `tasksAtOnce`** by a `bot.update` on the keeper's connection (which also offers `bots.v2`): on connect, on each change, and before each `bottask.create`. A copy is otherwise refreshed only when the bot is shipped.
- **A copy's pause holds only its task queue** (`bots.queue_held`, which only `bottask` reads). `paused` stays false on a copy, so wakes, chat, hand-offs and Board go on as before. A first shipment sets the hold; after that only the owner's `bot.update` changes it, since a shipment can be older than what was told.
- **A `bots.host.v1` connection reaches only bots shipped here.** The link names no computer, so the first bot it names pins it to that bot's owner.
- **A forwarded `bottask.create` names its project**, and the host takes its own of that name. A search also asks each online host, and matches the titles and requests saved here.
- **A starter's schedule runs in the bot's project**, or the first listed for a bot of none, since a run needs one.
- **With no project listed the schedule waits for one.** The bot keeps the starter's key (`bots.starter`, migration 053), and `automations` lists it, only to a client with `bot.tasks.v2`, as `{"id":"starter_<botId>","name","prompt","provider","folder":"","schedule","enabled":false,"botId"}`. `automation.save` with a folder makes it an automation of that id, off whatever it asks, and clears the key in the same transaction. `automation.enable` and `automation.run` are refused `invalid_automation`, "Choose a project to turn this on." `automation.delete` or deleting the bot forgets it. A bot that moves takes it along: it stays with the bot on the owner's computer, as every wake does. The scheduler never sees it, so it can't fire.
- **A turn's `inputTokens` is what wasn't read from cache**: Claude's input plus cache writes, Codex's input less its cached part.
- **The owner's `agent.prompt` to a linked host's session is sent on**, a worker's as a Home chat's: the desktop's request for changes on a worker's pull request goes to its own pocketd. A worker a bot started on its host is followed first when this computer hasn't yet. A worker this computer delegated to a host still refuses it once its result came back.
- **A forwarded `bottask.get` follows the sessions it names**, so their asks are answerable here, and waits at most 3 s for it. A session's timeline read gets 2 s before its asks are kept without it. When a link returns, asks are mirrored before the `bottask.changed` push.
- **On a host too old for bot tasks**, the bot's Planned tasks stay here, and a read with nothing saved is refused `host_outdated`.
- **`bot_task_open`'s `project` and a delegation's are paths**, as `delegate_task`'s always was.
- **A hand-off isn't given the task's goal**: that would take it from the bot that answers for the task. A worker is, while the goal is still that bot's and open.
- **A goal opens a task only where its session may open one**; in a session already on a task the goal stays without.
- **A lesson's quote may come from the owner's comment on the turn's task**, which sits inside a prompt Zoes wrote.
- **An automation run that has a task leaves the next firing to the task** (section 2), not to "Still working". Run now still refuses while a run is active.
- **The fake agents' script mode** picks the script the prompt names last, so a prompt quoting a name runs it again; chat mode only; a `crash` ends a worker `cancelled`.
- **A crash is told from a stop by a recorded fact**: `delegations.lost`, and for the bot's own session whether anybody asked to close it since its last turn began. Board's run reports are unchanged. The owner closing a chat is a stop.
- **Zoes retries only its own starts.** A bot hears of a worker that never started and may start another.
- **A worker started while the bot hands in** takes the hand-in back (`working/running`). A commit before that turn ends belongs to the hand-in.
- **Retry and Start are refused with `bot_paused`** while the bot is paused; a hand-in while in review is refused.
- **Comments not yet sent hold the reminder back**, and a comment from before a Stop goes with the next one, so it can't start stopped work again.
- **A planned task moving in its queue pushes `list` with no `taskId`**: the others' places move too.
- **With no session of the bot's and a chat that doesn't come up** (agents aren't resumed after a restart), the turn goes to a new session of the task's own.
- **A turn open when its session closed for good is over**: a restart without resuming agents leaves the row open, so readers in `orch/bottask.go` end it at the close.
- **A bot's task tells which session it runs in** by the run's id, kept in `bot_runs.automation`.
- **git is read in `bottask` itself**; `bottask.Host` starts, closes and finds sessions, lists projects, and speaks to GitHub.
- **A worker that goes on with another's work ignores the limit on workers at once.** It takes a place that was already had.
- **`delegate_task` is never refused for its project.** A path Zoes doesn't list leaves the task with none; `orch` decides where work may run. A hand-off opens its task at once, whatever `NewWork` says.
- **`orch.Change.Requests` names sessions whose questions changed**, so `bottask` looks without polling.
- **On a task a bot left behind when it moved**, only Approve, Close, Reopen and Delete work. What was running on it was stopped by the move.
- **A worker's session kept for an open task stays open after Approve or Close**, even when the chat that started it has closed.
- **Stop and Close take an optional `revision`**, the one the owner was looking at; a task that moved past it refuses as stale (design.md's QA note).
- **Stop and Close also take an optional `runsRevision`** (design.md's warning snapshot); Approve, Send back and Merge ignore it. A new commit already changes `revision`; this adds a run replaced under it, and a count that moved because the mainline did or a pull request merged. It is compared beside `revision`, so git's facts are read at the check, not inside the SQL transaction.
- **`reasonBranch` is a name, not a branch id**: a gone branch with nothing saved is in no `bottask.changes`.
- **A seen check's `itemId` is an activity event's id**, not the chat item's, so a press on it can find the row.
- **A bot's session that takes no prompt within 60 s is a failed start.** It is closed, so the second try goes to a new one.
- **A question open when pocketd stops is over.** Its request closes as `gone`, activity tells of no answer, and a session that lived through it asks again under a new id.
- **A second opinion acts on no task but the one it reads, and there only with `bot_task_findings`, `bot_task_attach` and `bot_task_read`.** It hands in, comments on, ends, opens and starts nothing (`delegate_task` is refused too, since its workers would end with it), whichever task it names, and it isn't told of approvals in the bot's place.
- **What the owner wrote on a task and hasn't sent is this app's**: one draft per task in `desktop.json`, pinned to the round and `revision` it was begun at. Once either moved it isn't sent until the owner has looked at it again.
- **`workedMs` counts the turn still going**, so a run at work never reads as none.
- **A second opinion runs at ask**, whatever its bot's access: its run kind is `review`, which a change of the bot's access doesn't reach, and the bot's commands without asking (`allow`) don't count for it. On Codex that is the read-only sandbox; Claude asks its owner before it changes anything.
- **A task's branch stays when its worktree is cleaned up** until a remote or the mainline has its commits. Another local branch on the same commit, as a second opinion's `review-<id>`, no longer lets it go. A review's own branch goes with its worktree, unless the owner let the reviewer commit: then `review-<id>` stays with that commit, and the task isn't told.
- **A commit in review is the owner's unless a run is seen to make it**: the run's session, on any agent, ran `git commit`, `merge`, `rebase`, `cherry-pick`, `revert`, `am` or `pull` while the commit was made: the command's span meets the commit's second or the 3 s after it, since a call is stamped when pocketd reads it. The commit's author isn't looked at. A worker whose agent records no commands is taken at its word while it works in the branch's worktree. The owner's commit only marks `changedSince`; a run's takes the task back to `working` even after that mark. A second opinion's commit counts as the owner's, and so does one made through a script, an alias or a tool, which no command shows. An owner's commit during a run's own git command, or up to 3 s before it, counts as the run's.
- **While a merge runs, nothing else changes its task.** GitHub takes no merge back, so other requests are refused `conflict` until it is written down, and a second merge waits and then answers for what the first did. The claim is in memory, not stored: one that dies with pocketd locks nothing. If GitHub merged just before that, the task stays in review until the next Merge, which finds the pull request merged and approves.
- **Approve ends no second opinion and drops no comment.** The opinion runs to its end, its findings land on the approved task and its session closes. A comment still in its 10 s goes out, and its answer is kept if it comes within a day. Close stops both. An approved task takes no new work, so a comment on it only gets an answer.
- **Reopening a task takes back the word of its approval** when the bot hasn't heard it yet.
- **`delegation.botTask` is empty for a worker without a task**: `-`, which marks one that is to get none, stays inside pocketd.
- **What a bot changes in a project with its own session isn't recorded** (R7 and R13 speak of the task's branch, commits and uncommitted edits). A task's changes are those of its workers' worktrees. The bot's rules forbid it to change a project itself, its sessions run in its own folder, and in the shared checkout its commits couldn't be told from the owner's.
- **An idle task of a paused bot stays `working`, its row's reason `paused`, until the bot resumes** and only then gets the reminder, since a reminder is a turn and pausing starts nothing new (R3). R12's 60 seconds are about a run a restart killed: that task goes to `needs/failed` while paused too.
- **`noPr` shows for a summary that speaks of a pull request, unless it says there is none** ("I opened no PR"). A plan to open one still counts as a claim: a line too many is better than a false claim passing.

- **The Bots experiment is a setting of one desktop, and pocketd isn't told.** While it is off there, queues and schedules keep running, and bots work and ask as before. No question or permission is answered or dismissed because this desktop hides it: another client can answer it meanwhile, and it is listed again here when Bots is turned on. It waits as long as any request does, by the rule below.
- **A request of a task's run waits 24 hours**, whoever opened the task and whatever the agent, and so does one in an automation's run. Any other waits 10 minutes. Whether a request is a task's is looked up when the 10 minutes pass, so it needs no word from the agent. Then it is denied: Activity gets an `expired` event, and `asks` keeps the last expired request of the round, with `expired: true` and what it asked in `text`, until something is handed in or another request opens. It can't be answered. A run whose agent ends its turn on that denial is `failed` with "Nobody answered its request within 24 hours", not `stopped`: nobody stopped it. This holds for a worker's run too, and its bot is told the same. A turn the owner stopped is `stopped`, however soon after an expiry.

## Known gaps and not checked yet

- **A bot's worker started on another linked computer keeps that computer's 10 minutes** (against R18.4). That pocketd gets a launch that names no task, and `delegation.botTask` goes only to clients. When the request ends there, this computer isn't told why, so the task shows no `expired` event or request. Closing it needs a new launch field behind a capability, kept with the session there, and the answer sent back.
- A bot shipped while paused by a pocketd from before the task list stays held on the host after a resume, since that pocketd never sends `bot.update`. A task made for it on the host would wait; its owner has no task list to see it.
- Claude's turn usage is summed per message from the transcript and its sub-agents'. Compaction, title and side-question calls aren't in it, so they aren't counted: they aren't the task's turns. A background sub-agent's tokens count in the next turn that ends.
- Codex's turn usage is what each thread's running total grew by. A turn joined under way reports none.
- `automation.save` has no request id. A client that sends `enabled: true` while choosing a waiting schedule's project, and sends it again, turns the schedule on; send `false`.
- On a linked host slow enough to pass those limits, a `get` can list an ask this computer can't answer yet; `permission.resolve` says it is no longer open until the follow finishes.
- That a cancelled worker's session stays open on a real pocketd. An engine test shows it.
- Swift can't be compiled here.
- Once the owner closes a worker's session, its worktree goes, and a pull request is read and merged only from a worktree. Until a send back opens one again the task says the pull request couldn't be read, and Merge isn't offered.
