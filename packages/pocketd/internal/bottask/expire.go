package bottask

import (
	"log"
	"slices"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

const unanswered = "Nobody answered its request within 24 hours"

// Asks says session waits on its owner for a task, which they may look at hours later.
func (s *Tasks) Asks(session string) bool { return len(s.asking(session)) > 0 }

func (s *Tasks) asking(session string) []string {
	ids, err := all(s.store.DB(), func(row scanner) (id string, err error) { return id, row.Scan(&id) },
		`SELECT DISTINCT task_id FROM bot_task_runs WHERE session_id = ? AND state = ?`, session, proto.WorkRunAsking)
	if err != nil {
		log.Printf("bottask: who asks in %s: %v", session, err)
	}
	return ids
}

// AskExpired is told before the request closes, while its task still lists it.
func (s *Tasks) AskExpired(session, request string) {
	for _, id := range s.asking(session) {
		v, err := s.read(id)
		if err != nil {
			continue
		}
		i := slices.IndexFunc(v.asks, func(a ask) bool { return a.ID == request })
		if i < 0 {
			continue
		}
		a := v.asks[i]
		if err := s.store.Tx(func(tx *orch.Tx) error {
			return logEvent(tx, v.Task, proto.WorkEvent{Kind: proto.WorkEventExpired, Actor: byZoes, At: v.now, RunID: a.run.ID, Text: orch.AskTitle(a.Request), Result: askKind(a.Request), RequestID: a.ID})
		}); err != nil {
			log.Printf("bottask: %s: %v", id, err)
			continue
		}
		s.notify(v.BotID, v.ID, proto.WorkSectionActivity)
	}
}

func askKind(r orch.Request) string {
	if r.Kind == "question" {
		return proto.WorkEventQuestion
	}
	return proto.WorkEventPermission
}

// expired are the requests of this round nobody answered in time, newest first.
func (s *Tasks) expired(v *view) []proto.WorkEvent {
	es, err := all(s.store.DB(), func(row scanner) (e proto.WorkEvent, err error) {
		var body string
		if err := row.Scan(&body); err != nil {
			return e, err
		}
		return e, fromJSON(body, &e)
	}, `SELECT body FROM bot_task_events WHERE task_id = ? AND json_extract(body, '$.kind') = ? AND json_extract(body, '$.round') = ? ORDER BY at DESC`, v.ID, proto.WorkEventExpired, v.Round)
	if err != nil {
		log.Printf("bottask: %s: %v", v.ID, err)
	}
	return es
}

// A harness may end the turn its request expired in, which reads as stopped, though nobody stopped it.
func (s *Tasks) failExpired(v *view) {
	for _, r := range v.runs {
		if r.State != proto.WorkRunStopped || r.DelegationID != "" || !s.ended(v, r) {
			continue
		}
		t := s.store.LastTurn(r.Session)
		if slices.ContainsFunc(s.expired(v), func(e proto.WorkEvent) bool { return e.RunID == r.ID && e.At >= t.StartedAt }) {
			r.State, r.Error = proto.WorkRunFailed, unanswered
		}
	}
}

// lastExpired stays on the task until something of the round is handed in or closed.
func (s *Tasks) lastExpired(v *view) []proto.WorkOpenAsk {
	if v.State != proto.WorkStateWorking && v.State != proto.WorkStateNeeds {
		return nil
	}
	es := s.expired(v)
	if len(es) == 0 {
		return nil
	}
	e := es[0]
	if h := v.lastHandin(); h != nil && h.CreatedAt >= e.At {
		return nil
	}
	x := proto.WorkOpenAsk{RequestID: e.RequestID, Kind: e.Result, At: e.At, Expired: true, Text: e.Text}
	if r := v.run(e.RunID); r != nil {
		x.AgentID, x.Actor = r.Session, r.ActorName
	}
	return []proto.WorkOpenAsk{x}
}
