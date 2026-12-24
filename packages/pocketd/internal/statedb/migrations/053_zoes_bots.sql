-- The bots table is an earlier bot feature's, which left with its rows in place.
CREATE TABLE zoes_bots (
	id         TEXT PRIMARY KEY,
	name       TEXT NOT NULL,
	project_id TEXT REFERENCES projects (id) ON DELETE SET NULL,
	provider   TEXT NOT NULL,
	model      TEXT NOT NULL,
	effort     TEXT NOT NULL,
	access     TEXT NOT NULL,
	session    TEXT NOT NULL DEFAULT '', -- its main chat's agent id
	created_at INTEGER NOT NULL
);
