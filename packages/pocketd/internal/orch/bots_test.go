package orch

import (
	"strings"
	"testing"

	"pocketd/internal/botstore"
)

// A task's bot id survives closing and reopening orchestrator.db, beside the role an older task kept.
func TestADelegationKeepsTheBotItRunsAsAcrossAReopen(t *testing.T) {
	dir := t.TempDir()
	s, err := Open(dir)
	if err != nil {
		t.Fatal(err)
	}
	want := Delegation{TaskID: "task-1", ParentID: "p", Title: "Test the login form", Agent: "claude", Brief: "Test it", Isolation: "worktree", Mode: "async",
		Status: TaskQueued, Access: "auto", CompletionWake: "settled_only", Delivery: DeliverNone, Bot: "QA", BotID: "bot_qa", CreatedAt: 1}
	if err := s.Tx(func(tx *Tx) error { return putDelegation(tx, want) }); err != nil {
		t.Fatal(err)
	}
	s.Close()
	s, err = Open(dir)
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	ts, err := s.Delegations(`task_id = ?`, "task-1")
	if err != nil || len(ts) != 1 || ts[0].BotID != "bot_qa" || ts[0].Bot != "QA" {
		t.Fatalf("stored %+v, %v", ts, err)
	}
}

// A task written with no bot id, as every task before 009 was, reads as no bot's.
func TestATaskThatIsNoBotsReadsAnEmptyBotID(t *testing.T) {
	s := openTest(t)
	d := Delegation{TaskID: "task-2", ParentID: "p", Title: "t", Agent: "codex", Brief: "b", Isolation: "shared", Mode: "async",
		Status: TaskQueued, Access: "auto", CompletionWake: "settled_only", Delivery: DeliverNone, CreatedAt: 1}
	if err := s.Tx(func(tx *Tx) error { return putDelegation(tx, d) }); err != nil {
		t.Fatal(err)
	}
	var raw string
	if err := s.Tx(func(tx *Tx) error {
		return tx.QueryRow(`SELECT bot_id FROM delegations WHERE task_id = 'task-2'`).Scan(&raw)
	}); err != nil || raw != "" {
		t.Fatalf("bot_id = %q, %v", raw, err)
	}
}

// botState is a PM bot's session mid-turn whose run sits depth hops below its chain's root.
func botState(depth int, chain ...string) State {
	st := parentState("working", 0)
	st.Session.Bot = "pm"
	st.Target = agents("claude")
	st.Hop = Hop{Caller: &botstore.Run{ID: "run_pm", BotID: chain[len(chain)-1], Kind: botstore.KindChat, Chain: chain, Depth: depth}, Root: "root-agent"}
	return st
}

// A hand-off to a member starts a child that runs as that member's bot id, under the caller.
func TestABotHandsWorkToAMemberAsThatBot(t *testing.T) {
	st := botState(0, "bot_pm")
	st.Hop.Target, st.Hop.Group = "bot_qa", "grp_1"
	d, err := decide(st, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "Test the login form", Bot: "QA"}))
	if err != nil {
		t.Fatal(err)
	}
	if got := d.Delegations[0]; got.BotID != "bot_qa" || got.Bot != "QA" {
		t.Errorf("task = %+v, want it run as bot_qa", got)
	}
	if p := launchPayload(t, d.Effects[0]); p.BotID != "bot_qa" || p.Agent != "claude" || p.Parent != "p" || p.Project != "proj" || p.Cwd != "/r" {
		t.Errorf("launch = %+v", p)
	}
}

// With no member named (or the old "dev" role), a bot starts a worker: a child with no bot id of its own.
func TestABotThatNamesNoMemberStartsAWorker(t *testing.T) {
	for _, name := range []string{"", "dev"} {
		d, err := decide(botState(0, "bot_pm"), NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "Build task 1", Bot: name}))
		if err != nil {
			t.Fatalf("bot %q: %v", name, err)
		}
		if p := launchPayload(t, d.Effects[0]); p.BotID != "" || d.Delegations[0].BotID != "" || p.Agent != "claude" {
			t.Errorf("bot %q: launch %+v", name, p)
		}
	}
}

// Every refusal of the chain check fails the call with its own code, names the target, and launches nothing.
func TestAHopTheChainCheckRefusesFailsWithItsCode(t *testing.T) {
	for _, code := range []string{botstore.CodeNotAMember, botstore.CodeChainLoop, botstore.CodeChainTooDeep} {
		st := botState(1, "bot_pm", "bot_tl")
		st.Hop.Err = &botstore.HopError{Code: code, From: "Tech lead", To: "PM"}
		d, err := decide(st, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "x", Bot: "PM"}))
		if f := AsFailure(err); err == nil || f.Code != code || !strings.Contains(f.Message, "PM") || len(d.Effects) != 0 {
			t.Errorf("%s: %v, effects %d", code, err, len(d.Effects))
		}
	}
}

// A session that is a bot but has no run record hands nothing on: no worker, no member (fail closed).
func TestABotSessionWithNoRunRecordHandsNothingOn(t *testing.T) {
	st := parentState("working", 0)
	st.Session.Bot = "pm"
	st.Target = agents("claude")
	for _, name := range []string{"", "dev", "QA"} {
		if _, err := decide(st, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "x", Bot: name})); AsFailure(err) == nil || AsFailure(err).Code != CodeForbidden {
			t.Errorf("bot %q: %v, want forbidden", name, err)
		}
	}
}

// A session that is no bot names no bot; "dev" still starts a plain child for one release.
func TestASessionThatIsNoBotNamesNoBot(t *testing.T) {
	st := parentState("working", 0)
	st.Target = agents("claude")
	if _, err := decide(st, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "x", Bot: "QA"})); AsFailure(err) == nil || AsFailure(err).Code != botstore.CodeNotAMember {
		t.Fatalf("a plain session naming QA: %v", err)
	}
	d, err := decide(st, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "x", Bot: "dev"}))
	if err != nil || launchPayload(t, d.Effects[0]).BotID != "" {
		t.Fatalf("a plain session's dev: %v", err)
	}
}

// A bot's members and workers run on claude, on this Mac.
func TestABotAndItsWorkersRunOnClaudeHereOnly(t *testing.T) {
	st := botState(0, "bot_pm")
	st.Target = agents("codex")
	if _, err := decide(st, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "codex", Brief: "x"})); AsFailure(err) == nil || AsFailure(err).Code != CodeInvalid {
		t.Errorf("a bot's worker on codex: %v", err)
	}
	st = botState(0, "bot_pm")
	if _, err := decide(st, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "x", Environment: "devbox"})); AsFailure(err) == nil || AsFailure(err).Code != CodeUnsupported {
		t.Errorf("a bot's worker on a host: %v", err)
	}
}

// A bot chain is capped by the chain check, not by the three session levels plain sessions keep.
func TestABotChainIsNotCappedBySessionDepth(t *testing.T) {
	st := botState(3, "bot_a", "bot_b", "bot_c", "bot_pm")
	st.Session.Depth = 3
	st.Hop.Target = "bot_qa"
	if _, err := decide(st, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "x", Bot: "QA"})); err != nil {
		t.Fatalf("a bot three sessions deep: %v", err)
	}
	plain := parentState("working", 3)
	plain.Target = agents("claude")
	if _, err := decide(plain, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "x"})); AsFailure(err) == nil || AsFailure(err).Code != CodeDepthExceeded {
		t.Fatalf("a plain session three deep: %v", err)
	}
}

// A bot in no project must name the repo, and the task then runs there, also when it is launched later.
func TestABotInNoProjectNamesTheRepo(t *testing.T) {
	st := botState(0, "bot_pm")
	st.Session.Project, st.Session.Cwd = "", ""
	if _, err := decide(st, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "x"})); AsFailure(err) == nil || AsFailure(err).Code != CodeInvalid || !strings.Contains(AsFailure(err).Message, "project") {
		t.Fatalf("a bot in no project naming none: %v", err)
	}
	d, err := decide(st, NewCommand("c", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "x", Project: "/work/site"}))
	if err != nil {
		t.Fatal(err)
	}
	if got := d.Delegations[0]; got.HostProject != "/work/site" || got.Isolation != "worktree" {
		t.Errorf("task = %+v", got)
	}
	if p := launchPayload(t, launchEffect(d.Delegations[0], *st.Session)); p.Project != "/work/site" || p.Cwd != "" || p.Checkout != "worktree" {
		t.Errorf("launch = %+v", p)
	}
}

func botEngine(t *testing.T) (*Engine, *Store) {
	t.Helper()
	s := openTest(t)
	putSession(t, s, Session{ID: "p", Agent: "claude", Access: "auto", Status: "working", Project: "/r", Cwd: "/r"})
	e := NewEngine(s, &fakeEffector{})
	e.Agent = agents
	t.Cleanup(e.Close)
	return e, s
}

// The engine asks the bot store about a delegate command only, with the session and the name the call gave, and
// stores the bot id the name resolved to.
func TestTheEngineLoadsTheHopForADelegateCommand(t *testing.T) {
	e, s := botEngine(t)
	var asked []string
	e.Bots = func(session, name string) Hop {
		asked = append(asked, session+"/"+name)
		return Hop{Caller: &botstore.Run{ID: "run_pm", BotID: "bot_pm", Kind: botstore.KindChat, Chain: []string{"bot_pm"}}, Target: "bot_qa", Group: "grp_1", Root: "p"}
	}
	if _, err := e.Dispatch(NewCommand("d1", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "Test the login form", Bot: "QA"})); err != nil {
		t.Fatal(err)
	}
	if ts, err := s.Delegations(`parent_id = ?`, "p"); err != nil || len(ts) != 1 || ts[0].BotID != "bot_qa" {
		t.Fatalf("stored %+v, %v", ts, err)
	}
	if _, err := e.Dispatch(NewCommand("m1", CmdMessageSend, "p", SendPayload{Text: "hello", Mode: "queue"})); err != nil {
		t.Fatal(err)
	}
	if len(asked) != 1 || asked[0] != "p/QA" {
		t.Fatalf("asked %v, want only p/QA", asked)
	}
}

// A hop the chain check refuses fails the command with its code and writes nothing; Refused hears the hop once,
// and does not hear a delegate command refused for another reason.
func TestARefusedHopIsHeardOnceAfterTheCommandFails(t *testing.T) {
	e, s := botEngine(t)
	refusal := &botstore.HopError{Code: botstore.CodeChainLoop, From: "QA", To: "PM"}
	e.Bots = func(string, string) Hop {
		return Hop{Caller: &botstore.Run{ID: "run_qa", BotID: "bot_qa", Kind: botstore.KindDelegated, Chain: []string{"bot_pm", "bot_qa"}, Depth: 1}, Err: refusal, Root: "root-agent"}
	}
	var heard []Hop
	e.Refused = func(h Hop) { heard = append(heard, h) }
	_, err := e.Dispatch(NewCommand("d1", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: "Fix it", Bot: "PM"}))
	if f := AsFailure(err); err == nil || f.Code != botstore.CodeChainLoop {
		t.Fatalf("dispatch: %v, want chain_loop", err)
	}
	if len(heard) != 1 || heard[0].Root != "root-agent" || heard[0].Err != refusal {
		t.Fatalf("heard %+v", heard)
	}
	if ts, _ := s.Delegations(`parent_id = ?`, "p"); len(ts) != 0 {
		t.Fatalf("a refused hop stored %+v", ts)
	}
	_, err = e.Dispatch(NewCommand("d2", CmdDelegate, "p", DelegatePayload{Agent: "claude", Brief: " ", Bot: "PM"}))
	if f := AsFailure(err); err == nil || f.Code != CodeInvalid || len(heard) != 1 {
		t.Fatalf("no brief: %v, heard %d", err, len(heard))
	}
}
