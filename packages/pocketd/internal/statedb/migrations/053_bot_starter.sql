-- The starter whose schedule the bot has yet to be given a project, '' none.
ALTER TABLE bots ADD COLUMN starter TEXT NOT NULL DEFAULT '';
