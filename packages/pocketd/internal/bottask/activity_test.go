package bottask

import (
	"slices"
	"strings"
	"testing"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

func TestActivityLeavesOutCallsTheTaskTellsOfItself(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.mu.Lock()
	for _, tool := range []string{"mcp__linear__create", "zoes.send_file", "mcp__zoes__delegate_task", "AskUserQuestion", "zoes.bot_task_attach", "mcp__zoes__bot_task_submit"} {
		b.say(b.sessions[own], proto.Item{Kind: "tool", Call: &proto.ToolCall{Name: tool, Status: "ok", Detail: proto.ToolDetail{Kind: "other", Name: tool}}})
	}
	b.mu.Unlock()
	b.sink.Flush()
	a, err := b.tasks.Activity(proto.BotTaskRequest{ID: "1", BotID: b.bot.ID, TaskID: id})
	if err != nil {
		t.Fatal(err)
	}
	var steps []string
	for _, e := range a.Events {
		if e.Kind == proto.WorkEventStep {
			steps = append(steps, e.Text)
		}
	}
	slices.Sort(steps)
	if !slices.Equal(steps, []string{"linear · create", "zoes.send_file"}) {
		t.Errorf("steps = %q", steps)
	}
	if g := b.get(id); g.Latest == nil || g.Latest.Text != "zoes.send_file" {
		t.Errorf("latest = %+v", g.Latest)
	}
}

func TestAQuestionNobodyAnsweredIsNotToldAsAnswered(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.asks(own, "q1", "question", "Which port?")
	b.reaches(id, "needs/question")
	b.engine.AskClosed(own, "q1", proto.AnswerGone, nil)
	b.reaches(id, "working/running")
	if got := b.events(id); !slices.Contains(got, "question") || slices.Contains(got, "answered") {
		t.Errorf("activity = %v", got)
	}
}

func TestARequestThatExpiredSaysSoOnItsTaskUntilTheHandIn(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	if b.tasks.Asks(own) {
		t.Error("a session that asked nothing waits on its owner")
	}
	b.asks(own, "q1", "question", "Which port?")
	b.reaches(id, "needs/question")
	if !b.tasks.Asks(own) {
		t.Error("the task's own question isn't seen as one")
	}
	b.tasks.AskExpired(own, "q1")
	b.engine.AskClosed(own, "q1", proto.AnswerExpired, nil)
	b.reaches(id, "working/running")
	if got := b.events(id); !slices.Contains(got, "expired") || slices.Contains(got, "answered") {
		t.Errorf("activity = %v", got)
	}
	if got := b.get(id).Asks; len(got) != 1 || !got[0].Expired || got[0].RequestID != "q1" || got[0].Kind != "question" || got[0].AgentID != own || !strings.Contains(got[0].Text, "Which port?") {
		t.Errorf("asks = %+v", got)
	}
	b.submits(own, id, "Done")
	b.end(own, "", "")
	b.reaches(id, "review")
	if got := b.get(id).Asks; len(got) != 0 {
		t.Errorf("handed in, it still shows %+v", got)
	}
}

func TestATurnItsExpiredRequestEndedFailsTheTaskAndNobodyStoppedIt(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.asks(own, "p1", "permission", "make deploy")
	b.reaches(id, "needs/permission")
	b.tasks.AskExpired(own, "p1")
	b.engine.AskClosed(own, "p1", proto.AnswerExpired, nil)
	b.end(own, "", "interrupted")
	if got := b.reaches(id, "needs/failed"); got.ReasonText != orch.Unanswered {
		t.Errorf("it failed with %q", got.ReasonText)
	}
	if got := b.events(id); slices.Contains(got, "stopped") {
		t.Errorf("activity = %v", got)
	}
}

func TestAWorkerItsExpiredRequestEndedFailedAndItsBotIsToldSo(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	worker := b.delegates(own, id, "Deploy").session
	b.end(own, "Waiting", "")
	b.asks(worker, "p1", "permission", "make deploy")
	b.reaches(id, "needs/permission")
	b.tasks.AskExpired(worker, "p1")
	b.engine.AskClosed(worker, "p1", proto.AnswerExpired, nil)
	b.end(worker, "", "interrupted")
	if got := b.prompted(2, "Deploy").text; !strings.Contains(got, orch.Unanswered) || strings.Contains(got, "Stopped by the user") {
		t.Errorf("its bot was told %q", got)
	}
	b.wait("the worker's run failed", func() bool {
		return slices.ContainsFunc(b.get(id).Runs, func(r proto.WorkRun) bool {
			return r.SessionID == worker && r.State == proto.WorkRunFailed && r.Error == orch.Unanswered
		})
	})
	if got := b.events(id); slices.Contains(got, "stopped") {
		t.Errorf("activity = %v", got)
	}
}

func TestAStopRightAfterARequestExpiredIsTheOwners(t *testing.T) {
	expires := func(b *bench, id, session string) {
		b.asks(session, "p1", "permission", "make deploy")
		b.reaches(id, "needs/permission")
		b.tasks.AskExpired(session, "p1")
		b.engine.AskClosed(session, "p1", proto.AnswerExpired, nil)
		b.mu.Lock()
		b.status(b.sessions[session], "working")
		b.mu.Unlock()
		b.reaches(id, "working/running")
	}
	stopped := func(b *bench, id, session string) {
		b.t.Helper()
		b.reaches(id, "needs/stopped")
		b.settled()
		for _, r := range b.get(id).Runs {
			if r.SessionID == session && (r.State != proto.WorkRunStopped || strings.Contains(r.Error, orch.Unanswered)) {
				b.t.Errorf("run = %+v", r)
			}
		}
		if got := b.events(id); slices.Contains(got, proto.WorkEventFailed) {
			b.t.Errorf("activity = %v", got)
		}
	}
	t.Run("of its own run", func(t *testing.T) {
		b := newBench(t, nil)
		id := b.asked("Fix cart")
		own := b.prompted(1, "Fix cart").session
		expires(b, id, own)
		b.do("stop", id, nil)
		stopped(b, id, own)
	})
	t.Run("of a worker's session", func(t *testing.T) {
		b := newBench(t, nil)
		id := b.asked("Fix cart")
		own := b.prompted(1, "Fix cart").session
		worker := b.delegates(own, id, "Deploy").session
		b.end(own, "Waiting", "")
		expires(b, id, worker)
		b.dispatch(orch.CmdTurnInterrupt, worker, orch.StopPayload{})
		if got := b.prompted(2, "Deploy").text; strings.Contains(got, orch.Unanswered) || !strings.Contains(got, "Stopped by the user") {
			t.Errorf("its bot was told %q", got)
		}
	})
}

func TestAStopAfterARequestExpiredAndTheWorkWentOnIsTheOwners(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.asks(own, "p1", "permission", "make deploy")
	b.reaches(id, "needs/permission")
	b.tasks.AskExpired(own, "p1")
	b.engine.AskClosed(own, "p1", proto.AnswerExpired, nil)
	b.mu.Lock()
	b.status(b.sessions[own], "working")
	b.mu.Unlock()
	b.reaches(id, "working/running")
	b.ran(own, "make test")
	b.sink.Flush()
	b.do("stop", id, nil)
	b.reaches(id, "needs/stopped")
	b.settled()
	if r := b.get(id).Runs[0]; r.State != proto.WorkRunStopped || r.Error != "" {
		t.Errorf("run = %+v", r)
	}
	if got := b.events(id); got[len(got)-1] != "stopped" {
		t.Errorf("activity = %v", got)
	}
}
