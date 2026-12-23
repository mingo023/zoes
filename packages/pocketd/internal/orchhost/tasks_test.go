package orchhost

import (
	"context"
	"encoding/json"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"sync"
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

type namedTaskRuntime struct{ TaskRuntime }

func (namedTaskRuntime) Name(string) (string, bool) { return "Build box", true }

func TestAFollowUpCannotRunAfterItsTransferredWorktreeWasRemoved(t *testing.T) {
	for _, child := range []string{"devbox/child", "auto-child", "relay-child"} {
		t.Run(child, func(t *testing.T) {
			db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
			tasks := sharework.New(db)
			saved := taskTransfer{SourceProject: "/repo", Machine: "devbox", ChildID: child}
			if child == "devbox/child" {
				saved.ChildID = ""
			}
			transfer, _ := json.Marshal(saved)
			if _, err := db.Exec(`INSERT INTO task_placements(id,requested,caller,ord,state,transfer) VALUES('task','auto','parent',1,'done',?)`, string(transfer)); err != nil {
				t.Fatal(err)
			}
			store, err := orch.Open(t.TempDir())
			if err != nil {
				t.Fatal(err)
			}
			defer store.Close()
			if child != "relay-child" {
				if _, err := store.DB().Exec(`INSERT INTO delegations(task_id,parent_id,child_id,status,machine_name,created_at) VALUES('task','parent',?,'completed','Build box',1)`, child); err != nil {
					t.Fatal(err)
				}
			}
			h := &Host{Registry: agent.NewRegistry(hub.New()), Tasks: tasks, TaskRuntime: namedTaskRuntime{}}
			e := orch.NewEngine(store, h)
			defer e.Close()
			h.SetEngine(e)
			payload, _ := json.Marshal(orch.TurnPayload{Text: "again"})
			_, err = h.Run(t.Context(), orch.Effect{Kind: orch.EffTurnStart, Lane: child, Payload: payload})
			want := "Its worktree on Build box was removed when its result came back. Send a new task."
			commands := []orch.Command{orch.NewCommand("", orch.CmdMessageSend, child, orch.SendPayload{Text: "again"})}
			if child != "relay-child" {
				commands = append(commands, orch.NewCommand("", orch.CmdDelegateFollow, "parent", orch.TaskPayload{TaskID: "task", Brief: "again"}))
			}
			for _, cmd := range commands {
				if err := h.CheckTaskFollowUp(cmd); err == nil || err.Error() != want {
					t.Errorf("request %s: %v", cmd.Kind, err)
				}
			}
			if err == nil || err.Error() != want {
				t.Fatalf("follow-up error = %v, want %q", err, want)
			}
		})
	}
}

func TestARelayedTaskCarriesTheRequestedProjectToTheMac(t *testing.T) {
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	tasks := sharework.New(db)
	var request map[string]any
	detach := tasks.Attach(func(v any) {
		raw, err := json.Marshal(v)
		if err != nil {
			t.Fatal(err)
		}
		if err := json.Unmarshal(raw, &request); err != nil {
			t.Fatal(err)
		}
		tasks.Reply(proto.TaskResult{RequestID: "task"})
	})
	defer detach()
	tasks.Enable(true)
	store, err := orch.Open(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	defer store.Close()
	h := &Host{Tasks: tasks}
	e := orch.NewEngine(store, h)
	defer e.Close()
	h.SetEngine(e)
	_, err = h.launchTask(t.Context(), orch.Effect{}, orch.LaunchPayload{TaskID: "task", Parent: "parent", Env: "devbox", HostProject: "/srv/chosen"})
	if err != nil {
		t.Fatal(err)
	}
	if request["projectId"] != "/srv/chosen" {
		t.Fatalf("relayed request lost the project: %v", request)
	}
}

func TestALocalTaskStillAcceptsAFollowUpAfterItsResultComesBack(t *testing.T) {
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	tasks := sharework.New(db)
	if _, err := db.Exec(`INSERT INTO task_placements(id,requested,caller,ord,state,transfer) VALUES('local','','parent',1,'done','{"ChildID":"child"}')`); err != nil {
		t.Fatal(err)
	}
	reg := agent.NewRegistry(hub.New())
	driver := &moveDriver{}
	driver.agent = reg.Add("child", "/repo", "claude", driver)
	h := &Host{Registry: reg, Tasks: tasks}
	payload, _ := json.Marshal(orch.TurnPayload{Text: "again"})
	if _, err := h.Run(t.Context(), orch.Effect{Kind: orch.EffTurnStart, Lane: "child", Payload: payload}); err != nil {
		t.Fatal(err)
	}
	if driver.prompts.Load() != 1 {
		t.Fatal("local follow-up never reached the child")
	}
}

type oneMachine struct {
	TaskRuntime
	host *sessionmove.Host
}

func (r oneMachine) Host(context.Context, string) (*sessionmove.Host, error) { return r.host, nil }

func TestATaskFinishedTwiceAtOnceBringsItsBranchBackBothTimes(t *testing.T) {
	home, err := filepath.EvalSymlinks(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	repo := filepath.Join(home, "app")
	if out, err := exec.Command("git", "init", "-q", repo).CombinedOutput(); err != nil {
		t.Fatalf("%v: %s", err, out)
	}
	if out, err := exec.Command("git", "-C", repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "one", "--allow-empty").CombinedOutput(); err != nil {
		t.Fatalf("%v: %s", err, out)
	}
	host := sessionmove.Local(home, filepath.Join(home, ".zoes"), os.Environ)
	pack, err := sessionmove.PackFor(host, repo, host, repo, "task1")
	if err != nil {
		t.Fatal(err)
	}
	placed, err := sessionmove.PlaceTask(host, repo, "task1", pack)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(placed.Path, "new.txt"), []byte("result"), 0o600); err != nil {
		t.Fatal(err)
	}
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	if _, err := db.Exec(`INSERT INTO task_placements(id,requested,caller,ord,state,transfer) VALUES('task1','','parent',1,'running','{}')`); err != nil {
		t.Fatal(err)
	}
	h := &Host{Tasks: sharework.New(db), TaskRuntime: oneMachine{host: host}}
	if err := h.Tasks.Save("task1", taskTransfer{SourceProject: repo, Name: "result", Pack: pack, Placed: placed}); err != nil {
		t.Fatal(err)
	}
	var calls sync.WaitGroup
	for range 2 {
		calls.Go(func() {
			if branch, err := h.FinishTask(t.Context(), orch.Delegation{TaskID: "task1"}); err != nil || branch != "zoes/task-result" {
				t.Errorf("%q, %v", branch, err)
			}
		})
	}
	calls.Wait()
}
