package orch

import "testing"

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
