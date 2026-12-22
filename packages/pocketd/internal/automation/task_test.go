package automation

import (
	"errors"
	"testing"
	"time"

	"pocketd/internal/launch"
	"pocketd/internal/proto"
)

func botAutomation(t *testing.T, s *Store) proto.Automation {
	t.Helper()
	a, err := s.Save(botWake(false, ""), at(9, 8, 0))
	if err != nil {
		t.Fatal(err)
	}
	return a
}

func ran(t *testing.T, s *Store, status string) proto.Run {
	t.Helper()
	var r proto.Run
	eventually(t, "a run to be "+status, func() bool {
		_, runs := s.Snapshot()
		if len(runs) > 0 {
			r = runs[len(runs)-1]
		}
		return r.Status == status
	})
	return r
}

func TestABotsFiringStartsTheSessionOfItsTask(t *testing.T) {
	s := openNew(t)
	a := botAutomation(t, s)
	heard := make(chan string, 1)
	sch := scheduler(s, at(9, 9, 0), func(runID string, _ proto.Automation) launch.Result {
		r, _ := s.Run(runID)
		heard <- r.BotTask
		return launch.Result{AgentID: "agent1"}
	}, func(string) (Seen, bool) { return Seen{Status: "working"}, true })
	bound := make(chan string, 1)
	sch.Task = func(_ proto.Automation, start func(string) (string, error)) (string, bool, error) {
		session, err := start("bt_1")
		bound <- session
		return "bt_1", false, err
	}
	if _, err := sch.RunNow(a.ID); err != nil {
		t.Fatal(err)
	}
	if got := <-heard; got != "bt_1" {
		t.Errorf("the start knew of task %q", got)
	}
	if got := <-bound; got != "agent1" {
		t.Errorf("the task got session %q", got)
	}
	if r := ran(t, s, "running"); r.BotTask != "bt_1" || r.AgentID != "agent1" {
		t.Errorf("run = %+v", r)
	}
}

func TestAFiringWhoseLastTaskIsUnfinishedIsSkippedForIt(t *testing.T) {
	db := newDB(t)
	s := open(t, db)
	a := botAutomation(t, s)
	sch := scheduler(s, at(9, 9, 0), refuse("must not start"), nil)
	sch.Task = func(proto.Automation, func(string) (string, error)) (string, bool, error) { return "bt_old", true, nil }
	if _, err := sch.RunNow(a.ID); err != nil {
		t.Fatal(err)
	}
	r := ran(t, s, "skipped")
	if r.Why != "previous" || r.BotTask != "bt_old" || r.FinishedAt == 0 {
		t.Errorf("run = %+v", r)
	}
	if kept, ok := open(t, db).Run(r.ID); !ok || kept.BotTask != "bt_old" {
		t.Errorf("after a reload = %+v", kept)
	}
}

func TestAFiringThatCanOpenNoTaskFails(t *testing.T) {
	s := openNew(t)
	a := botAutomation(t, s)
	sch := scheduler(s, at(9, 9, 0), refuse("must not start"), nil)
	sch.Task = func(proto.Automation, func(string) (string, error)) (string, bool, error) {
		return "", false, errors.New("This bot is gone")
	}
	if _, err := sch.RunNow(a.ID); err != nil {
		t.Fatal(err)
	}
	if r := ran(t, s, "failed"); r.Why != "This bot is gone" {
		t.Errorf("run = %+v", r)
	}
}

func TestOnlyARunWithoutATaskHoldsBackTheNextFiringByItself(t *testing.T) {
	for task, want := range map[string]string{"": "skipped", "bt_1": "pending"} {
		s := openNew(t)
		a := botAutomation(t, s)
		first, err := s.Begin(a.ID, at(9, 8, 30))
		if err != nil {
			t.Fatal(err)
		}
		if err := s.Update(first.ID, func(r *proto.Run) { r.Status, r.BotTask = "running", task }); err != nil {
			t.Fatal(err)
		}
		next, _ := s.Automation(a.ID)
		due := time.UnixMilli(next.NextRunAt)
		if run, ok := s.Claim(a.ID, due, due); !ok || run.Status != want {
			t.Errorf("with task %q the next firing is %+v", task, run)
		}
	}
}
