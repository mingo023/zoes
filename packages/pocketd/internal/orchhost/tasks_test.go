package orchhost

import (
	"path/filepath"
	"testing"

	"pocketd/internal/agent"
	"pocketd/internal/hub"
	"pocketd/internal/machinepolicy"
	sessionmove "pocketd/internal/move"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/sharework"
	"pocketd/internal/statedb/dbtest"
)

func TestAHostCannotClaimALocalOrAnotherHostsProjectGrant(t *testing.T) {
	source := sessionmove.Source{Summary: proto.AgentSummary{ProjectID: "p1"}}
	local := taskProjectGrant(source)
	source.Machine = "vps"
	vps := taskProjectGrant(source)
	source.Machine = "build-box"
	other := taskProjectGrant(source)
	if local == vps || vps == other {
		t.Fatal(local, vps, other)
	}
	source.Summary.ProjectID = ""
	if taskProjectGrant(source) != "" {
		t.Fatal("created a grant for an unknown project")
	}
}

func TestAnAgentCanCancelAnAutoTaskBeforeItHasAMachine(t *testing.T) {
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	store, err := orch.Open(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	defer store.Close()
	agents := agent.NewRegistry(hub.New())
	agents.Add("parent", "/repo", "claude", nil)
	h := &Host{Registry: agents, Tasks: sharework.New(db), Policy: machinepolicy.New(db, nil)}
	e := orch.NewEngine(store, nil)
	defer e.Close()
	h.SetEngine(e)
	if _, err := store.DB().Exec(`INSERT INTO delegations(task_id,parent_id,status,environment_id,created_at) VALUES('queued','parent','starting','auto',1)`); err != nil {
		t.Fatal(err)
	}
	cmd := orch.NewCommand("", orch.CmdDelegateCancel, "parent", orch.TaskPayload{TaskID: "queued"})
	if _, err := h.AuthorizeAgent(orch.AgentContext(t.Context()), "parent", cmd); err != nil {
		t.Fatalf("cancel queued auto task: %v", err)
	}
	if _, err := e.Dispatch(cmd); err != nil {
		t.Fatal(err)
	}
	tasks, err := store.TaskTree("queued")
	if err != nil || len(tasks) != 1 || tasks[0].Status != orch.TaskCancelled {
		t.Fatal(tasks, err)
	}
}
