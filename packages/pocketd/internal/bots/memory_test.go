package bots

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"testing"

	"pocketd/internal/proto"
)

func scoutOf(t *testing.T) (*Bots, string) {
	t.Helper()
	b := newWorld(t).open(t)
	x := create(t, b, proto.NewBot{Name: "Scout"})
	chat(b, x.ID, "a1", false)
	chat(b, x.ID, "a2", true)
	return b, x.ID
}

func read(t *testing.T, b *Bots, bot, name string) string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(b.Dir(bot), name))
	if err != nil {
		t.Fatal(err)
	}
	return string(raw)
}

func (r Remember) by(t *testing.T, b *Bots, session string) {
	t.Helper()
	if err := b.Remember(session, r); err != nil {
		t.Fatalf("%+v: %v", r, err)
	}
}

func TestTheUserAndTheBotChangeTheSameMemory(t *testing.T) {
	b, bot := scoutOf(t)
	write(t, b, bot, memoryFile, "# About\nby hand\n")
	if err := b.SetLine(bot, "", " Ship  on\nFridays "); err != nil {
		t.Fatal(err)
	}
	Remember{Action: "add", Text: "Tests run with make"}.by(t, b, "a2")
	Remember{Action: "add", Text: "Tests run with make"}.by(t, b, "a1")
	if got := read(t, b, bot, memoryFile); got != "# About\nby hand\n- Ship on Fridays\n- Tests run with make\n" {
		t.Fatalf("%q", got)
	}
	_, lines, err := b.Memory(bot)
	if err != nil || len(lines) != 4 || lines[1].By != "" || lines[2].By != "user" || lines[3].By != "bot" || lines[3].AgentID != "a2" || lines[3].At == 0 {
		t.Fatalf("%+v %v", lines, err)
	}
	Remember{Action: "replace", Old: "Fridays", Text: "Ship on Mondays"}.by(t, b, "a1")
	Remember{Action: "remove", Old: "by hand"}.by(t, b, "a1")
	if got := read(t, b, bot, memoryFile); got != "# About\n- Ship on Mondays\n- Tests run with make\n" {
		t.Fatalf("%q", got)
	}
	if err := b.Remember("a1", Remember{Action: "remove", Old: "s"}); err == nil || !strings.Contains(err.Error(), "Ship on Mondays") {
		t.Fatalf("words two lines have: %v", err)
	}
	if err := b.Remember("a9", Remember{Action: "add", Text: "x"}); !errors.Is(err, ErrUnknown) {
		t.Fatalf("a session of no bot: %v", err)
	}
	if err := b.SetLine(bot, "gone", "x"); !errors.Is(err, ErrLine) {
		t.Fatal(err)
	}
}

func TestEachChangeOfTheMemoryCanBeUndone(t *testing.T) {
	b, bot := scoutOf(t)
	Remember{Action: "add", Text: "one"}.by(t, b, "a1")
	Remember{Action: "add", Text: "two"}.by(t, b, "a1")
	Remember{Action: "replace", Old: "one", Text: "three"}.by(t, b, "a1")
	Remember{Action: "remove", Old: "two"}.by(t, b, "a1")
	undo := func(line, want string) {
		t.Helper()
		if err := b.Undo(bot, lineID(line)); err != nil {
			t.Fatal(err)
		}
		if got := read(t, b, bot, memoryFile); got != want {
			t.Fatalf("%q, want %q", got, want)
		}
	}
	undo("two", "- three\n- two\n")
	undo("three", "- one\n- two\n")
	undo("one", "- two\n")
	if err := b.Undo(bot, lineID("one")); !errors.Is(err, ErrNoUndo) {
		t.Fatal(err)
	}
}

func TestSessionsThatRememberAtOnceLoseNothing(t *testing.T) {
	b, bot := scoutOf(t)
	var all sync.WaitGroup
	for i := range 40 {
		all.Go(func() {
			if err := b.Remember([]string{"a1", "a2"}[i%2], Remember{Action: "add", Text: fmt.Sprintf("fact %d", i)}); err != nil {
				t.Error(err)
			}
		})
	}
	all.Wait()
	if lines, _ := b.lines(bot); len(lines) != 40 {
		t.Fatalf("%d lines: %q", len(lines), lines)
	}
}

func TestATopicNoteStaysInItsFolder(t *testing.T) {
	b, bot := scoutOf(t)
	Remember{Action: "note", Topic: "Release.md", Text: "long"}.by(t, b, "a1")
	if got := read(t, b, bot, "memory/release.md"); got != "long\n" {
		t.Fatalf("%q", got)
	}
	for _, topic := range []string{"../SOUL", "a/b", "", ".."} {
		if err := b.Remember("a1", Remember{Action: "note", Topic: topic, Text: "x"}); !errors.Is(err, ErrTopic) {
			t.Errorf("%q: %v", topic, err)
		}
	}
}

func TestAFullMemoryTakesNoMoreButCanShrink(t *testing.T) {
	b, bot := scoutOf(t)
	line := strings.Repeat("x", 500)
	write(t, b, bot, memoryFile, strings.Repeat("- "+line+"\n", maxPart/502))
	if err := b.SetLine(bot, "", strings.Repeat("y", 900)); !errors.Is(err, ErrFull) {
		t.Fatal(err)
	}
	if err := b.SetLine(bot, lineID(line), "short"); err != nil {
		t.Fatal(err)
	}
}

func TestASessionIsNotedOnceWhatChangedSinceItWasTold(t *testing.T) {
	b, bot := scoutOf(t)
	var asked []string
	b.Peers = func(agents []string) []Peer {
		asked = agents
		var out []Peer
		for _, a := range agents {
			out = append(out, Peer{Agent: a, State: "working", Branch: "fix-login", Files: []string{"a.go"}, Reply: "Looking\ninto it"})
		}
		return out
	}
	b.RenameThread(bot, "ta2", "Fix login")
	note := func(agent string) string { return noted(b, agent) }
	if got := note("a1"); !strings.Contains(got, "You are Scout.") || !strings.Contains(got, `> "Fix login" (thread ta2), working, branch fix-login, editing a.go. Last said: "Looking into it"`) {
		t.Fatalf("%q", got)
	}
	if !slices.Equal(asked, []string{"a2"}) {
		t.Fatalf("%q", asked)
	}
	if got := note("a1"); got != "" {
		t.Fatalf("told twice: %q", got)
	}
	if got := note("a2"); strings.Contains(got, "Fix login") {
		t.Fatalf("a thread is told of itself: %q", got)
	}

	Remember{Action: "add", Text: "Ship on Fridays"}.by(t, b, "a2")
	b.SetSoul(bot, "Be brief")
	name := "Rover"
	b.Update(bot, proto.BotEdit{Name: &name})
	unsent, _ := b.Note("a1")
	got := note("a1")
	for _, want := range []string{"Added to your memory:\n> Ship on Fridays", "It now says:\n> Be brief", "you are Rover now"} {
		if !strings.Contains(got, want) || !strings.Contains(unsent, want) {
			t.Errorf("no %q in %q, nor in %q", want, got, unsent)
		}
	}
	if note("a1") != "" {
		t.Fatal("told twice")
	}

	b.Forgot("a1")
	if again := note("a1"); !strings.Contains(again, "You are Rover.") || !strings.Contains(again, "> Be brief") || !strings.Contains(again, "> - Ship on Fridays") || !strings.Contains(again, "Fix login") {
		t.Fatalf("not told again what a compaction took: %q", again)
	}
	b.SetDone(bot, "ta2", true)
	if got := note("a1"); !strings.Contains(got, "None of your other threads is open now.") {
		t.Fatalf("%q", got)
	}
	if text, _ := b.Note("a9"); text != "" {
		t.Fatalf("a session of no bot is told %q", text)
	}
}

func TestAChangedMemoryIsAnnouncedToSubscribers(t *testing.T) {
	b, bot := scoutOf(t)
	msgs, stop := b.Subscribe()
	defer stop()
	Remember{Action: "add", Text: "one"}.by(t, b, "a1")
	if got := string(<-msgs); got != `{"type":"bots.memory.changed","botId":"`+bot+`"}` {
		t.Fatal(got)
	}
}

func TestASessionToldBeforeItsInstructionsLostItsSoulIsToldAll(t *testing.T) {
	b, bot := scoutOf(t)
	b.db.Exec(`INSERT INTO zoes_bot_given (session, bot_id, given) VALUES ('a1', ?, '{"start":{"name":"Scout"},"now":{"name":"Scout"}}')`, bot)
	if got := noted(b, "a1"); !strings.Contains(got, "You are Scout.") {
		t.Fatalf("%q", got)
	}
}
