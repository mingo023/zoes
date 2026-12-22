package bottask

import (
	"slices"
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
