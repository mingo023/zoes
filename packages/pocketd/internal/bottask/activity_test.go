package bottask

import (
	"slices"
	"strings"
	"testing"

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
	if got := b.reaches(id, "needs/failed"); got.ReasonText != unanswered {
		t.Errorf("it failed with %q", got.ReasonText)
	}
	if got := b.events(id); slices.Contains(got, "stopped") {
		t.Errorf("activity = %v", got)
	}
}
