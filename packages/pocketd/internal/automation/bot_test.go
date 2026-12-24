package automation

import (
	"database/sql"
	"testing"
	"time"

	"pocketd/internal/launch"
	"pocketd/internal/proto"
)

func withBot(t *testing.T) (*sql.DB, *Store, proto.Automation) {
	t.Helper()
	db := newDB(t)
	if _, err := db.Exec(`INSERT INTO zoes_bots (id, name, provider, model, effort, access, created_at) VALUES ('b1', 'Scout', 'claude', '', '', 'auto', 1)`); err != nil {
		t.Fatal(err)
	}
	s := open(t, db)
	a := morning
	a.Folder, a.BotID = "", "b1"
	a, err := s.Save(a, at(9, 8, 0))
	if err != nil {
		t.Fatal(err)
	}
	return db, s, a
}

func TestAnAutomationOfABotLoadsBackAndGoesWithIt(t *testing.T) {
	db, s, a := withBot(t)
	saved(t, s, at(9, 8, 0))
	if got, _ := open(t, db).Automation(a.ID); got.BotID != "b1" || got.Folder != "" {
		t.Fatalf("%+v", got)
	}
	a.Name = "Renamed"
	if _, err := s.Save(a, at(9, 8, 1)); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`DELETE FROM zoes_bots`); err != nil {
		t.Fatal(err)
	}
	if err := s.Reload(); err != nil {
		t.Fatal(err)
	}
	if autos, _ := s.Snapshot(); len(autos) != 1 || autos[0].BotID != "" {
		t.Fatalf("%+v", autos)
	}
}

func TestARunOfABotNeverStartsASession(t *testing.T) {
	for name, c := range map[string]struct {
		posted Posted
		status string
		why    string
	}{
		"its chat takes it": {Posted{Result: launch.Result{AgentID: "a1", TerminalID: "t1"}, After: 4, Access: "auto"}, "succeeded", ""},
		"it is paused":      {Posted{Skipped: "This bot is paused"}, "skipped", "This bot is paused"},
		"its chat is gone":  {Posted{Result: launch.Result{Err: &launch.Failure{Message: "gone"}}}, "failed", "gone"},
	} {
		t.Run(name, func(t *testing.T) {
			_, s, a := withBot(t)
			sched := scheduler(s, at(9, 8, 30), func(string, proto.Automation) launch.Result {
				t.Error("a session was started")
				return launch.Result{}
			}, nil)
			sched.PostBot = func(got proto.Automation) Posted {
				if got.ID != a.ID {
					t.Errorf("%+v", got)
				}
				return c.posted
			}
			sched.Turn = func(after int64, prompt, _ string) Watcher {
				if after != 4 || prompt != a.Prompt {
					t.Errorf("follows %d %q", after, prompt)
				}
				return func(string) (Seen, bool) { return Seen{Status: "done", Answered: true, Summary: "3 open"}, true }
			}
			run, err := sched.RunNow(a.ID)
			if err != nil {
				t.Fatal(err)
			}
			eventually(t, "the run to end", func() bool { return runOf(t, s, run.ID).Status == c.status })
			if got := runOf(t, s, run.ID); got.Why != c.why || got.Access != c.posted.Access || got.AgentID != c.posted.AgentID {
				t.Fatalf("%+v", got)
			}
			time.Sleep(10 * time.Millisecond)
		})
	}
}
