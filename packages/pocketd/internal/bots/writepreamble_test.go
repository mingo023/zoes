package bots_test

import (
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/statedb"
)

// house is a Software house made from the built-in template on a real pocketd.db in a temp home, its bots by
// template key.
type house struct {
	state string
	store *botstore.Store
	group botstore.Group
	bots  map[string]botstore.Bot
}

func newHouse(t *testing.T) house {
	t.Helper()
	home := t.TempDir()
	db, err := statedb.Open(home)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { db.Close() })
	state := filepath.Join(home, "state")
	s := botstore.Open(db, state, os.RemoveAll)
	tmpl, err := bots.Builtin(bots.SoftwareHouse)
	if err != nil {
		t.Fatal(err)
	}
	g, members, err := s.CreateFromTemplate(tmpl, "team-abc", "", 1)
	if err != nil {
		t.Fatal(err)
	}
	h := house{state: state, store: s, group: g, bots: map[string]botstore.Bot{}}
	for _, m := range members {
		h.bots[m.TemplateKey] = m
	}
	return h
}

// chat is a root chat run of the member with key, started by the owner.
func (h house) chat(t *testing.T, key, sid string) botstore.Run {
	t.Helper()
	r, err := h.store.NewRun(botstore.RunSpec{BotID: h.bots[key].ID, Kind: botstore.KindChat, Approver: botstore.Owner}, sid, 1)
	if err != nil {
		t.Fatal(err)
	}
	return r
}

// write runs WritePreamble for r and returns the path and what the file holds.
func (h house) write(t *testing.T, r botstore.Run) (string, string) {
	t.Helper()
	path, err := bots.WritePreamble(h.state, h.store, r)
	if err != nil {
		t.Fatal(err)
	}
	b, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	return path, string(b)
}

// file is a file in the member's bot folder.
func (h house) file(key, name string) string {
	return filepath.Join(botstore.BotDir(h.state, h.bots[key].ID), name)
}

// opening is the first line of the member's SOUL.md as its folder holds it now.
func (h house) opening(t *testing.T, key string) string {
	t.Helper()
	b, err := os.ReadFile(h.file(key, "SOUL.md"))
	if err != nil {
		t.Fatal(err)
	}
	line, _, _ := strings.Cut(strings.TrimSpace(string(b)), "\n")
	return line
}

func wants(t *testing.T, p string, want ...string) {
	t.Helper()
	for _, w := range want {
		if !strings.Contains(p, w) {
			t.Errorf("preamble lacks %q:\n%s", w, p)
		}
	}
}

func bans(t *testing.T, p string, banned ...string) {
	t.Helper()
	for _, b := range banned {
		if strings.Contains(p, b) {
			t.Errorf("preamble has %q:\n%s", b, p)
		}
	}
}

// A member's chat run gets its preamble under state/bot-runs/<run>/, 0600, with the roster (the opening of each
// other member's soul beside its name), the group's absolute folder, its own folder, its soul and its MEMORY.md as
// quoted notes; no lead or worker rules.
func TestAMembersPreambleIsWrittenOutsideItsFolderFromItsSoulNotesAndGroups(t *testing.T) {
	h := newHouse(t)
	if err := os.WriteFile(h.file("qa", "MEMORY.md"), []byte("Prefers Playwright.\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	r := h.chat(t, "qa", "6f1c2e7a-0000-4000-8000-000000000001")
	path, p := h.write(t, r)
	if want := filepath.Join(h.state, "bot-runs", r.ID, "preamble.md"); path != want {
		t.Fatalf("path %q, want %q", path, want)
	}
	st, err := os.Stat(path)
	if err != nil {
		t.Fatal(err)
	}
	if st.Mode().Perm() != 0o600 {
		t.Errorf("preamble mode %v, want 0600", st.Mode().Perm())
	}
	folder := botstore.GroupDir(h.state, h.group)
	if !filepath.IsAbs(folder) {
		t.Fatalf("group folder %q is not absolute", folder)
	}
	wants(t, p, "- PM (lead): their SOUL.md opens \""+h.opening(t, "pm")+"\"\n", "- QA (you)\n",
		h.opening(t, "qa"), "> Prefers Playwright.", "Folder: "+folder, botstore.BotDir(h.state, h.bots["qa"].ID))
	bans(t, p, "## Rules for a lead", "## Rules for a worker")
}

// The lead's run is told the lead rules, and sees the other members' soul openings.
func TestTheLeadsWrittenPreambleHoldsTheLeadRules(t *testing.T) {
	h := newHouse(t)
	_, p := h.write(t, h.chat(t, "pm", "6f1c2e7a-0000-4000-8000-000000000002"))
	wants(t, p, "## Rules for a lead", "- PM (lead, you)\n",
		"- Tech Lead: their SOUL.md opens \""+h.opening(t, "tech-lead")+"\"\n")
}

// Each call renders again from the folder, so an edited SOUL.md shows at the next launch or resume, and the
// rename leaves no temp file beside preamble.md.
func TestThePreambleIsRewrittenAtEveryStart(t *testing.T) {
	h := newHouse(t)
	r := h.chat(t, "qa", "6f1c2e7a-0000-4000-8000-000000000003")
	old := h.opening(t, "qa")
	h.write(t, r)
	if err := os.WriteFile(h.file("qa", "SOUL.md"), []byte("You are a QA who only tests on Safari.\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	path, p := h.write(t, r)
	wants(t, p, "You are a QA who only tests on Safari.")
	bans(t, p, old)
	entries, err := os.ReadDir(filepath.Dir(path))
	if err != nil || len(entries) != 1 {
		t.Fatalf("run folder holds %v (%v), want preamble.md only", entries, err)
	}
}

// A worker's run is its bot's: it gets the worker rules, that bot's soul and the group folders, but no roster and
// no notes.
func TestAWorkersWrittenPreambleHasItsBotsSoulButNoRoster(t *testing.T) {
	h := newHouse(t)
	chat := h.chat(t, "tech-lead", "6f1c2e7a-0000-4000-8000-000000000004")
	w, err := h.store.NewRun(botstore.RunSpec{BotID: chat.BotID, Kind: botstore.KindWorker, Parent: chat.ID}, "6f1c2e7a-0000-4000-8000-000000000005", 2)
	if err != nil {
		t.Fatal(err)
	}
	_, p := h.write(t, w)
	wants(t, p, "## Rules for a worker", h.opening(t, "tech-lead"), botstore.GroupDir(h.state, h.group))
	bans(t, p, "## Your groups", "## Your notes")
}

// A run of a bot the store doesn't know, or with an id that isn't one folder name, is refused before anything is
// written: no run folder, nothing outside bot-runs/.
func TestARunOfAnUnknownBotOrABadIDWritesNothing(t *testing.T) {
	h := newHouse(t)
	qa := h.bots["qa"].ID
	for _, r := range []botstore.Run{
		{ID: "run_x", BotID: "bot_missing", Kind: botstore.KindChat},
		{ID: "../escape", BotID: qa, Kind: botstore.KindChat},
		{ID: "a/b", BotID: qa, Kind: botstore.KindChat},
		{ID: "..", BotID: qa, Kind: botstore.KindChat},
		{ID: "", BotID: qa, Kind: botstore.KindChat},
	} {
		if path, err := bots.WritePreamble(h.state, h.store, r); err == nil {
			t.Errorf("run %q of %q wrote %s", r.ID, r.BotID, path)
		}
	}
	for _, p := range []string{
		filepath.Join(h.state, "bot-runs", "run_x"),
		filepath.Join(h.state, "escape"),
		filepath.Join(h.state, "bot-runs", "a"),
		filepath.Join(h.state, "preamble.md"),
	} {
		if _, err := os.Stat(p); !errors.Is(err, fs.ErrNotExist) {
			t.Errorf("%s: %v, want it absent", p, err)
		}
	}
}

// The roster prints each member's Summaries entry beside its name, and none beside the bot itself, whose whole
// soul comes later.
func TestTheRosterShowsTheFirstLineOfEachOtherMembersSoul(t *testing.T) {
	pm := botstore.Bot{ID: "bot_pm", Name: "PM"}
	qa := botstore.Bot{ID: "bot_qa", Name: "QA"}
	g := botstore.Group{ID: "team-abc", Name: "Software house", LeadBot: pm.ID, Folder: "/s/state/teams/team-abc"}
	p := bots.Preamble(bots.PreambleInput{
		Bot: qa,
		Run: botstore.Run{ID: "run_x", BotID: qa.ID, Kind: botstore.KindChat},
		Groups: []bots.Roster{{Group: g, Members: []botstore.Bot{pm, qa},
			Summaries: map[string]string{pm.ID: "You are the PM.", qa.ID: "You are the QA."}}},
	})
	wants(t, p, "- PM (lead): their SOUL.md opens \"You are the PM.\"\n", "- QA (you)\n")
	bans(t, p, "You are the QA.")
}
