package orch

import (
	"encoding/json"
	"math"
)

// takenBy is the newest prompt, sent by ?2, that started a turn of session ?1 or is about to, unless that turn had
// ended by then. It goes by when things happened, as a turn may call a tool before it is written to turns.
const takenBy = `SELECT COALESCE(json_extract(payload, '$.origin'), ''), COALESCE(json_extract(payload, '$.refs'), '[]') FROM outbox o
	WHERE session_id = ?1 AND kind = '` + EffTurnStart + `' AND created_at <= ?2 AND CASE
		WHEN state = 'running' THEN 1
		WHEN state != 'done' THEN 0
		WHEN json_extract(result, '$.started') THEN 1
		ELSE COALESCE(json_extract(result, '$.turnless'), 0) = 0 AND NOT EXISTS (SELECT 1 FROM turns t
			WHERE t.session_id = ?1 AND t.started_at <= o.created_at AND (t.ended_at = 0 OR t.ended_at > o.created_at))
	END
	AND NOT EXISTS (SELECT 1 FROM turns t WHERE t.session_id = ?1 AND t.started_at >= o.created_at AND t.ended_at > 0 AND t.ended_at <= ?2)
	ORDER BY id DESC LIMIT 1`

// ForTicket says what session does now is about tickets its bot filed: a ticket wake prompted it, or all it continues
// began in such turns. A turn continues the work it was woken or handed for, and a worker's turns that of its delegator.
func (s *Store) ForTicket(session string) bool { return s.forTicket(session, math.MaxInt64) }

// DelegatedForTicket says d was delegated while its parent was about tickets.
func (s *Store) DelegatedForTicket(d Delegation) bool { return s.forTicket(d.ParentID, d.CreatedAt) }

// PromptForTicket says a prompt of origin naming refs is about tickets, for one sent to a session on a linked computer,
// which keeps no record of what it continues.
func (s *Store) PromptForTicket(origin string, refs []string) bool {
	back, ticket, ok := s.continued(origin, refs)
	return ok && (ticket || s.allForTicket(back))
}

type moment struct {
	session string
	at      int64
}

func (s *Store) forTicket(session string, at int64) bool {
	return s.allForTicket([]moment{{session, at}})
}

func (s *Store) allForTicket(todo []moment) bool {
	seen := map[moment]bool{}
	for len(todo) > 0 {
		m := todo[0]
		todo = todo[1:]
		if seen[m] {
			continue
		}
		seen[m] = true
		back, ok := s.delegated(`child_id = ? AND isolation != '`+IsolationHome+`'`, m.session)
		if !ok {
			var origin, raw string
			var refs []string
			if s.db.QueryRow(takenBy, m.session, m.at).Scan(&origin, &raw) != nil || json.Unmarshal([]byte(raw), &refs) != nil {
				return false
			}
			var ticket bool
			if back, ticket, ok = s.continued(origin, refs); !ok {
				return false
			} else if ticket {
				continue
			}
		}
		todo = append(todo, back...)
	}
	return true
}

// continued is what a prompt goes back to; ticket says it is a ticket wake itself, and ok is false for one that
// continues nothing or something that can't be found.
func (s *Store) continued(origin string, refs []string) (back []moment, ticket, ok bool) {
	var where string
	switch origin {
	case OriginTicket:
		return nil, true, true
	case OriginWake, OriginHandoff:
		where = `task_id = ?`
	case OriginQuestion:
		where = `child_id = (SELECT session_id FROM requests WHERE id = ?)`
	default:
		return nil, false, false
	}
	for _, ref := range refs {
		m, ok := s.delegated(where, ref)
		if !ok {
			return nil, false, false
		}
		back = append(back, m...)
	}
	return back, false, len(refs) > 0
}

// delegated is when the newest delegation under where was made, by its parent.
func (s *Store) delegated(where, arg string) ([]moment, bool) {
	ds, err := s.Delegations(where+` ORDER BY created_at DESC, rowid DESC LIMIT 1`, arg)
	if err != nil || len(ds) == 0 {
		return nil, false
	}
	return []moment{{ds[0].ParentID, ds[0].CreatedAt}}, true
}
