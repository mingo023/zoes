//go:build unix

package e2e

import (
	"database/sql"
	"encoding/json"
	"fmt"
	"path/filepath"
	"slices"
	"strings"
	"syscall"
	"testing"

	"pocketd/internal/proto"
	"pocketd/internal/statedb"
)

func TestABotsAutomationOpensATaskThatItsHomeChatWorks(t *testing.T) {
	h := Start(t, launchReady(""))
	phone := h.Owner(proto.CapBotsV2, proto.CapAutomations, proto.CapBotTasksV2)
	bot, home := startBot(phone, h, "Scout")
	runHomeAutomation(h, phone, bot)
	var task string
	phone.WaitFor("the run's task", runsAre(func(runs []proto.Run) bool {
		if len(runs) == 1 {
			task = runs[0].BotTask
		}
		return task != ""
	}))
	h.eventually("the Home chat on the task", func() bool {
		g := work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": task})
		return len(g.Runs) == 1 && g.Runs[0].SessionID == home
	})
}

func runHomeAutomation(h *Harness, phone *Phone, bot string) {
	h.t.Helper()
	runNow(phone, saveHomeAutomation(h, phone, bot, "", "nightly check"))
}

func saveHomeAutomation(h *Harness, phone *Phone, bot, id, prompt string) string {
	h.t.Helper()
	phone.Send(map[string]any{"type": "automation.save", "id": "as", "automation": map[string]any{
		"id": id, "name": "Nightly", "prompt": prompt, "provider": "claude", "folder": h.Repo, "botId": bot, "resultsTo": "home",
		"schedule": map[string]any{"kind": "days", "days": []int{1}, "time": "09:00"}, "enabled": true}})
	phone.WaitFor("the automation", func(m Message) bool {
		var a proto.Automations
		if m.Type == "automations" && json.Unmarshal([]byte(m.Raw), &a) == nil && len(a.Automations) == 1 && a.Automations[0].Prompt == prompt {
			id = a.Automations[0].ID
			return true
		}
		return false
	})
	return id
}

func runNow(phone *Phone, auto string) {
	phone.t.Helper()
	phone.Send(map[string]any{"type": "automation.run", "id": "ar", "automationId": auto})
}

func TestAFiringOfABotOnALinkedHostOpensItsTaskThere(t *testing.T) {
	mac, host := linkedHost(t)
	phone := mac.Owner(proto.CapBotsV2, proto.CapAutomations, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot := createBot(phone, mac, "Scout")
	home := moveBot(phone, bot, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") }).HomeAgentID
	runIs := func(n int, status string) (run proto.Run) {
		t.Helper()
		phone.WaitFor(fmt.Sprintf("run %d %s", n, status), runsAre(func(runs []proto.Run) bool {
			if len(runs) == n {
				run = runs[0]
			}
			return run.Status == status && run.BotTask != ""
		}))
		return run
	}
	get := func(task string) proto.WorkGet {
		t.Helper()
		return work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": task})
	}
	in := func(task, state, reason string) {
		t.Helper()
		mac.eventually(task+" "+state+"/"+reason, func() bool { g := get(task); return g.Row.State == state && g.Row.Reason == reason })
	}

	auto := saveHomeAutomation(mac, phone, bot, "", "await never")
	runNow(phone, auto)
	first := runIs(1, "running").BotTask
	mac.eventually("the Home chat there on the task", func() bool {
		g := get(first)
		return len(g.Runs) == 1 && g.Runs[0].SessionID == home
	})
	if r := get(first).Row; r.Host != "devbox" || r.Origin != proto.WorkOriginSchedule || r.OriginName != "Nightly" || r.ProjectName != "wt" {
		t.Errorf("its row = %+v", r)
	}
	there := work[proto.WorkList](host.Owner(proto.CapBotsV2, proto.CapBotTasksV2), "bottask.list", "", nil)
	here := work[proto.WorkList](phone, "bottask.list", "", nil)
	for _, l := range []proto.WorkList{there, here} {
		if len(l.Rows) != 1 || l.Rows[0].TaskID != first {
			t.Errorf("rows = %+v, want the one task", l.Rows)
		}
	}

	work[proto.WorkDone](phone, "bottask.stop", bot, map[string]any{"taskId": first})
	in(first, proto.WorkStateNeeds, proto.WorkReasonStopped)
	runIs(1, "cancelled")
	runNow(phone, auto)
	if r := runIs(2, "skipped"); r.Why != "previous" || r.BotTask != first {
		t.Errorf("run = %+v, want it skipped for %s", r, first)
	}
	work[proto.WorkDone](phone, "bottask.close", bot, map[string]any{"taskId": first})

	saveHomeAutomation(mac, phone, bot, auto, "nightly check")
	runNow(phone, auto)
	second := runIs(3, "succeeded").BotTask
	in(second, proto.WorkStateNeeds, proto.WorkReasonNotHandedIn)
	runNow(phone, auto)
	if third := runIs(4, "succeeded").BotTask; third == first || third == second {
		t.Errorf("the next firing opened no task of its own: %s", third)
	}
	in(second, proto.WorkStateClosed, proto.WorkReasonReplaced)
}

func TestABotMovedOffALinkedHostEndsTheRunOfItsFiringThere(t *testing.T) {
	mac, _ := linkedHost(t)
	phone := mac.Owner(proto.CapBotsV2, proto.CapAutomations, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot := createBot(phone, mac, "Scout")
	moveBot(phone, bot, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") })
	auto := saveHomeAutomation(mac, phone, bot, "", "await never")
	runNow(phone, auto)
	var task string
	phone.WaitFor("the firing at work", runsAre(func(runs []proto.Run) bool {
		if len(runs) == 1 {
			task = runs[0].BotTask
		}
		return task != "" && runs[0].Status == "running"
	}))
	mac.eventually("its task at work there", func() bool {
		g := work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": task})
		return g.Row.State == proto.WorkStateWorking && len(g.Runs) == 1 && g.Runs[0].State == proto.WorkRunWorking
	})

	moveBot(phone, bot, "", func(proto.BotInfo) bool { return true })
	phone.WaitFor("its run cancelled", runsAre(func(runs []proto.Run) bool { return len(runs) == 1 && runs[0].Status == "cancelled" }))
	mac.eventually("its task stopped in the list", func() bool {
		l := work[proto.WorkList](phone, "bottask.list", "", map[string]any{"taskIds": []string{task}})
		return len(l.Rows) == 1 && l.Rows[0].State == proto.WorkStateNeeds && l.Rows[0].Reason == proto.WorkReasonStopped
	})
	saveHomeAutomation(mac, phone, bot, auto, "nightly check")
	runNow(phone, auto)
	phone.WaitFor("the next firing here", runsAre(func(runs []proto.Run) bool {
		return len(runs) == 2 && runs[0].Status == "succeeded" && runs[0].BotTask != task
	}))
}

func TestABotsMoveStopsItsTaskWhereItRuns(t *testing.T) {
	for _, c := range []struct {
		name, from, to string
		text, state    string
		offline        bool
	}{
		{"off a host", "devbox", "", "stay-busy", "working", false},
		{"off a host that is offline", "devbox", "", "stay-busy", "working", true},
		{"off a host where only its worker still runs", "devbox", "", "lead-fails", "needs", false},
		{"to a host", "", "devbox", "stay-busy", "working", false},
	} {
		t.Run(c.name, func(t *testing.T) {
			mac, host := linkedHost(t)
			phone := mac.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
			bot := createBot(phone, mac, "Scout")
			fakeScript(t, mac, "stay-busy", "await never")
			hostScript(t, host, "stay-busy", "await never")
			hostScript(t, host, "lead-fails", `mcp delegate_task {"task":"stay-busy","title":"Build","project":"`+host.Repo+`"}`, "fail Out of credits")
			moved := func(to string) {
				moveBot(phone, bot, to, func(b proto.BotInfo) bool { return to == "" || strings.HasPrefix(b.HomeAgentID, to+"/") })
			}
			there := mac
			if c.from != "" {
				moved(c.from)
				there = host
			}
			task := work[proto.WorkDone](phone, "bottask.create", bot, map[string]any{"text": c.text}).TaskID
			var session string
			mac.eventually("its task at work", func() bool {
				g := work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": task})
				i := slices.IndexFunc(g.Runs, func(r proto.WorkRun) bool { return r.State == proto.WorkRunWorking && r.SessionID != "" })
				if i < 0 {
					return false
				}
				_, theirs, tagged := strings.Cut(g.Runs[i].SessionID, "/")
				if session = theirs; !tagged {
					session = g.Runs[i].SessionID
				}
				return g.Row.State == c.state
			})
			back := func() {}
			if c.offline {
				back = dropLink(t, mac, host)
			}
			moved(c.to)
			back()
			mac.eventually("the task stopped", func() bool {
				l := work[proto.WorkList](phone, "bottask.list", "", map[string]any{"taskIds": []string{task}})
				return len(l.Rows) == 1 && l.Rows[0].State == proto.WorkStateNeeds && l.Rows[0].Reason == proto.WorkReasonStopped
			})
			mac.eventually("its session stopped", func() bool {
				a, ok := hostAgent(t, there, "x/"+session)
				return !ok || a.Status != "working"
			})
		})
	}
}

func TestAnAutomationInAWorktreeFiresOnALinkedHostInItsProject(t *testing.T) {
	mac, _ := linkedHost(t)
	phone := mac.Owner(proto.CapBotsV2, proto.CapAutomations, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot := createBot(phone, mac, "Scout")
	moveBot(phone, bot, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") })
	auto := saveHomeAutomation(mac, phone, bot, "", "nightly check")
	tree := filepath.Join(t.TempDir(), "side")
	gitOut(t, mac.Repo, "worktree", "add", "-q", "-b", "side", tree)
	// No client picks a worktree; schedule_task keeps the one its session is in.
	mac.Stop(syscall.SIGTERM)
	db, err := sql.Open("sqlite", "file:"+statedb.Path(mac.Home)+"?_pragma=busy_timeout(5000)")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`UPDATE automations SET tree = ? WHERE id = ?`, tree, auto); err != nil {
		t.Fatal(err)
	}
	db.Close()
	mac.up()

	phone = mac.Owner(proto.CapHosts, proto.CapBotsV2, proto.CapAutomations, proto.CapOrchestrator, proto.CapBotTasksV2)
	waitLink(phone, "devbox", proto.LinkOnline, "")
	runNow(phone, auto)
	var run proto.Run
	phone.WaitFor("its run over", runsAre(func(runs []proto.Run) bool {
		if len(runs) == 1 {
			run = runs[0]
		}
		return run.FinishedAt > 0
	}))
	if run.Status != "succeeded" {
		t.Fatalf("run = %+v", run)
	}
	if r := work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": run.BotTask}).Row; r.Host != "devbox" || r.ProjectName != "wt" {
		t.Errorf("its row = %+v", r)
	}
}
