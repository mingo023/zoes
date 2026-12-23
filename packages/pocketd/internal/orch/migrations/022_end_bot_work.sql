-- Bots are gone. A worker a bot queued until its owner said Start would now start unasked, and a hand-off has no
-- Home chat to run in, so both end here, with the messages and the hand-off starts bots left waiting. What another
-- session sent a paused bot ends too: the pause held it back, and now the chat's next turn would let it out unasked.
UPDATE delegations SET status = 'cancelled', delivery = 'disposed', settled_at = strftime('%s', 'now') * 1000
WHERE status IN ('queued', 'starting', 'working') AND (isolation = 'home' OR awaits_start != 0);
UPDATE queue SET state = 'cancelled' WHERE origin IN ('handoff', 'ticket') AND state IN ('pending', 'sending', 'held');
UPDATE queue SET state = 'cancelled'
WHERE state = 'held' AND sender != '' AND CASE WHEN json_valid(refs) THEN EXISTS (SELECT 1 FROM json_each(refs) WHERE value = 'paused') END;
UPDATE outbox SET state = 'failed', last_error = 'bots were removed' WHERE kind = 'handoff.home' AND state IN ('pending', 'running');
