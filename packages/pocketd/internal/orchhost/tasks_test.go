package orchhost

import (
	"context"
	"errors"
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
	"pocketd/internal/sysstat"
	"pocketd/internal/timeline"
)

type queuedTaskRuntime struct {
	TaskRuntime
	tasks *sharework.Service
	id    string
}

func (r queuedTaskRuntime) Source(context.Context, string) (sessionmove.Source, error) {
	return sessionmove.Source{}, nil
}

func (r queuedTaskRuntime) Reading(context.Context, string, string) (sysstat.Stats, bool, error) {
	if r.tasks.Waiting(r.id) {
		return sysstat.Stats{}, false, errors.New("stats unavailable")
	}
	return sysstat.Stats{}, true, nil
}

func TestARelayedTaskThatErrorsAfterQueueingReleasesTheNextTask(t *testing.T) {
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	tasks := sharework.New(db)
	agents := agent.NewRegistry(hub.New())
	agents.Add("busy", "/repo", "claude", nil).Working()
	h := &Host{Registry: agents, Tasks: tasks, Policy: machinepolicy.New(db, nil), TaskRuntime: queuedTaskRuntime{tasks: tasks, id: "through-host-request"}}
	var result proto.TaskResult
	h.runHostTask(t.Context(), orch.LaunchPayload{TaskID: "through-host-request"}, &result)
	if result.Error != "stats unavailable" || t.Context().Err() != nil {
		t.Fatalf("result: %+v, context: %v", result, t.Context().Err())
	}
	machine := sharework.Machine{Online: true, Allowed: true, SignedIn: true, Project: true, Limit: 1}
	if _, ok, err := tasks.Reserve("next", "", "", []sharework.Machine{machine}); err != nil || !ok {
		t.Fatalf("next task remains blocked after acquisition failed: placed=%v, err=%v", ok, err)
	}
}

func TestARelayedTaskReportsTheDestinationTurnsFailure(t *testing.T) {
	for _, message := range []string{"API unavailable", ""} {
		t.Run(message, func(t *testing.T) {
			db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
			tasks := sharework.New(db)
			if _, ok, err := tasks.Reserve("task", "", "", []sharework.Machine{{Online: true, Allowed: true, SignedIn: true, Project: true, Limit: 1}}); err != nil || !ok {
				t.Fatal(ok, err)
			}
			if err := tasks.Save("task", taskTransfer{}); err != nil {
				t.Fatal(err)
			}
			agents := agent.NewRegistry(hub.New())
			a := agents.Add("child", "/repo", "claude", nil)
			a.Working()
			a.Record(timeline.Event{Kind: "result", Error: message})
			a.TurnEnded(true)
			h := &Host{Registry: agents, Tasks: tasks}
			var result proto.TaskResult
			h.waitHostTask(t.Context(), "task", "child", &result)
			if result.Error == "" || message != "" && result.Error != message {
				t.Fatalf("failed destination reported as success: %+v", result)
			}
		})
	}
}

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
