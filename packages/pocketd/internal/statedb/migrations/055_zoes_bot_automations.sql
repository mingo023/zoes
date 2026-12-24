-- An automation of a bot has no project. SQLite can't drop a NOT NULL, so automations is rebuilt, and runs with it:
-- dropping automations would cascade to them.
CREATE TABLE automations_new (
	id              TEXT PRIMARY KEY,
	project_id      TEXT REFERENCES projects(id) ON DELETE CASCADE,
	zoes_bot_id     TEXT REFERENCES zoes_bots(id) ON DELETE CASCADE,
	tree            TEXT,
	name            TEXT NOT NULL,
	prompt          TEXT NOT NULL,
	provider        TEXT NOT NULL,
	schedule        TEXT NOT NULL,
	enabled         INTEGER NOT NULL DEFAULT 0,
	next_run_at     INTEGER NOT NULL DEFAULT 0,
	access          TEXT NOT NULL DEFAULT '',
	new_worktree    INTEGER NOT NULL DEFAULT 0,
	base            TEXT NOT NULL DEFAULT '',
	model           TEXT NOT NULL DEFAULT '',
	effort          TEXT NOT NULL DEFAULT '',
	created_by      TEXT NOT NULL DEFAULT '',
	bound           TEXT NOT NULL DEFAULT '',
	webhook         INTEGER NOT NULL DEFAULT 0,
	webhook_secret  TEXT NOT NULL DEFAULT '',
	position        INTEGER NOT NULL,
	webhook_token   TEXT NOT NULL DEFAULT '',
	bot_id          TEXT NOT NULL DEFAULT '',
	created_by_bot  TEXT NOT NULL DEFAULT '',
	enabled_by      TEXT NOT NULL DEFAULT '',
	enabled_at      INTEGER NOT NULL DEFAULT 0,
	time_zone       TEXT NOT NULL DEFAULT '',
	results_to      TEXT NOT NULL DEFAULT '',
	only_when_found INTEGER NOT NULL DEFAULT 0,
	CHECK ((project_id IS NULL) != (zoes_bot_id IS NULL))
);
INSERT INTO automations_new (id, project_id, tree, name, prompt, provider, schedule, enabled, next_run_at, access, new_worktree, base, model, effort,
		created_by, bound, webhook, webhook_secret, position, webhook_token, bot_id, created_by_bot, enabled_by, enabled_at, time_zone, results_to, only_when_found)
	SELECT id, project_id, tree, name, prompt, provider, schedule, enabled, next_run_at, access, new_worktree, base, model, effort,
		created_by, bound, webhook, webhook_secret, position, webhook_token, bot_id, created_by_bot, enabled_by, enabled_at, time_zone, results_to, only_when_found
	FROM automations;

CREATE TABLE runs_new (
	id            TEXT PRIMARY KEY,
	automation_id TEXT NOT NULL REFERENCES automations_new(id) ON DELETE CASCADE,
	status        TEXT NOT NULL,
	trigger       TEXT NOT NULL,
	why           TEXT NOT NULL DEFAULT '',
	summary       TEXT NOT NULL DEFAULT '',
	started_at    INTEGER NOT NULL DEFAULT 0,
	finished_at   INTEGER NOT NULL DEFAULT 0,
	agent_id      TEXT NOT NULL DEFAULT '',
	terminal_id   TEXT NOT NULL DEFAULT '',
	access        TEXT NOT NULL DEFAULT '',
	worktree      TEXT NOT NULL DEFAULT '',
	turn_after    INTEGER NOT NULL DEFAULT 0,
	turn_prompt   TEXT NOT NULL DEFAULT '',
	turn_entry    TEXT NOT NULL DEFAULT '',
	position      INTEGER NOT NULL,
	quiet         INTEGER NOT NULL DEFAULT 0
);
INSERT INTO runs_new (id, automation_id, status, trigger, why, summary, started_at, finished_at, agent_id, terminal_id, access, worktree, turn_after, turn_prompt, turn_entry, position, quiet)
	SELECT id, automation_id, status, trigger, why, summary, started_at, finished_at, agent_id, terminal_id, access, worktree, turn_after, turn_prompt, turn_entry, position, quiet
	FROM runs;

DROP TABLE runs;
DROP TABLE automations;
ALTER TABLE automations_new RENAME TO automations;
ALTER TABLE runs_new RENAME TO runs;
CREATE INDEX automations_project ON automations (project_id);
CREATE INDEX runs_automation ON runs (automation_id);
