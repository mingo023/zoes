package launch

import (
	"strings"
	"testing"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
)

// A bot's home chat starts every turn with the first-run rules until the bot ends its setup; its workers never
// hear them, and a bot past setup never does.
func TestABotsHomeChatHearsTheFirstRunRulesOnEachTurnUntilItsSetupIsDone(t *testing.T) {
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
	for _, want := range []string{"## First-run setup", "`software-house:bot-setup`", "`bot_setup_done`", "`propose_skill`", "`propose_group`", "`schedule_task`"} {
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
