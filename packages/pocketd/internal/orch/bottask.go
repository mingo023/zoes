package orch

import (
	"encoding/json"
	"slices"
	"strings"
	"time"

	"pocketd/internal/proto"
)

// SentBack opens what a worker's prompt says when its bot's owner sent the work back; the wake that follows repeats it
// from there.
const SentBack = "Your owner sent this work back."

// NoTask is the BotTask of a delegation that belongs to no task and is to get none: its task was deleted, or it ran
// before there were tasks.
const NoTask = "-"

// Turn is one turn of a session; EndedAt is 0 while it runs.
type Turn struct {
	ID, StartedAt, EndedAt int64
	State, Error           string
	before                 int
}

// turnsOf reads turns. One its session was in when pocketd went, and never came back from, ended as the session did.
const turnsOf = `SELECT t.id, t.started_at, CASE WHEN t.ended_at = 0 AND s.status = 'closed' THEN s.closed_at ELSE t.ended_at END,
	CASE WHEN t.ended_at = 0 AND s.status = 'closed' THEN 'cancelled' ELSE t.state END, t.error, t.results_before
	FROM turns t LEFT JOIN sessions s ON s.id = t.session_id WHERE t.session_id = ? `

// TurnsAfter are session's turns past turn after, oldest first.
func (s *Store) TurnsAfter(session string, after int64) ([]Turn, error) {
	rows, err := s.db.Query(turnsOf+`AND t.id > ? ORDER BY t.id`, session, after)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []Turn
	for rows.Next() {
		var t Turn
		if err := rows.Scan(&t.ID, &t.StartedAt, &t.EndedAt, &t.State, &t.Error, &t.before); err != nil {
			return nil, err
		}
		out = append(out, t)
	}
	return out, rows.Err()
}

// LastTurn is session's newest turn; zero when it has had none.
func (s *Store) LastTurn(session string) Turn {
	var t Turn
	s.db.QueryRow(turnsOf+`ORDER BY t.id DESC LIMIT 1`, session).
		Scan(&t.ID, &t.StartedAt, &t.EndedAt, &t.State, &t.Error, &t.before)
	return t
}

// turnShown is how long after an agent took a prompt its turn may still be unwritten.
const turnShown = 10 * time.Second

// Prompted are the turns of session past turn after that a prompt naming one of refs started or was steered into, each
// with that prompt's refs. waiting says one more is queued, held by a pause or on its way. With no refs any prompt counts.
func (s *Store) Prompted(session string, refs []string, after int64, now time.Time) (turns map[int64][]string, waiting bool, err error) {
	names := func(got []string) bool {
		return refs == nil || slices.ContainsFunc(got, func(r string) bool { return slices.Contains(refs, r) })
	}
	queue, err := loadQueue(s.db, session, true)
	if err != nil {
		return nil, false, err
	}
	for _, e := range queue {
		if names(e.Refs) && (e.State != EntryHeld || pausedEntry(e)) {
			waiting = true
		}
	}
	all, err := s.TurnsAfter(session, after)
	if err != nil {
		return nil, false, err
	}
	turns = map[int64][]string{}
	var since int64
	if len(all) > 0 {
		// A prompt may have waited for the first of them since the turn before it began.
		s.db.QueryRow(`SELECT COALESCE(MAX(started_at), 0) FROM turns WHERE session_id = ? AND id < ?`, session, all[0].ID).Scan(&since)
	} else {
		since = max(now.Add(-turnShown).UnixMilli(), s.LastTurn(session).EndedAt)
	}
	rows, err := s.db.Query(`SELECT payload, state, CASE WHEN json_valid(result) THEN COALESCE(json_extract(result, '$.started'), 0) ELSE 0 END, created_at FROM outbox
		WHERE session_id = ? AND kind = ? AND (state IN ('pending', 'running') OR state = 'done' AND created_at >= ?) ORDER BY id`, session, EffTurnStart, since)
	if err != nil {
		return nil, false, err
	}
	defer rows.Close()
	for rows.Next() {
		var payload, state string
		var started bool
		var at int64
		if err := rows.Scan(&payload, &state, &started, &at); err != nil {
			return nil, false, err
		}
		var p TurnPayload
		json.Unmarshal([]byte(payload), &p)
		if !names(p.Refs) {
			continue
		}
		i := slices.IndexFunc(all, func(t Turn) bool {
			if state == "done" && !started {
				return t.StartedAt <= at && (t.EndedAt == 0 || at <= t.EndedAt)
			}
			return t.StartedAt >= at
		})
		switch {
		case i >= 0:
			turns[all[i].ID] = append(turns[all[i].ID], p.Refs...)
		case state != "done", started && now.UnixMilli()-at < turnShown.Milliseconds():
			waiting = true
		}
	}
	return turns, waiting, rows.Err()
}

// TurnResult is what the result that ended t reported it used, nil for nothing; ok is false until that result is
// written, which is after the turn is.
func (s *Store) TurnResult(session string, t Turn) (usage *proto.TurnUsage, ok bool) {
	var raw string
	if s.db.QueryRow(`SELECT COALESCE(json_extract(body, '$.usage'), '') FROM items WHERE session_id = ? AND kind = 'result' AND parent_tool = '' ORDER BY seq LIMIT 1 OFFSET ?`,
		session, t.before).Scan(&raw) != nil {
		return nil, false
	}
	if raw != "" {
		usage = &proto.TurnUsage{}
		json.Unmarshal([]byte(raw), usage)
	}
	return usage, true
}

// TurnReply is what session said last in turn.
func (s *Store) TurnReply(session string, turn int64) string { return s.reply(session, turn) }

// CloseAsked says somebody closed session since its last turn began, rather than its agent dying.
func (s *Store) CloseAsked(session string) bool {
	var yes bool
	s.db.QueryRow(`SELECT EXISTS (SELECT 1 FROM outbox WHERE session_id = ?1 AND kind = ?2
		AND created_at >= COALESCE((SELECT MAX(started_at) FROM turns WHERE session_id = ?1), 0))`, session, EffClose).Scan(&yes)
	return yes
}

// Holds says background work keeps session from being done.
func (s *Store) Holds(session string, now time.Time) bool {
	var yes bool
	s.db.QueryRow(`SELECT EXISTS (SELECT 1 FROM held WHERE session_id = ? AND until_at > ?)`, session, now.UnixMilli()).Scan(&yes)
	return yes
}

// Undelivered says a worker's result is still on its way to the session that started it.
func (d Delegation) Undelivered() bool {
	return d.Terminal() && (d.Delivery == DeliverPending || d.Delivery == DeliverQueued || d.Delivery == DeliverWaiting)
}

// HandoffsOf are the hand-offs the running turn of a Home chat is for.
func (s *Store) HandoffsOf(session string) []Delegation {
	ids := handoffTasks(s.db, session, s.LastTurn(session).ID)
	var out []Delegation
	for _, id := range ids {
		if ts, err := s.Delegations(`task_id = ?`, id); err == nil {
			out = append(out, ts...)
		}
	}
	return out
}

// TurnAt is session's turn at time at, running or just over; 0 for none.
func (s *Store) TurnAt(session string, at int64) (turn int64) {
	s.db.QueryRow(`SELECT COALESCE(MAX(id), 0) FROM turns WHERE session_id = ? AND started_at <= ?`, session, at).Scan(&turn)
	return turn
}

// LastStep is the last thing session did since from that says takes, as it words it, and when; "" for nothing yet.
func (s *Store) LastStep(session string, from int64, says func(tool string) string) (text string, at int64) {
	its, err := s.queryItems(`SELECT body FROM items WHERE session_id = ? AND kind = 'tool' AND parent_tool = '' AND ts >= ? ORDER BY seq DESC LIMIT 20`, session, from)
	if err != nil {
		return "", 0
	}
	for _, it := range its {
		if it.Call == nil {
			continue
		}
		if text = says(toolText(it.Call.Name, it.Call.Detail)); text != "" {
			return text, it.Ts
		}
	}
	return "", 0
}

// Waited is how long from from to until session had a question or permission open.
func (s *Store) Waited(session string, from, until int64) (ms int64) {
	rows, err := s.db.Query(`SELECT created_at, closed_at FROM requests WHERE session_id = ? AND created_at < ? AND (closed_at > ? OR state = 'open') ORDER BY created_at`, session, until, from)
	if err != nil {
		return 0
	}
	defer rows.Close()
	for rows.Next() {
		var opened, closed int64
		if rows.Scan(&opened, &closed) != nil {
			return ms
		}
		if closed == 0 || closed > until {
			closed = until
		}
		if opened = max(opened, from); closed > opened {
			ms += closed - opened
			from = closed
		}
	}
	return ms
}

// RanAt are the commands session began at since or later that were running at some time from from to until.
func (s *Store) RanAt(session string, since, from, until int64) (commands []string) {
	rows, err := s.db.Query(`SELECT json_extract(CAST(body AS TEXT), '$.call.detail.command') FROM items WHERE session_id = ? AND kind = 'tool' AND ts BETWEEN ? AND ?
		AND json_extract(CAST(body AS TEXT), '$.call.detail.command') != ''
		AND (json_extract(CAST(body AS TEXT), '$.call.status') = 'running' OR ts + COALESCE(json_extract(CAST(body AS TEXT), '$.call.durationMs'), 0) >= ?)`, session, since, until, from)
	if err != nil {
		return nil
	}
	defer rows.Close()
	for rows.Next() {
		var c string
		if rows.Scan(&c) == nil {
			commands = append(commands, c)
		}
	}
	return commands
}

// Ran says session recorded a command.
func (s *Store) Ran(session string) (yes bool) {
	s.db.QueryRow(`SELECT EXISTS (SELECT 1 FROM items WHERE session_id = ? AND kind = 'tool' AND json_extract(CAST(body AS TEXT), '$.call.detail.command') != '')`, session).Scan(&yes)
	return yes
}

// Saw is the newest item of session that ran command, spaces at its ends aside, and ended without an error at after or
// later; "" for none.
func (s *Store) Saw(session, command string, after int64) (item string) {
	s.db.QueryRow(`SELECT item_id FROM items WHERE session_id = ? AND kind = 'tool' AND json_extract(CAST(body AS TEXT), '$.call.status') = 'ok'
		AND trim(json_extract(CAST(body AS TEXT), '$.call.detail.command'), char(32, 9, 10, 13)) = ?
		AND ts + COALESCE(json_extract(CAST(body AS TEXT), '$.call.durationMs'), 0) >= ? ORDER BY seq DESC LIMIT 1`, session, strings.TrimSpace(command), after).Scan(&item)
	return item
}
