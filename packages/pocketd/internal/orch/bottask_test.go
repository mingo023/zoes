package orch

import (
	"encoding/json"
	"slices"
	"testing"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/proto"
)

// taskEngine has a bot's Home chat "home" mid-turn, whose workers run in "child-1".
func taskEngine(t *testing.T) (*Engine, *Store, *fakeEffector, *Sink) {
	t.Helper()
	s := openTest(t)
	putSession(t, s, Session{ID: "home", Agent: "claude", Access: "auto", Status: "working", Project: "/state/bot", Cwd: "/state/bot"})
	f := &fakeEffector{result: func(e Effect) (map[string]any, error) {
		switch e.Kind {
		case EffLaunch:
			return map[string]any{"childId": "child-1"}, nil
		case EffTurnStart:
			return started()
		}
		return nil, nil
	}}
	e := NewEngine(s, f)
	e.Agent = agents
	e.Bots = func(session, _ string) Hop {
		if session != "home" {
			return Hop{}
		}
		return Hop{Caller: &botstore.Run{ID: "run", BotID: "bot", Kind: botstore.KindChat, Chain: []string{"bot"}}, Project: "/work", Root: "home", AskStart: true}
	}
	k := NewSink(s)
	k.OnTurn = e.OnTurn
	t.Cleanup(func() { k.Close(); e.Close() })
	return e, s, f, k
}

func startWorker(t *testing.T, e *Engine, s *Store) Delegation {
	t.Helper()
	if _, err := e.Dispatch(NewCommand("d1", CmdDelegate, "home", DelegatePayload{Agent: "claude", Brief: "Fix the cart", Title: "Fix cart", BotTask: "bt_1", Started: true})); err != nil {
		t.Fatal(err)
	}
	waitFor(t, func() bool {
		ts, _ := s.Delegations(`child_id = 'child-1'`)
		return len(ts) == 1 && ts[0].Status == TaskWorking
	})
	ts, _ := s.Delegations(`child_id = 'child-1'`)
	return ts[0]
}

func ranOn(f *fakeEffector, kind, lane string) int {
	n := 0
	for _, k := range f.kinds() {
		if k == kind+"@"+lane {
			n++
		}
	}
	return n
}

func TestCancellingAWorkerInterruptsItsSessionAndLeavesItOpen(t *testing.T) {
	e, s, f, k := taskEngine(t)
	w := startWorker(t, e, s)
	k.Summary(proto.AgentSummary{ID: "child-1", Provider: "claude", Status: "working"})
	k.Flush()
	if _, err := e.Dispatch(NewCommand("c1", CmdDelegateCancel, "home", TaskPayload{TaskID: w.TaskID})); err != nil {
		t.Fatal(err)
	}
	waitFor(t, func() bool { return ranOn(f, EffInterrupt, "child-1") == 1 })
	k.Summary(proto.AgentSummary{ID: "child-1", Provider: "claude", Status: "done"})
	k.Flush()
	if n := ranOn(f, EffClose, "child-1"); n != 0 {
		t.Fatalf("the cancelled worker's session was closed %d times", n)
	}
	if x, _ := s.Session("child-1"); x == nil || x.ClosedAt != 0 {
		t.Fatalf("session = %+v, want it open", x)
	}
}

func TestAPromptBackToASettledWorkerIsAFollowUpOfItsBotTaskThatWakesTheBot(t *testing.T) {
	for _, cancelled := range []bool{false, true} {
		e, s, f, k := taskEngine(t)
		w := startWorker(t, e, s)
		k.Summary(proto.AgentSummary{ID: "child-1", Provider: "claude", Status: "working"})
		k.Flush()
		if cancelled {
			if _, err := e.Dispatch(NewCommand("c1", CmdDelegateCancel, "home", TaskPayload{TaskID: w.TaskID})); err != nil {
				t.Fatal(err)
			}
		}
		k.Item("child-1", 1, proto.Item{ID: "r1", Seq: 1, Kind: "result", OK: true})
		k.Summary(proto.AgentSummary{ID: "child-1", Provider: "claude", Status: "done"})
		k.Summary(proto.AgentSummary{ID: "home", Provider: "claude", Status: "done"})
		k.Flush()
		waitFor(t, func() bool { ts, _ := s.Delegations(`task_id = ?`, w.TaskID); return ts[0].Terminal() })
		before := len(turnStarts(f, "home"))
		if !cancelled {
			waitFor(t, func() bool { before = len(turnStarts(f, "home")); return before == 1 })
		}

		if _, err := e.Dispatch(NewCommand("back", CmdMessageSend, "child-1", SendPayload{Text: "Keep the coupon", Origin: OriginContext, Refs: []string{RefFollowUp}})); err != nil {
			t.Fatal(err)
		}
		waitFor(t, func() bool { return len(turnStarts(f, "child-1")) == 1 })
		k.Summary(proto.AgentSummary{ID: "child-1", Provider: "claude", Status: "working"})
		k.Item("child-1", 1, proto.Item{ID: "a2", Seq: 2, Kind: "assistant", Text: "Coupon kept"})
		k.Item("child-1", 1, proto.Item{ID: "r2", Seq: 3, Kind: "result", OK: true})
		k.Summary(proto.AgentSummary{ID: "child-1", Provider: "claude", Status: "done"})
		k.Flush()
		var again Delegation
		waitFor(t, func() bool {
			ts, _ := s.Delegations(`child_id = 'child-1' AND task_id != ?`, w.TaskID)
			if len(ts) == 1 {
				again = ts[0]
			}
			return len(ts) == 1 && ts[0].Status == TaskCompleted
		})
		if again.BotTask != "bt_1" || again.Summary != "Coupon kept" {
			t.Fatalf("follow-up = %+v", again)
		}
		waitFor(t, func() bool { return len(turnStarts(f, "home")) == before+1 })
		if last := turnStarts(f, "home")[before]; last.Origin != OriginWake || !slices.Contains(last.Refs, again.TaskID) {
			t.Fatalf("the bot was woken with %+v", last)
		}
	}
}

func TestAClosingChatKeepsTheWorkersItIsToldToKeep(t *testing.T) {
	for _, keep := range []bool{true, false} {
		e, s, f, k := taskEngine(t)
		e.Keep = func(session string) bool { return keep && session == "child-1" }
		w := startWorker(t, e, s)
		k.Summary(proto.AgentSummary{ID: "child-1", Provider: "claude", Status: "working"})
		k.Summary(proto.AgentSummary{ID: "home", Provider: "claude", Status: "closed"})
		k.Flush()
		if keep {
			waitFor(t, func() bool { x, _ := s.Session("home"); return x.ClosedAt != 0 })
		} else {
			waitFor(t, func() bool { return ranOn(f, EffClose, "child-1") == 1 })
		}
		ts, _ := s.Delegations(`task_id = ?`, w.TaskID)
		if closed := ranOn(f, EffClose, "child-1") == 1; closed == keep || ts[0].Terminal() == keep {
			t.Fatalf("keep %v: closed %v, worker %s", keep, closed, ts[0].Status)
		}
	}
}

func TestAWorkerThatGoesOnWithABranchStartsAtOnceWhereItWas(t *testing.T) {
	for _, c := range []struct {
		p        DelegatePayload
		checkout string
	}{{DelegatePayload{Worktree: "/w/fix-cart"}, "existing_worktree"}, {DelegatePayload{Branch: "fix/cart"}, "worktree"}} {
		st := botState(0, "bot_pm")
		st.Session.Status, st.Running, st.Hop.AskStart = "done", 99, true
		c.p.Agent, c.p.Brief, c.p.BotTask, c.p.Started, c.p.OwnerThread = "claude", "Go on", "bt_1", true, true
		d, err := decide(st, NewCommand("c", CmdDelegate, "p", c.p))
		if err != nil || len(d.Effects) != 1 {
			t.Fatalf("%+v, %v", d, err)
		}
		var l LaunchPayload
		json.Unmarshal(d.Effects[0].Payload, &l)
		if l.Checkout != c.checkout || l.Worktree != c.p.Worktree || l.Branch != c.p.Branch || d.Delegations[0].BotTask != "bt_1" {
			t.Fatalf("launch = %+v", l)
		}
	}
}

func TestABotsWorkerNeverRunsOnAnotherMachineSoItLeavesNoResultBranch(t *testing.T) {
	st := botState(0, "bot_pm")
	d, err := decide(st, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "x", Environment: "studio", HostProject: "/there"}))
	if err != nil || d.Delegations[0].Environment != "" || launchPayload(t, d.Effects[0]).Env != "" {
		t.Fatalf("%+v, %v", d.Delegations, err)
	}
}

func TestAWorkersCancelSaysWhetherAnybodyAskedForIt(t *testing.T) {
	for _, c := range []struct {
		name string
		end  func(e *Engine, w Delegation) error
		lost bool
	}{
		{"its agent died", func(*Engine, Delegation) error { return nil }, true},
		{"its chat was closed", func(e *Engine, _ Delegation) error {
			_, err := e.DispatchWait(Command{Kind: CmdSessionClose, Session: "child-1"}, time.Second)
			return err
		}, false},
		{"it was cancelled", func(e *Engine, w Delegation) error {
			_, err := e.Dispatch(NewCommand("c1", CmdDelegateCancel, "home", TaskPayload{TaskID: w.TaskID}))
			return err
		}, false},
	} {
		e, s, _, k := taskEngine(t)
		w := startWorker(t, e, s)
		k.Summary(proto.AgentSummary{ID: "child-1", Provider: "claude", Status: "working"})
		k.Flush()
		if err := c.end(e, w); err != nil {
			t.Fatal(err)
		}
		k.Summary(proto.AgentSummary{ID: "child-1", Provider: "claude", Status: "closed"})
		k.Flush()
		var got Delegation
		waitFor(t, func() bool {
			ts, _ := s.Delegations(`task_id = ?`, w.TaskID)
			got = ts[0]
			return got.Terminal()
		})
		if got.Status != TaskCancelled || got.Lost != c.lost {
			t.Errorf("%s: %s, lost %v", c.name, got.Status, got.Lost)
		}
	}
}

func TestATurnItsSessionNeverCameBackFromEndedAsTheSessionDid(t *testing.T) {
	_, s, _, k := taskEngine(t)
	k.Summary(proto.AgentSummary{ID: "home", Provider: "claude", Status: "done"})
	k.Summary(proto.AgentSummary{ID: "home", Provider: "claude", Status: "working"})
	k.Flush()
	if open := s.LastTurn("home"); open.ID == 0 || open.EndedAt != 0 {
		t.Fatalf("the turn at work is %+v", open)
	}
	if _, err := s.CloseAbsent(func(string) bool { return false }); err != nil {
		t.Fatal(err)
	}
	last := s.LastTurn("home")
	after, err := s.TurnsAfter("home", last.ID-1)
	if err != nil || last.EndedAt == 0 || last.State != "cancelled" || len(after) != 1 || after[0] != last {
		t.Fatalf("last %+v, after %+v, %v", last, after, err)
	}
}

func TestTimeWithARequestOpenIsWaited(t *testing.T) {
	s := openTest(t)
	putSession(t, s, Session{ID: "a", Agent: "claude"})
	for i, r := range [][2]int64{{50, 150}, {200, 300}, {250, 400}, {260, 280}, {450, 0}, {900, 950}} {
		state := "closed"
		if r[1] == 0 {
			state = "open"
		}
		if _, err := s.db.Exec(`INSERT INTO requests (id, session_id, kind, payload, state, created_at, closed_at) VALUES (?, 'a', 'question', '{}', ?, ?, ?)`, i, state, r[0], r[1]); err != nil {
			t.Fatal(err)
		}
	}
	if ms := s.Waited("a", 100, 500); ms != 50+200+50 {
		t.Fatalf("waited %d", ms)
	}
}
