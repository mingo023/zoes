package orch

import (
	"log"

	"pocketd/internal/proto"
)

// Ended waits for what session said in turn, now over, to reach its timeline. reply is the item with its last answer,
// "" for none; over is false when a later turn has begun or a message waits to start one.
func (e *Engine) Ended(session string, turn int64) (reply string, over bool) {
	e.awaitTurnEnd(session, turn)
	reply, _ = e.store.replyItem(session, turn)
	last, _ := e.store.turn(session, 0)
	queued := false
	if err := e.store.db.QueryRow(queuedAfter, session, turn).Scan(&queued); err != nil {
		log.Printf("orch: queue of %s: %v", session, err)
	}
	return reply, (turn == 0 || last == turn) && !queued
}

// Steps are the tool calls and thoughts of session's timeline between item and the message before it.
func (s *Store) Steps(session, item string) ([]proto.Item, error) {
	return s.queryItems(`SELECT body FROM items WHERE session_id = ?1 AND parent_tool = '' AND kind IN ('tool', 'thinking')
		AND seq < (SELECT seq FROM items WHERE session_id = ?1 AND item_id = ?2)
		AND seq > COALESCE((SELECT MAX(seq) FROM items WHERE session_id = ?1 AND parent_tool = '' AND kind IN ('user', 'assistant')
			AND seq < (SELECT seq FROM items WHERE session_id = ?1 AND item_id = ?2)), 0)
		ORDER BY seq`, session, item)
}
