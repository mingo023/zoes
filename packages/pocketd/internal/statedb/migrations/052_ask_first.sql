-- A session a bot ran acted unasked behind the bots' guard, which went with them. Each is listed here until it has
-- been launched again, asking, and saved so.
CREATE TABLE ask_first (
	agent TEXT PRIMARY KEY
);
INSERT OR IGNORE INTO ask_first SELECT agent FROM bot_runs WHERE agent != '';
