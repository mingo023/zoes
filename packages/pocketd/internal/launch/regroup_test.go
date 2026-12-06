package launch

import (
	"strings"
	"testing"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
)

// A member's live chat is told once, on its next turn, that its group changed, with the roster as it now stands;
// a bot the change didn't touch is told nothing.
func TestALiveMemberIsToldOnItsNextTurnThatItsGroupChanged(t *testing.T) {
	b, s := storeBots(t)
	qa := mustBot(t, s, botstore.Bot{Name: "QA", Access: "auto"})
	dev := mustBot(t, s, botstore.Bot{Name: "Dev", Access: "auto"})
	loner := mustBot(t, s, botstore.Bot{Name: "Loner", Access: "auto"})
	g, err := s.CreateGroup(botstore.Group{Name: "Crew"}, []string{qa.ID}, 1)
	if err != nil {
		t.Fatal(err)
	}
	_, run := launched(t, b, s, &bots.Bot{ID: qa.ID}, "auto")
	if err := s.Bind(run.ID, "t1", "a1"); err != nil {
		t.Fatal(err)
	}
	_, alone := launched(t, b, s, &bots.Bot{ID: loner.ID}, "auto")
	if err := s.Bind(alone.ID, "t2", "a2"); err != nil {
		t.Fatal(err)
	}
	if got := b.TurnPrefix("t1"); got != "" {
		t.Fatalf("told %q before anything changed", got)
	}

	members, lead := []string{qa.ID, dev.ID}, dev.ID
	_, touched, err := s.UpdateGroup(g.ID, botstore.GroupPatch{Members: &members, LeadBot: &lead})
	if err != nil {
		t.Fatal(err)
	}
	b.Regrouped(touched)

	got := b.TurnPrefix("t1")
	if !strings.HasPrefix(got, "Your instructions changed since this chat started:") || !strings.Contains(got, "## Your groups") || !strings.Contains(got, "Dev") {
		t.Fatalf("told %q", got)
	}
	if strings.Contains(got, "## Rules for every bot") {
		t.Fatalf("told what didn't change: %q", got)
	}
	if again := b.TurnPrefix("t1"); again != "" {
		t.Fatalf("told twice: %q", again)
	}
	if got := b.TurnPrefix("t2"); got != "" {
		t.Fatalf("a bot outside the group was told %q", got)
	}
	b.Regrouped(nil) // nobody touched: nothing to do, no store read
}
