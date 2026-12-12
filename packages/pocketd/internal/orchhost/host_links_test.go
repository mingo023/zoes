package orchhost

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"pocketd/internal/agent"
	"pocketd/internal/broker"
	"pocketd/internal/hostlink"
	"pocketd/internal/hub"
	"pocketd/internal/machinepolicy"
	sessionmove "pocketd/internal/move"
	"pocketd/internal/ops"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/registry"
	"pocketd/internal/sharework"
	"pocketd/internal/statedb/dbtest"
	"pocketd/internal/sysstat"
)

func TestLinkedTasksCheckTheDestinationsOwnPolicyForTheSourceHost(t *testing.T) {
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	projects, err := registry.Open(db)
	if err != nil {
		t.Fatal(err)
	}
	h := &Host{Policy: machinepolicy.New(db, nil), Projects: projects}
	link := hostlink.Record{ID: "link-one", SourceID: "vps1", TargetID: "vps2"}
	for _, policy := range []string{"ask", "nothing", "run"} {
		if err := h.Policy.Set(proto.MachinePolicy{MachineID: "vps1", AgentsFromOthers: policy, HighestAccess: "edits"}, "owner:test"); err != nil {
			t.Fatal(err)
		}
		access, err := h.linkAccess(t.Context(), link, "caller", "/project", "title", "full")
		if policy == "run" {
			if err != nil || access != "edits" {
				t.Fatalf("access %q: %v", access, err)
			}
		} else if err == nil {
			t.Fatalf("policy %s allowed a linked task", policy)
		}
	}
	if _, err := h.linkAccess(t.Context(), hostlink.Record{ID: "other", SourceID: "other", TargetID: "vps2"}, "caller", "/project", "title", "full"); err == nil || !strings.Contains(err.Error(), "permission cards") {
		t.Fatalf("another host claimed vps1's policy: %v", err)
	}
}

func TestAlwaysApprovingALinkedTaskGrantsOnlyTheRegisteredDestinationProject(t *testing.T) {
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	for _, query := range []string{
		`INSERT INTO projects(id,path,position) VALUES('project-id','/project',0),('other-id','/other',1)`,
		`INSERT INTO hosts(id,name,target,position) VALUES('vps1','vps1','{}',0)`,
	} {
		if _, err := db.Exec(query); err != nil {
			t.Fatal(err)
		}
	}
	projects, err := registry.Open(db)
	if err != nil {
		t.Fatal(err)
	}
	b := broker.New(hub.New())
	h := &Host{Policy: machinepolicy.New(db, b), Projects: projects}
	if err := h.Policy.Set(proto.MachinePolicy{MachineID: "vps1", AgentsFromOthers: "ask", HighestAccess: "edits"}, "owner"); err != nil {
		t.Fatal(err)
	}
	stop := h.Policy.Client()
	defer stop()
	asks := 0
	b.OnAsk = func(r proto.PermissionRequest) {
		asks++
		b.Resolve(r.RequestID, broker.Answer{Decision: "allow", Option: "always", Who: "owner"})
	}
	link := hostlink.Record{ID: "link-one", SourceID: "vps1", TargetID: "vps2"}
	for range 2 {
		access, err := h.linkAccess(t.Context(), link, "caller", "/project", "title", "full")
		if err != nil || access != "edits" {
			t.Fatalf("Always approval did not authorize the linked task: access=%q err=%v", access, err)
		}
	}
	if asks != 1 {
		t.Fatalf("Always approval asked %d times", asks)
	}
	var project string
	if err := db.QueryRow(`SELECT project_id FROM machine_grants WHERE machine_id='vps1'`).Scan(&project); err != nil || project != "project-id" {
		t.Fatalf("grant project=%q err=%v", project, err)
	}
	b.OnAsk = func(r proto.PermissionRequest) {
		b.Resolve(r.RequestID, broker.Answer{Decision: "deny", Who: "owner"})
	}
	if _, err := h.linkAccess(t.Context(), link, "caller", "/other", "title", "full"); err == nil {
		t.Fatal("Always approval escaped its project")
	}
	link.SourceID = "another-host"
	if _, err := h.linkAccess(t.Context(), link, "caller", "/project", "title", "full"); err == nil {
		t.Fatal("Always approval escaped its source host")
	}
}

func TestALinkCannotFollowOrCancelATaskOwnedByAnotherLink(t *testing.T) {
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	links := hostlink.New(db, t.TempDir(), t.TempDir())
	h := &Host{Links: links, Policy: machinepolicy.New(db, nil)}
	for _, verb := range []string{"follow", "cancel"} {
		_, err := h.LinkTask(t.Context(), hostlink.Record{ID: "other", SourceID: "other", TargetID: "vps2"}, hostlink.Request{Verb: verb, TaskID: "private"})
		if err == nil {
			t.Fatalf("%s exposed another link's task", verb)
		}
	}
}

type linkedTaskRuntime struct{ TaskRuntime }

func (linkedTaskRuntime) Source(context.Context, string) (sessionmove.Source, error) {
	return sessionmove.Source{Project: "/repo", Summary: proto.AgentSummary{Cwd: "/repo", Access: "full"}}, nil
}

func (linkedTaskRuntime) Host(context.Context, string) (*sessionmove.Host, error) {
	return &sessionmove.Host{Home: "/home", Shared: "/shared", Call: func(m ops.Msg) (ops.Msg, error) {
		if m.Op != "exec" {
			return ops.Msg{}, nil
		}
		var out string
		switch m.Argv[5] {
		case "symbolic-ref":
			out = "main"
		case "rev-parse", "write-tree":
			out = strings.Repeat("a", 40)
		}
		return ops.Msg{Stdout: []byte(out)}, nil
	}}, nil
}

type queuedLinkedTaskRuntime struct {
	linkedTaskRuntime
	tasks  *sharework.Service
	id     string
	cancel context.CancelFunc
}

func (r queuedLinkedTaskRuntime) Reading(context.Context, string, string) (sysstat.Stats, bool, error) {
	if r.tasks.Waiting(r.id) {
		r.cancel()
	}
	return sysstat.Stats{}, true, nil
}

func TestCancellingAQueuedLinkedTaskReleasesTheNextTask(t *testing.T) {
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	if _, err := db.Exec(`INSERT INTO projects(id,path,position) VALUES('project-id','/repo',0)`); err != nil {
		t.Fatal(err)
	}
	projects, err := registry.Open(db)
	if err != nil {
		t.Fatal(err)
	}
	tasks := sharework.New(db)
	if err := tasks.Set(proto.MachineTasks{Limit: 1}, "owner"); err != nil {
		t.Fatal(err)
	}
	agents := agent.NewRegistry(hub.New())
	agents.Add("busy", "/repo", "claude", nil).Working()
	link := hostlink.Record{ID: "link-one", SourceID: "vps1", TargetID: "vps2"}
	ctx, cancel := context.WithCancel(t.Context())
	defer cancel()
	h := &Host{Links: hostlink.New(db, t.TempDir(), t.TempDir()), Tasks: tasks, Projects: projects, Registry: agents, Policy: machinepolicy.New(db, nil), TaskRuntime: queuedLinkedTaskRuntime{tasks: tasks, id: linkTaskID(link.ID, "task-one"), cancel: cancel}}
	if err := h.Policy.Set(proto.MachinePolicy{MachineID: link.SourceID, AgentsFromOthers: "run", HighestAccess: "edits"}, "owner"); err != nil {
		t.Fatal(err)
	}
	_, err = h.LinkTask(ctx, link, hostlink.Request{Verb: "start", TaskID: "task-one", Access: "edits", Pack: []byte("{}"), Task: &proto.TaskRequest{Caller: "caller", ProjectID: "/repo", Agent: "claude", Brief: "work"}})
	if !errors.Is(err, context.Canceled) {
		t.Fatalf("queued task did not return cancellation: %v", err)
	}
	machine := sharework.Machine{Online: true, Allowed: true, SignedIn: true, Project: true, Limit: 1}
	if _, ok, err := tasks.Reserve("next", "", "", []sharework.Machine{machine}); err != nil || !ok {
		t.Fatalf("next task remains blocked after cancellation: placed=%v, err=%v", ok, err)
	}
}

func linkedLaunchHost(t *testing.T) (*Host, string) {
	t.Helper()
	home := t.TempDir()
	t.Setenv("HOME", home)
	links := hostlink.New(dbtest.Open(t, filepath.Join(home, "pocketd.db")), home, filepath.Join(home, ".ssh"))
	public, err := links.Key(t.Context(), "link-one")
	if err != nil {
		t.Fatal(err)
	}
	if err := links.Save(hostlink.Record{ID: "link-one", SourceID: "vps1", TargetID: "vps2", Role: "out", Enabled: true, LastUsed: time.Now().UnixMilli(), Destination: &proto.DirectDestination{Address: "build.example", Port: 22, User: "builder", HostKey: public}}, "owner"); err != nil {
		t.Fatal(err)
	}
	binary, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	bin := t.TempDir()
	if err := os.WriteFile(filepath.Join(bin, "ssh"), []byte("#!/bin/sh\nexec \"$LINK_TEST_BINARY\" -test.run=^TestLinkedTaskSSHProcess$\n"), 0700); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+":"+os.Getenv("PATH"))
	t.Setenv("LINK_TEST_BINARY", binary)
	t.Setenv("LINK_TEST_DIR", home)
	store, err := orch.Open(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = store.Close() })
	h := &Host{Links: links, Tasks: sharework.New(dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))), TaskRuntime: linkedTaskRuntime{}}
	e := orch.NewEngine(store, h)
	t.Cleanup(e.Close)
	h.SetEngine(e)
	return h, home
}

func TestALinkedTaskCancelledBeforeLaunchNeverStartsRemotely(t *testing.T) {
	h, home := linkedLaunchHost(t)
	if _, err := h.engine.Store().DB().Exec(`INSERT INTO delegations(task_id,parent_id,status,environment_id,created_at) VALUES('task-one','caller','cancelled','vps2',1)`); err != nil {
		t.Fatal(err)
	}
	h.EndTask("task-one")
	ctx, cancel := context.WithTimeout(t.Context(), 5*time.Second)
	defer cancel()
	_, err := h.launchLinkedTask(ctx, orch.LaunchPayload{TaskID: "task-one", Parent: "caller", Env: "vps2"})
	if !errors.Is(err, context.Canceled) {
		t.Errorf("cancelled delegation was allowed to launch: %v", err)
	}
	if _, err := os.Stat(filepath.Join(home, "launched")); !errors.Is(err, os.ErrNotExist) {
		t.Fatalf("cancelled delegation started remotely: %v", err)
	}
}

func TestCancellingDuringALinkedLaunchStillCancelsTheRemoteTask(t *testing.T) {
	h, home := linkedLaunchHost(t)
	ctx, cancel := context.WithCancel(t.Context())
	defer cancel()
	done := make(chan error, 1)
	go func() {
		_, err := h.launchLinkedTask(ctx, orch.LaunchPayload{TaskID: "task-one", Parent: "caller", Env: "vps2"})
		done <- err
	}()
	deadline := time.After(5 * time.Second)
	ticker := time.NewTicker(10 * time.Millisecond)
	defer ticker.Stop()
	for {
		if _, err := os.Stat(filepath.Join(home, "launched")); err == nil {
			break
		}
		select {
		case err := <-done:
			t.Fatalf("launch returned before the remote task started: %v", err)
		case <-deadline:
			t.Fatal("remote task did not start")
		case <-ticker.C:
		}
	}
	cancel()
	select {
	case err := <-done:
		if err == nil {
			t.Fatal("cancelled launch succeeded")
		}
	case <-time.After(5 * time.Second):
		t.Fatal("cancelled launch did not return")
	}
	if task, err := os.ReadFile(filepath.Join(home, "cancelled")); err != nil || string(task) != "task-one" {
		t.Fatalf("remote task was left running: cancelled task=%q err=%v", task, err)
	}
}

func TestLinkedTaskSSHProcess(t *testing.T) {
	dir := os.Getenv("LINK_TEST_DIR")
	if dir == "" {
		return
	}
	var r hostlink.Request
	if err := hostlink.ReadFrame(os.Stdin, &r); err != nil {
		os.Exit(1)
	}
	if r.Verb == "start" && len(r.Pack) > 0 {
		if err := os.WriteFile(filepath.Join(dir, "launched"), []byte(r.TaskID), 0600); err != nil {
			os.Exit(1)
		}
		_, _ = os.Stdin.Read(make([]byte, 1))
		os.Exit(1)
	}
	if r.Verb == "cancel" {
		if err := os.WriteFile(filepath.Join(dir, "cancelled"), []byte(r.TaskID), 0600); err != nil {
			os.Exit(1)
		}
	}
	if err := hostlink.WriteFrame(os.Stdout, hostlink.Reply{}); err != nil {
		os.Exit(1)
	}
	os.Exit(0)
}
