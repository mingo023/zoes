-- A bot's thread has an id of its own, and names the session that runs it. Until now the session was the thread.
CREATE TABLE zoes_bot_threads_new (
	id         TEXT PRIMARY KEY,
	bot_id     TEXT NOT NULL REFERENCES zoes_bots (id) ON DELETE CASCADE,
	session    TEXT NOT NULL DEFAULT '', -- '' until it has started
	title      TEXT NOT NULL, -- '' for the session's
	batch      TEXT NOT NULL DEFAULT '', -- the message of the main chat that shows the threads started together
	owed       INTEGER NOT NULL DEFAULT 0, -- the main chat asked for something and hasn't heard back
	untold     TEXT NOT NULL DEFAULT '', -- the report waiting for the main chat, as JSON
	error      TEXT NOT NULL DEFAULT '', -- why it never started
	done       INTEGER NOT NULL DEFAULT 0,
	created_at INTEGER NOT NULL
);
INSERT INTO zoes_bot_threads_new (id, bot_id, session, title, done, created_at)
	SELECT session, bot_id, session, '', done, 0 FROM zoes_bot_threads;
DROP TABLE zoes_bot_threads;
ALTER TABLE zoes_bot_threads_new RENAME TO zoes_bot_threads;
CREATE INDEX zoes_bot_threads_bot ON zoes_bot_threads (bot_id);

-- What was said in a bot's main chat and its threads.
CREATE TABLE zoes_bot_messages (
	seq       INTEGER PRIMARY KEY AUTOINCREMENT,
	id        TEXT NOT NULL UNIQUE,
	bot_id    TEXT NOT NULL REFERENCES zoes_bots (id) ON DELETE CASCADE,
	thread_id TEXT NOT NULL DEFAULT '', -- '' in the main chat
	main      INTEGER NOT NULL DEFAULT 0, -- a thread's message the main chat shows too
	message   TEXT NOT NULL -- as JSON
);
CREATE INDEX zoes_bot_messages_thread ON zoes_bot_messages (bot_id, thread_id, seq);
