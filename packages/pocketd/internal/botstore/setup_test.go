package botstore

import (
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func soulOf(t *testing.T, f *fixture, id string) string {
	t.Helper()
	b, err := os.ReadFile(filepath.Join(BotDir(f.state, id), "SOUL.md"))
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

// A bot that finishes its setup gets the soul it wrote, trimmed to end in one newline, and leaves first run;
// every subscriber hears of it once.
func TestABotFinishingItsSetupGetsItsNewSoulAndLeavesFirstRun(t *testing.T) {
	f := newStore(t)
	seo := f.bot(t, Bot{Name: "SEO watcher", FirstRun: true})
	heard := 0
	defer f.s.Subscribe(func() { heard++ })()

	b, err := f.s.FinishSetup(seo.ID, "\n  I watch example.com's search ranking every Monday.\n\n## How I work\n\nReports go to the owner.\n\n")
	if err != nil {
		t.Fatal(err)
	}
	want := "I watch example.com's search ranking every Monday.\n\n## How I work\n\nReports go to the owner.\n"
	if got := soulOf(t, f, seo.ID); got != want {
		t.Fatalf("SOUL.md = %q, want %q", got, want)
	}
	if b.FirstRun {
		t.Fatalf("returned %+v, want first run cleared", b)
	}
	if again, _ := f.s.Bot(seo.ID); again.FirstRun {
		t.Fatalf("stored %+v, want first run cleared", again)
	}
	if heard != 1 {
		t.Fatalf("subscribers heard %d times, want 1", heard)
	}
}

// Setup ends once: a second call, a blank or oversized soul, or a bot that is gone changes nothing.
func TestSetupEndsOnceAndABadSoulOrAMissingBotChangesNothing(t *testing.T) {
	f := newStore(t)
	seo := f.bot(t, Bot{Name: "SEO watcher", FirstRun: true})

	if _, err := f.s.FinishSetup(seo.ID, " \n\t "); err == nil {
		t.Fatal("a blank soul was taken")
	}
	if _, err := f.s.FinishSetup(seo.ID, strings.Repeat("a", MaxSoul+1)); err == nil {
		t.Fatal("a soul over MaxSoul was taken")
	}
	if _, err := f.s.FinishSetup(seo.ID, "bad \xff byte"); err == nil {
		t.Fatal("a soul that isn't UTF-8 was taken")
	}
	if got := soulOf(t, f, seo.ID); got != "soul of SEO watcher" {
		t.Fatalf("a refused soul was written: %q", got)
	}
	if b, _ := f.s.Bot(seo.ID); !b.FirstRun {
		t.Fatal("a refused soul cleared first run")
	}

	if _, err := f.s.FinishSetup(seo.ID, "I watch rankings."); err != nil {
		t.Fatal(err)
	}
	if _, err := f.s.FinishSetup(seo.ID, "I write blog posts."); !errors.Is(err, ErrSetupDone) {
		t.Fatalf("second setup = %v, want ErrSetupDone", err)
	}
	if got := soulOf(t, f, seo.ID); got != "I watch rankings.\n" {
		t.Fatalf("a second setup rewrote the soul: %q", got)
	}
	if _, err := f.s.FinishSetup("bot_gone", "I watch rankings."); !errors.Is(err, ErrUnknown) {
		t.Fatalf("missing bot = %v, want ErrUnknown", err)
	}
}

// The bots made for a Team that existed before bots (migrated, or adopted after a rollback) already ran:
// they start past their first-run setup.
func TestBotsMadeForAnExistingTeamStartPastTheirFirstRunSetup(t *testing.T) {
	f := newStore(t)
	team0181(t, f)
	if _, err := f.db.Exec(`INSERT INTO teams (id, project_id, kind, pm, terminal, created_at, position)
VALUES ('team-b', 'p2', 'software-house', 'agent-2', 'term-2', 4, 1)`); err != nil {
		t.Fatal(err)
	}
	if err := MigrateTeams(f.s, softwareHouse(), 9); err != nil {
		t.Fatal(err)
	}
	for _, g := range []string{"team-a", "team-b"} {
		ms, err := f.s.Members(g)
		if err != nil || len(ms) == 0 {
			t.Fatalf("%s members %v %v", g, ms, err)
		}
		for _, b := range ms {
			if b.FirstRun {
				t.Fatalf("%s: %s starts in first run", g, b.Name)
			}
		}
	}
}
