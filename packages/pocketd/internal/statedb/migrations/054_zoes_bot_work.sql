ALTER TABLE zoes_bots ADD COLUMN paused       INTEGER NOT NULL DEFAULT 0;
ALTER TABLE zoes_bots ADD COLUMN notify_needs INTEGER NOT NULL DEFAULT 1;
ALTER TABLE zoes_bots ADD COLUMN notify_done  INTEGER NOT NULL DEFAULT 1;

CREATE TABLE zoes_bot_threads (
	session TEXT PRIMARY KEY, -- its agent id
	bot_id  TEXT NOT NULL REFERENCES zoes_bots (id) ON DELETE CASCADE,
	done    INTEGER NOT NULL DEFAULT 0
);

-- Where a line of a bot's MEMORY.md came from; the file holds the memory.
CREATE TABLE zoes_bot_memory (
	id         INTEGER PRIMARY KEY,
	bot_id     TEXT NOT NULL REFERENCES zoes_bots (id) ON DELETE CASCADE,
	line       TEXT NOT NULL,            -- '' for one that was forgotten
	was        TEXT NOT NULL DEFAULT '', -- what it replaced; '' for one that was added
	author     TEXT NOT NULL,            -- user | bot
	session    TEXT NOT NULL DEFAULT '',
	created_at INTEGER NOT NULL
);
CREATE INDEX zoes_bot_memory_bot ON zoes_bot_memory (bot_id);

-- What a bot's session was last told of its memory and the other threads, as JSON.
CREATE TABLE zoes_bot_given (
	session TEXT PRIMARY KEY,
	bot_id  TEXT NOT NULL REFERENCES zoes_bots (id) ON DELETE CASCADE,
	given   TEXT NOT NULL
);
