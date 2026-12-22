//go:build unix

package e2e

import (
	"slices"
	"strings"
	"testing"

	"pocketd/internal/proto"
)

func taskIn(p *Phone, h *Harness, bot, task, state string) (g proto.WorkGet) {
	p.t.Helper()
	defer func() {
		if p.t.Failed() {
			p.t.Logf("%s was last %s/%s %q round %d, runs %+v", task, g.Row.State, g.Row.Reason, g.Row.ReasonText, g.Row.Round, g.Runs)
		}
	}()
	h.eventually(task+" "+state, func() bool {
		g = work[proto.WorkGet](p, "bottask.get", bot, map[string]any{"taskId": task})
		return strings.TrimSuffix(g.Row.State+"/"+g.Row.Reason, "/") == state
	})
	return g
}

func TestABotsTaskGoesThroughTwoRoundsAndIsApprovedAcrossRestarts(t *testing.T) {
	h := Start(t, launchReady(""))
	caps := []string{proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2}
	phone := h.Owner(caps...)
	bot := createBot(phone, h, "Scout")
	fakeScript(t, h, "round-lead", `mcp delegate_task {"task":"round-worker","title":"Build","project":"`+h.Repo+`"}`)
	fakeScript(t, h, "round-worker", "put-file a.txt one", "exec "+commitOne, "exec test -f a.txt", "usage 100 20 300", "say built, now round-submit")
	fakeScript(t, h, "round-again", "put-file b.txt two", "exec "+commitOne, "say built more, now round-submit")
	fakeScript(t, h, "round-submit", `mcp bot_task_submit {"summary":"The files are there","checks":[{"criterion":"c1","status":"passed","how":"Looked","command":"test -f a.txt"}]}`)

	task := work[proto.WorkDone](phone, "bottask.create", bot, map[string]any{"project": h.Repo, "text": "round-lead", "criteria": []string{"a.txt is there"}}).TaskID
	g := taskIn(phone, h, bot, task, "review")
	if g.Handin == nil || g.Handin.Checks[0].Source != proto.WorkSourceSeen || g.Totals.Usage == nil {
		t.Fatalf("handed in: %+v, totals %+v", g.Handin, g.Totals)
	}
	changes := func(scope string) proto.WorkChanges {
		t.Helper()
		c := work[proto.WorkChanges](phone, "bottask.changes", bot, map[string]any{"taskId": task, "scope": scope})
		if len(c.Branches) != 1 {
			t.Fatalf("branches: %+v", c.Branches)
		}
		return c
	}
	first := changes("all").Branches[0]
	if len(first.Commits) != 1 || first.Files[0].Path != "a.txt" {
		t.Fatalf("round 1: %+v", first)
	}

	h.Restart()
	phone = h.Owner(caps...)
	g = taskIn(phone, h, bot, task, "review")
	work[proto.WorkDone](phone, "bottask.sendback", bot, map[string]any{"taskId": task, "revision": g.Revision, "text": "round-again",
		"notes": []proto.WorkNote{{BranchID: first.ID, Path: "a.txt", Side: "new", Line: 1, Head: first.Head, Snippet: "one", Text: "Only one?"}}})
	if g = taskIn(phone, h, bot, task, "review"); g.Row.Round != 2 {
		t.Fatalf("handed in round %d", g.Row.Round)
	}
	if all, round := changes("all").Branches[0], changes("round").Branches[0]; len(all.Commits) != 2 || len(round.Commits) != 1 || round.Files[0].Path != "b.txt" {
		t.Fatalf("round 2: all %+v, since the send back %+v", all, round)
	}

	revision := g.Revision
	work[proto.WorkDone](phone, "bottask.approve", bot, map[string]any{"taskId": task, "revision": revision})
	if code, _ := workRefused(phone, "bottask.sendback", bot, map[string]any{"taskId": task, "revision": revision, "text": "No"}); code != proto.CodeStale {
		t.Errorf("a second decision was refused as %q", code)
	}
	h.Restart()
	phone = h.Owner(caps...)
	taskIn(phone, h, bot, task, "approved")
	var kinds []string
	for _, e := range work[proto.WorkActivity](phone, "bottask.activity", bot, map[string]any{"taskId": task}).Events {
		kinds = append(kinds, e.Kind)
	}
	for _, want := range []string{"opened", "started", "command", "reported", "handed_in", "sent_back", "approved"} {
		if !slices.Contains(kinds, want) {
			t.Errorf("activity has no %s: %v", want, kinds)
		}
	}
}

func TestACrashOfABotOrItsWorkerWaitsForItsOwnerAndRetryGoesOn(t *testing.T) {
	h := Start(t, launchReady(""))
	phone := h.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot := createBot(phone, h, "Scout")
	submit := `mcp bot_task_submit {"summary":"Done"}`
	fakeScript(t, h, "crash-submit", submit)
	fakeScript(t, h, "lead-boom", `mcp delegate_task {"task":"worker-boom","title":"Boom","project":"`+h.Repo+`"}`)
	// Each crashes the script named, which then goes well.
	for _, c := range []struct{ text, crashes, then string }{
		{"own-boom", "own-boom", submit},
		{"lead-boom", "worker-boom", "say fixed, now crash-submit"},
	} {
		fakeScript(t, h, c.crashes, "exec true", "crash")
		task := work[proto.WorkDone](phone, "bottask.create", bot, map[string]any{"project": h.Repo, "text": c.text}).TaskID
		g := taskIn(phone, h, bot, task, "needs/failed")
		if g.Row.ReasonText == "" || !slices.Contains(g.Actions, "retry") {
			t.Fatalf("%s: %q %v", c.text, g.Row.ReasonText, g.Actions)
		}
		fakeScript(t, h, c.crashes, c.then)
		work[proto.WorkDone](phone, "bottask.retry", bot, map[string]any{"taskId": task})
		taskIn(phone, h, bot, task, "review")
	}
}

func TestATaskAtWorkWhenPocketdRestartsEndsWhereItsOwnerSeesIt(t *testing.T) {
	h := Start(t, launchReady(""))
	caps := []string{proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2}
	phone := h.Owner(caps...)
	bot := createBot(phone, h, "Scout")
	fakeScript(t, h, "long-work", "await long-go", `mcp bot_task_submit {"summary":"Done"}`)
	fakeScript(t, h, "long-lead", `mcp delegate_task {"task":"long-worker","title":"Long","project":"`+h.Repo+`"}`)
	fakeScript(t, h, "long-worker", "await long-go", "say done")
	phone.Send(map[string]any{"type": "bot.update", "id": "two", "botId": bot, "patch": map[string]any{"tasksAtOnce": 2}})
	var tasks []string
	for text, runs := range map[string]int{"long-work": 1, "long-lead": 2} {
		task := work[proto.WorkDone](phone, "bottask.create", bot, map[string]any{"project": h.Repo, "text": text}).TaskID
		tasks = append(tasks, task)
		h.eventually("its session at work", func() bool {
			g := work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": task})
			return len(g.Runs) == runs && g.Runs[runs-1].State == proto.WorkRunWorking && g.Runs[runs-1].SessionID != "" && (runs == 1 || g.Runs[0].State == proto.WorkRunDone)
		})
	}
	h.Restart()
	phone = h.Owner(caps...)
	for _, task := range tasks {
		taskIn(phone, h, bot, task, "needs/failed")
	}
}

func TestAHandOffIsARunOfTheTaskOfTheBotThatSentIt(t *testing.T) {
	h := Start(t, launchReady(""))
	phone := h.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot, other := createBot(phone, h, "Scout"), createBot(phone, h, "Ranger")
	fakeScript(t, h, "hand-lead", `mcp delegate_task {"bot":"Ranger","task":"hand-job","title":"Check"}`)
	fakeScript(t, h, "hand-job", "say checked, now hand-submit")
	fakeScript(t, h, "hand-submit", `mcp bot_task_submit {"summary":"Ranger checked it"}`)
	task := work[proto.WorkDone](phone, "bottask.create", bot, map[string]any{"project": h.Repo, "text": "hand-lead"}).TaskID
	g := taskIn(phone, h, bot, task, "review")
	if !slices.ContainsFunc(g.Runs, func(r proto.WorkRun) bool { return r.Kind == proto.WorkRunHandoff && r.Name == "Ranger" }) {
		t.Errorf("runs: %+v", g.Runs)
	}
	if l := work[proto.WorkList](phone, "bottask.list", "", map[string]any{"botIds": []string{other}}); len(l.Rows) != 0 {
		t.Errorf("the other bot has tasks: %+v", l.Rows)
	}
}
