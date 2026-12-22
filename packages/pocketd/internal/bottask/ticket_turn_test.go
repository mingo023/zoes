package bottask

import (
	"slices"
	"testing"

	"pocketd/internal/orch"
)

// homeTurn starts a turn in the bot's Home chat with a prompt of origin.
func (b *bench) homeTurn(origin, text string) (home string) {
	b.t.Helper()
	home, err := b.Home("")
	if err != nil {
		b.t.Fatal(err)
	}
	b.dispatch(orch.CmdMessageSend, home, orch.SendPayload{Text: text, Mode: "queue", Origin: origin})
	b.prompted(1, text)
	return home
}

func (b *bench) opened() (n int) {
	b.t.Helper()
	if err := b.store.DB().QueryRow(`SELECT COUNT(*) FROM bot_tasks`).Scan(&n); err != nil {
		b.t.Fatal(err)
	}
	return n
}

func (b *bench) opensNone(session string) {
	b.t.Helper()
	if _, err := b.tasks.Open(session, NewTask{Title: "Look", Request: "Look"}); err == nil || err.Error() != "This turn is about a ticket, which opens no task. Do the work without one" {
		b.t.Errorf("bot_task_open in a ticket turn: %v", err)
	}
}

func TestATicketTurnAndTheWakeOfItsWorkerOpenNoTask(t *testing.T) {
	b := newBench(t, nil)
	home := b.homeTurn(orch.OriginTicket, "Ticket #1 was closed")
	b.opensNone(home)
	w := b.delegates(home, "", "Tidy")
	b.end(home, "Looking", "")
	b.end(w.session, "Tidied", "")
	b.prompted(1, "Tidied")
	b.opensNone(home)
	b.delegates(home, "", "Again")
	b.end(home, "", "")
	b.settled()
	b.boot() // a start adopts the workers it finds on no task
	b.settled()
	if n := b.opened(); n != 0 {
		t.Fatalf("%d tasks\n%s", n, b.dump())
	}

	b.homeTurn(orch.OriginUser, "Now keep the cart")
	if _, err := b.tasks.Open(home, NewTask{Title: "Keep the cart", Request: "Keep it"}); err != nil || b.opened() != 1 {
		t.Fatalf("the owner's next turn: %v, %d tasks", err, b.opened())
	}
}

func TestATicketTurnLeavesTheBotsOtherTasksAsTheyWere(t *testing.T) {
	b := newBench(t, nil)
	id, _, _ := b.handedIn("Fix cart")
	before, events := where(b.task(id)), b.events(id)
	home := b.homeTurn(orch.OriginTicket, "Ticket #1 was closed")
	w := b.delegates(home, "", "Tidy")
	b.end(home, "Looking", "")
	b.end(w.session, "Tidied", "")
	b.prompted(1, "Tidied")
	b.end(home, "", "")
	b.settled()
	if got := where(b.task(id)); got != before || !slices.Equal(b.events(id), events) || b.opened() != 1 {
		t.Fatalf("it was %s %v, is %s %v among %d", before, events, got, b.events(id), b.opened())
	}
}
