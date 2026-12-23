//go:build unix

package e2e

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"sync/atomic"
	"testing"

	"pocketd/internal/proto"
)

var upgradeSeq atomic.Int64

func upgradeAsk[T any](p *Phone, msg map[string]any) T {
	p.t.Helper()
	return answerTo[T](p, fmt.Sprintf("upgrade-%d", upgradeSeq.Add(1)), msg)
}

// POCKETD_OLD names a pocketd built from a commit before bot tasks, which writes the store this one then opens.
func TestWorkAndGoalsAnOlderPocketdLeftAreReadInTheNewTaskList(t *testing.T) {
	old := os.Getenv("POCKETD_OLD")
	if old == "" {
		t.Skip("POCKETD_OLD names no pocketd from before bot tasks")
	}
	h := Start(t, launchReady(""), func(h *Harness) { h.exe, h.resume = old, true })
	caps := []string{proto.CapBotsV2, proto.CapAutomations, proto.CapOrchestrator, proto.CapBotTasks}
	phone := h.Owner(caps...)
	bot, home := startBot(phone, h, "Scout")
	store := storeOf(h)
	idle := func() bool {
		s, _ := store.Session(home)
		q, _ := store.Queue(home, true)
		return s != nil && !s.Busy() && len(q) == 0
	}

	var opened struct{ GoalID string }
	reply := toolReply(phone, home, `goal_open {"text":"Fix keyboard focus","criteria":[{"text":"Focus reaches the last row"}]}`)
	json.Unmarshal([]byte(reply), &opened)
	if opened.GoalID == "" {
		t.Fatalf("no goal opened: %s", reply)
	}
	commitFile(t, h.Repo, "api/a.go", "package api\n")
	phone.Prompt(home, `mcp delegate_task {"task":"put-file api/a.go x","title":"Fix","project":"`+h.Repo+`","goal":"`+opened.GoalID+`"}`)
	h.eventually("the first worker done and the bot idle", func() bool {
		ds, _ := store.Delegations(`title = 'Fix'`)
		return len(ds) == 1 && ds[0].Status == "completed" && ds[0].Delivery == "delivered" && idle()
	})
	phone.WaitFor("the delegating turn's end", turnEnd(home))
	phone.WaitFor("the wake turn's end", turnEnd(home))
	fix := workOf(phone, home, "Fix").TaskID
	upgradeAsk[proto.BotTaskComment](phone, map[string]any{"type": "bot.task.comment", "botId": bot, "taskId": fix, "commentId": "note-1", "text": "Keep it small"})

	runNow(phone, saveHomeAutomation(h, phone, bot, "", `mcp delegate_task {"task":"say hello","title":"Checked","project":"`+h.Repo+`"}`))
	h.eventually("the automation's worker done and the bot idle", func() bool {
		ds, _ := store.Delegations(`title = 'Checked'`)
		return len(ds) == 1 && ds[0].Status == "completed" && ds[0].Delivery == "delivered" && idle()
	})

	toolReply(phone, home, `delegate_task {"task":"await gate","title":"Slow","project":"`+h.Repo+`"}`)
	h.eventually("the second worker at work", func() bool {
		ds, _ := store.Delegations(`title = 'Slow'`)
		return len(ds) == 1 && ds[0].Status == "working"
	})
	phone.Send(map[string]any{"type": "bot.update", "id": "ask", "botId": bot, "patch": map[string]any{"newWork": "ask", "job": "Keeps keyboard focus working"}})
	before := waitBot(phone, "the bot asking before new work", bot, func(b proto.BotInfo) bool { return b.NewWork == "ask" && b.Job != "" })
	toolReply(phone, home, `delegate_task {"task":"say hi","title":"Later","project":"`+h.Repo+`"}`)
	h.eventually("the third worker held for its owner", func() bool {
		ds, _ := store.Delegations(`title = 'Later'`)
		return len(ds) == 1 && ds[0].AwaitsStart && idle()
	})

	// As the app replaces its pocketd: the holders, and the agents in them, stay.
	if code := h.Stop(rebootSignal); code != rebootExit {
		t.Fatalf("the old pocketd exited %d", code)
	}
	h.exe = ""
	h.up()
	phone = h.Owner(append(caps, proto.CapBotTasksV2)...)
	data := func(b proto.BotInfo) []any {
		return []any{b.Name, b.Job, b.Agent, b.Workers, b.Access, b.Avatar, b.Projects, b.NewWork, b.CreatedAt}
	}
	if now := waitBot(phone, "the old bot still listed", bot, func(proto.BotInfo) bool { return true }); !reflect.DeepEqual(data(now), data(before)) {
		t.Errorf("the bot reads %v, was %v", data(now), data(before))
	}
	if got := schedules(h); len(got) != 1 || got[0].Name != "Nightly" || got[0].BotID != bot {
		t.Errorf("the schedules after the upgrade: %+v", got)
	}
	listed := func() map[string]proto.WorkRow {
		rows := map[string]proto.WorkRow{}
		for _, r := range upgradeAsk[proto.WorkList](phone, map[string]any{"type": "bottask.list"}).Rows {
			rows[r.Title] = r
		}
		return rows
	}
	var rows map[string]proto.WorkRow
	h.eventually("the three old tasks in the new list", func() bool {
		rows = listed()
		return len(rows) >= 3
	})
	if r, ok := rows["Checked"]; ok || len(rows) != 3 {
		t.Errorf("the automation's worker is a task: %+v", r)
	}
	if r := rows["Fix"]; r.BotID != bot || r.State != proto.WorkStateClosed || r.Reason != proto.WorkReasonBefore || r.ReasonText != "Done" {
		t.Errorf("the finished worker's task: %+v", r)
	}
	if r := rows["Later"]; r.State != proto.WorkStatePlanned || r.Reason != proto.WorkReasonStart {
		t.Errorf("the held worker's task: %+v", r)
	}
	if r := rows["Slow"]; r.State != proto.WorkStateWorking || r.Reason != proto.WorkReasonRunning {
		t.Errorf("the running worker's task: %+v", r)
	}
	for title, brief := range map[string]string{"Fix": "put-file api/a.go x", "Slow": "await gate", "Later": "say hi"} {
		got := upgradeAsk[proto.WorkGet](phone, map[string]any{"type": "bottask.get", "botId": bot, "taskId": rows[title].TaskID})
		if !strings.Contains(got.Request.Text, brief) || len(got.Runs) == 0 || got.Runs[0].Kind != proto.WorkRunWorker {
			t.Errorf("%s reads request %q with runs %+v", title, got.Request.Text, got.Runs)
		}
	}
	if g := workOf(phone, home, "Fix").Goal; g == nil || g.ID != opened.GoalID || g.State != "open" || len(g.Criteria) != 1 {
		t.Errorf("the goal after the upgrade: %+v", g)
	}
	kept := upgradeAsk[proto.BotTaskComments](phone, map[string]any{"type": "bot.task.comments", "botId": bot, "taskId": fix}).Comments
	if len(kept) != 1 || kept[0].Text != "Keep it small" {
		t.Errorf("the old comment: %+v", kept)
	}

	if err := os.WriteFile(filepath.Join(h.Home, "gate"), nil, 0o600); err != nil {
		t.Fatal(err)
	}
	h.eventually("the running worker's end on its task", func() bool {
		r := listed()["Slow"]
		return r.State == proto.WorkStateNeeds && r.Reason == proto.WorkReasonNotHandedIn
	})

	h.Restart()
	phone = h.Owner(append(caps, proto.CapBotTasksV2)...)
	if again := listed(); len(again) != 3 || again["Fix"].TaskID != rows["Fix"].TaskID {
		t.Errorf("after a second start: %+v", again)
	}
}
