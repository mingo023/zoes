package launch

import (
	"strings"
	"testing"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/orch"
)

// The owner's turns in a bot's home chat start with the first-run rules until the bot ends its setup; its workers
// never hear them, and a bot past setup never does.
func TestABotsHomeChatHearsTheFirstRunRulesOnTheOwnersTurnsUntilItsSetupIsDone(t *testing.T) {
	b, s := storeBots(t)
	seo := mustBot(t, s, botstore.Bot{Name: "SEO watcher", Access: "auto", FirstRun: true})
	_, chat := launched(t, b, s, &bots.Bot{ID: seo.ID, Kind: botstore.KindChat}, "auto")
	if err := s.Bind(chat.ID, "t1", "a1"); err != nil {
		t.Fatal(err)
	}
	_, worker := launched(t, b, s, &bots.Bot{ID: seo.ID, Kind: botstore.KindWorker, Parent: chat.ID}, "auto")
	if err := s.Bind(worker.ID, "t2", "a2"); err != nil {
		t.Fatal(err)
	}

	rules := bots.FirstRunRules()
	for turn := 1; turn <= 2; turn++ {
		if got := b.TurnPrefix("t1"); got != rules {
			t.Fatalf("turn %d of the home chat was told %q, want the first-run rules", turn, got)
		}
	}
	if got := b.TurnPrefix("t2"); got != "" {
		t.Fatalf("a worker was told %q", got)
	}
	if _, err := s.FinishSetup(seo.ID, "I watch example.com's ranking."); err != nil {
		t.Fatal(err)
	}
	if got := b.TurnPrefix("t1"); got != "" {
		t.Fatalf("after setup the home chat was told %q", got)
	}

	qa := mustBot(t, s, botstore.Bot{Name: "QA", Access: "auto"})
	_, run := launched(t, b, s, &bots.Bot{ID: qa.ID, Kind: botstore.KindChat}, "auto")
	if err := s.Bind(run.ID, "t3", "a3"); err != nil {
		t.Fatal(err)
	}
	if got := b.TurnPrefix("t3"); got != "" {
		t.Fatalf("a bot past setup was told %q", got)
	}
}

// The first-run rules name the tool that ends setup and the skill that says how, and are no preamble section.
func TestTheFirstRunRulesNameTheirSkillAndTheToolThatEndsThem(t *testing.T) {
	r := bots.FirstRunRules()
	for _, want := range []string{"## First-run setup", "`software-house:bot-setup`", "`bot_setup_done`", "`propose_skill`", "`schedule_task`"} {
		if !strings.Contains(r, want) {
			t.Errorf("first-run rules lack %s", want)
		}
	}
	if n := len(strings.Fields(r)); n > 320 {
		t.Errorf("first-run rules are %d words; every turn in setup carries them, keep them under 320", n)
	}
}

// A turn in setup that also follows a change in the bot's instructions hears the change first, then the rules.
func TestAChangeNoteComesBeforeTheFirstRunRules(t *testing.T) {
	b, s := storeBots(t)
	seo := mustBot(t, s, botstore.Bot{Name: "SEO watcher", Access: "auto", FirstRun: true})
	_, chat := launched(t, b, s, &bots.Bot{ID: seo.ID, Kind: botstore.KindChat}, "auto")
	if err := s.Bind(chat.ID, "t1", "a1"); err != nil {
		t.Fatal(err)
	}
	if err := writeAtomic(changedPath(b.State, chat.ID), "Your instructions changed since this chat started: X"); err != nil {
		t.Fatal(err)
	}
	want := "Your instructions changed since this chat started: X\n\n" + bots.FirstRunRules()
	if got := b.TurnPrefix("t1"); got != want {
		t.Fatalf("told %q, want %q", got, want)
	}
	if got := b.TurnPrefix("t1"); got != bots.FirstRunRules() {
		t.Fatalf("the change note came twice: %q", got)
	}
}

// homeInSetup is a bot in its first-run setup with its home chat bound to terminal t1.
func homeInSetup(t *testing.T) (Bots, botstore.Bot) {
	t.Helper()
	b, s := storeBots(t)
	seo := mustBot(t, s, botstore.Bot{Name: "SEO watcher", Access: "auto", FirstRun: true})
	_, chat := launched(t, b, s, &bots.Bot{ID: seo.ID, Kind: botstore.KindChat}, "auto")
	if err := s.Bind(chat.ID, "t1", "a1"); err != nil {
		t.Fatal(err)
	}
	return b, seo
}

// A bot that never calls bot_setup_done hears the first-run rules on its first three owner turns, then never again.
func TestTheFirstRunRulesStopAfterThreeOwnerTurnsWithoutBotSetupDone(t *testing.T) {
	b, _ := homeInSetup(t)
	for turn := 1; turn <= 3; turn++ {
		if got := b.TurnPrefix("t1"); got != bots.FirstRunRules() {
			t.Fatalf("owner turn %d was told %q, want the first-run rules", turn, got)
		}
	}
	for turn := 4; turn <= 6; turn++ {
		if got := b.TurnPrefix("t1"); got != "" {
			t.Fatalf("owner turn %d was told %q, want nothing", turn, got)
		}
	}
}

// A hand-off, a wake or a question that lands in the home chat of a bot in setup carries no first-run rules, and
// takes none of the owner's three turns.
func TestAHandOffTurnHearsNoFirstRunRulesAndTakesNoneOfTheOwnersTurns(t *testing.T) {
	b, _ := homeInSetup(t)
	for _, origin := range []string{"handoff", orch.OriginWake, orch.OriginQuestion, orch.OriginContext} {
		if got := b.TurnPrefixFor("t1", origin); got != "" {
			t.Fatalf("a %s turn was told %q", origin, got)
		}
	}
	for turn := 1; turn <= 3; turn++ {
		if got := b.TurnPrefixFor("t1", orch.OriginUser); got != bots.FirstRunRules() {
			t.Fatalf("owner turn %d after the hand-offs was told %q", turn, got)
		}
	}
}

// bot_setup_done ends the rules before the three owner turns are up.
func TestBotSetupDoneEndsTheFirstRunRulesBeforeTheThirdOwnerTurn(t *testing.T) {
	b, seo := homeInSetup(t)
	if got := b.TurnPrefix("t1"); got != bots.FirstRunRules() {
		t.Fatalf("first owner turn was told %q", got)
	}
	if _, err := b.Store.FinishSetup(seo.ID, "I watch example.com's ranking."); err != nil {
		t.Fatal(err)
	}
	if got := b.TurnPrefix("t1"); got != "" {
		t.Fatalf("after bot_setup_done the owner's turn was told %q", got)
	}
}
