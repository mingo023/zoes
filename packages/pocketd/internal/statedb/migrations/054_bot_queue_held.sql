-- A copy of another computer's bot stays unpaused; its owner's pause holds only its task queue here.
ALTER TABLE bots ADD COLUMN queue_held INTEGER NOT NULL DEFAULT 0;
