package orch

import (
	"fmt"
	"testing"
)

func TestATurnIsAboutATicketWhenAllItContinuesBeganInTicketWakes(t *testing.T) {
	s, err := Open(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { s.Close() })
	prompt := func(session, origin, refs, result string, at int) {
		execAll(t, s, fmt.Sprintf(`INSERT INTO outbox (session_id, kind, payload, state, result, created_at) VALUES ('%s', 'turn.start', '{"origin":"%s","refs":%s}', 'done', '%s', %d)`, session, origin, refs, result, at))
	}
	turn := func(session string, started int) {
		execAll(t, s, fmt.Sprintf(`INSERT INTO turns (session_id, state, started_at) VALUES ('%s', 'working', %d)`, session, started))
	}
	end := func(session string, at int) {
		execAll(t, s, fmt.Sprintf(`UPDATE turns SET state = 'completed', ended_at = %d WHERE session_id = '%s' AND ended_at = 0`, at, session))
	}
	delegate := func(id, parent, child, isolation string, at int) {
		execAll(t, s, fmt.Sprintf(`INSERT INTO delegations (task_id, parent_id, child_id, isolation, created_at) VALUES ('%s', '%s', '%s', '%s', %d)`, id, parent, child, isolation, at))
	}
	const took = `{"started":true}`
	is := func(what, session string, want bool) {
		t.Helper()
		if got := s.ForTicket(session); got != want {
			t.Errorf("%s: %v, want %v", what, got, want)
		}
	}

	is("no prompt", "home", false)
	prompt("home", OriginUser, `[]`, took, 10)
	turn("home", 11)
	delegate("mine", "home", "w0", "worktree", 12)
	is("the owner's turn", "home", false)
	end("home", 19)
	prompt("home", OriginTicket, `[]`, took, 20)
	is("a ticket wake whose turn isn't written yet", "home", true)
	turn("home", 21)
	prompt("home", OriginUser, `["steer"]`, `{}`, 23)
	delegate("tickets", "home", "w1", "worktree", 25)
	is("a ticket turn the owner wrote into", "home", true)
	end("home", 29)
	is("a ticket turn that has ended", "home", false)
	prompt("home", OriginUser, `[]`, took, 30)
	turn("home", 31)
	is("the owner's turn after it", "home", false)
	end("home", 39)
	prompt("home", OriginWake, `["tickets"]`, took, 40)
	turn("home", 41)
	is("the wake of its worker", "home", true)
	delegate("onward", "home", "other", IsolationHome, 42)
	is("its worker's turn", "w1", true)
	prompt("other", OriginHandoff, `["onward"]`, took, 43)
	is("what was handed on from it", "other", true)
	execAll(t, s, `INSERT INTO requests (id, session_id, kind, payload, created_at) VALUES ('ask', 'w1', 'question', '{}', 1)`)
	prompt("home", OriginQuestion, `["ask"]`, took, 50)
	is("its worker's question", "home", true)
	end("home", 59)
	prompt("home", OriginWake, `["tickets","mine"]`, took, 60)
	is("a wake that also brings the owner's work", "home", false)
	// As a client's bot.task.create does on an idle chat.
	if !s.DelegatedForTicket(Delegation{ParentID: "home", CreatedAt: 25}) || s.DelegatedForTicket(Delegation{ParentID: "home", CreatedAt: 12}) || s.DelegatedForTicket(Delegation{ParentID: "home", CreatedAt: 30}) {
		t.Error("a delegation goes by what its parent did when it was made")
	}
}

func TestAPromptSentToALinkedComputerIsAboutATicketByWhatItContinues(t *testing.T) {
	s, err := Open(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { s.Close() })
	execAll(t, s,
		`INSERT INTO outbox (session_id, kind, payload, state, result, created_at) VALUES ('home', 'turn.start', '{"origin":"ticket"}', 'done', '{"started":true}', 10)`,
		`INSERT INTO delegations (task_id, parent_id, child_id, created_at) VALUES ('tickets', 'home', 'there', 15)`,
		`INSERT INTO delegations (task_id, parent_id, child_id, created_at) VALUES ('mine', 'idle', 'there', 5)`)
	for _, c := range []struct {
		origin string
		refs   []string
		want   bool
	}{
		{OriginTicket, nil, true},
		{OriginHandoff, []string{"tickets"}, true},
		{OriginHandoff, []string{"mine"}, false},
		{OriginWake, []string{"tickets", "mine"}, false},
		{OriginWake, nil, false},
		{OriginUser, nil, false},
		{OriginTask, []string{"tickets"}, false},
	} {
		if got := s.PromptForTicket(c.origin, c.refs); got != c.want {
			t.Errorf("%s %v: %v, want %v", c.origin, c.refs, got, c.want)
		}
	}
}
