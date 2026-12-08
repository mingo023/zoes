package botwake

import (
	"context"
	"path/filepath"
	"testing"
	"time"

	"pocketd/internal/automation"
	"pocketd/internal/botstore"
	"pocketd/internal/proto"
	"pocketd/internal/statedb"
)

type wakeFixture struct {
	store *botstore.Store
	bot   botstore.Bot
	runs  *Runs
	seen  chan automation.Seen
	gone  bool
}

// newRuns follows the turns of a wake over a watcher the test feeds, one look at a time.
func newRuns(t *testing.T) *wakeFixture {
	t.Helper()
	home := t.TempDir()
	db, err := statedb.Open(home)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { db.Close() })
	store := botstore.Open(db, filepath.Join(home, "state"), func(string) error { return nil })
	b, err := store.CreateBot(botstore.Bot{Name: "CI"}, []byte("soul"), nil, 1)
	if err != nil {
		t.Fatal(err)
	}
	f := &wakeFixture{store: store, bot: b, seen: make(chan automation.Seen, 8)}
	f.runs = &Runs{Bots: store, Now: time.Now, Poll: time.Millisecond,
		Watch: func(int64, string, string) automation.Watcher {
			var last automation.Seen
			return func(string) (automation.Seen, bool) {
				select {
				case last = <-f.seen:
				default:
				}
				return last, !f.gone
			}
		}}
	return f
}

func (f *wakeFixture) begin(t *testing.T) {
	t.Helper()
	d := Due{Bot: f.bot, Ticket: ticket("t1", f.bot.ID, proto.TicketClosed, "", proto.ClosedMerged), Change: botstore.WakeMerged}
	f.runs.Begin(t.Context(), d, "t1_merged", "Ticket #42 was merged.", Sent{Agent: "home", After: 4, Entry: "q1"})
}

func (f *wakeFixture) ended(t *testing.T) botstore.WakeRun {
	t.Helper()
	var runs []botstore.WakeRun
	for range 500 {
		runs, _ = f.store.WakeRuns(f.bot.ID)
		if len(runs) == 1 && runs[0].EndedAt != 0 {
			return runs[0]
		}
		time.Sleep(5 * time.Millisecond)
	}
	t.Fatalf("the wake run never ended: %+v", runs)
	return botstore.WakeRun{}
}

// A wake's turn is a run that ends done with what the bot said last once its chat is back to idle after replying.
func TestAWakeRunEndsDoneWithWhatTheBotSaidLast(t *testing.T) {
	f := newRuns(t)
	f.begin(t)
	f.seen <- automation.Seen{Status: "working", Before: true}
	f.seen <- automation.Seen{Status: "idle", Answered: true, Summary: "main is green again"}
	if got := f.ended(t); got.Outcome != botstore.OutcomeDone || got.Summary != "main is green again" || got.Agent != "home" || got.TicketNumber != 42 {
		t.Fatalf("run = %+v, want done with its summary", got)
	}
}

// A turn lost in a crash is a failed run that says why.
func TestAWakeRunWhoseTurnWasLostFailsWithTheReason(t *testing.T) {
	f := newRuns(t)
	f.begin(t)
	f.seen <- automation.Seen{Fail: "Its turn was lost in a crash"}
	if got := f.ended(t); got.Outcome != botstore.OutcomeFailed || got.Summary != "Its turn was lost in a crash" {
		t.Fatalf("run = %+v, want failed with the reason", got)
	}
}

// A chat that closes under a turn ends the run as failed.
func TestAWakeRunWhoseChatWentAwayFails(t *testing.T) {
	f := newRuns(t)
	f.gone = true
	f.begin(t)
	if got := f.ended(t); got.Outcome != botstore.OutcomeFailed || got.Summary != "Session closed" {
		t.Fatalf("run = %+v, want failed, session closed", got)
	}
}

// A run a restart left open is followed again from what the store kept of its turn.
func TestAWakeRunARestartLeftOpenIsFollowedAgain(t *testing.T) {
	f := newRuns(t)
	if _, err := f.store.BeginWakeRun(botstore.WakeRun{ID: "w1", BotID: f.bot.ID, TicketID: "t1", Change: botstore.WakeMerged, Agent: "home", StartedAt: 1}); err != nil {
		t.Fatal(err)
	}
	f.seen <- automation.Seen{Status: "idle", Answered: true, Summary: "noted"}
	f.runs.Resume(context.Background())
	if got := f.ended(t); got.Outcome != botstore.OutcomeDone || got.Summary != "noted" {
		t.Fatalf("run = %+v, want done", got)
	}
}
