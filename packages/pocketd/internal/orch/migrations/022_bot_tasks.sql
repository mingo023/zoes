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
	owes          TEXT NOT NULL DEFAULT '',   -- what a step left to do: start, remind, stop or tell, and its key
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
