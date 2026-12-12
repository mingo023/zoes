package move

import (
	"path/filepath"
	"testing"

	"pocketd/internal/proto"
	"pocketd/internal/statedb/dbtest"
)

func savedManager(t *testing.T) (*Manager, *job) {
	t.Helper()
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	m, err := Open(db, nil)
	if err != nil {
		t.Fatal(err)
	}
	j := &job{View: proto.SessionMove{RequestID: "m1", AgentID: "a1", State: "waiting", Step: "packing"}, Checkpoint: "packing"}
	m.jobs["m1"] = j
	if err = m.saveLocked(j); err != nil {
		t.Fatal(err)
	}
	return m, j
}
func TestHeldMessagesSurviveAReopenAndTheirIDsDoNotDuplicate(t *testing.T) {
	m, _ := savedManager(t)
	for range 2 {
		held, err := m.Hold("a1", "p1", "go")
		if err != nil || !held {
			t.Fatal(held, err)
		}
	}
	restored, err := Open(m.db, nil)
	if err != nil {
		t.Fatal(err)
	}
	list := restored.List()
	if len(list.Moves) != 1 || len(list.Moves[0].Held) != 1 || list.Moves[0].Held[0].Text != "go" {
		t.Fatal(list)
	}
	if _, err = m.Hold("a1", "p1", "changed"); err == nil {
		t.Fatal("changed duplicate accepted")
	}
}
func TestCancellationUnlocksTheSourceAndKeepsHeldMessagesForDelivery(t *testing.T) {
	m, _ := savedManager(t)
	if _, err := m.Hold("a1", "p1", "go"); err != nil {
		t.Fatal(err)
	}
	if err := m.Change("m1", "cancel"); err != nil {
		t.Fatal(err)
	}
	if held, err := m.Hold("a1", "p2", "still here"); held || err != nil {
		t.Fatal(held, err)
	}
	if len(m.List().Moves) != 0 || !hasUndelivered(m.snapshot("m1")) {
		t.Fatal("cancelled message lost")
	}
}
func TestAMovingComposerIsLockedAndAFailureUnlocksIt(t *testing.T) {
	m, j := savedManager(t)
	j.View.State = "packing"
	if held, err := m.Hold("a1", "p1", "go"); !held || err == nil {
		t.Fatal(held, err)
	}
	j.View.State = "failed"
	j.Checkpoint = "sending"
	if held, err := m.Hold("a1", "p1", "go"); held || err != nil {
		t.Fatal(held, err)
	}
	if err := m.Change("m1", "retry"); err != nil {
		t.Fatal(err)
	}
	if m.snapshot("m1").View.State != "waiting" {
		t.Fatal("retry did not wait for the source")
	}
}

func TestARemoteSourceGuardSurvivesRestartAndFreezesNewTurns(t *testing.T) {
	m, _ := savedManager(t)
	if _, err := m.Guard(t.Context(), "remote-agent", "remote-move", "wait"); err != nil {
		t.Fatal(err)
	}
	if held, err := m.Hold("remote-agent", "p1", "new machine"); !held || err != nil {
		t.Fatal(held, err)
	}
	resumed, err := Open(m.db, nil)
	if err != nil {
		t.Fatal(err)
	}
	messages, err := resumed.Guard(t.Context(), "remote-agent", "remote-move", "freeze")
	if err != nil || len(messages) != 1 || messages[0].Text != "new machine" {
		t.Fatal(messages, err)
	}
	if held, err := resumed.Hold("remote-agent", "p2", "late"); !held || err == nil {
		t.Fatal(held, err)
	}
}
