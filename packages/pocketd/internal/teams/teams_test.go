package teams

import (
	"database/sql"
	"encoding/json"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"reflect"
	"strings"
	"sync"
	"testing"
	"time"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/proto"
	"pocketd/internal/registry"
	"pocketd/internal/statedb/dbtest"
)

type home struct {
	db      *sql.DB
	reg     *registry.Registry
	state   string
	bots    *botstore.Store // the store the last open made
	trashed []string
	p, q    string
}

func newHome(t *testing.T) *home {
	t.Helper()
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	reg, err := registry.Open(db)
	if err != nil {
		t.Fatal(err)
	}
	h := &home{db: db, reg: reg, state: t.TempDir(), p: t.TempDir(), q: t.TempDir()}
	for _, dir := range []string{h.p, h.q} {
		if err := reg.AddProject(dir, nil); err != nil {
			t.Fatal(err)
		}
	}
	return h
}

// house is a Software house template shaped like the shipped one.
func house() botstore.Template {
	m := func(key, name string) botstore.TemplateMember {
		return botstore.TemplateMember{Key: key, Name: name, Access: "full", Soul: []byte("I am the " + key + ".")}
	}
	return botstore.Template{ID: bots.Kind, Name: "Software house", Lead: "pm", Identity: botstore.IdentityApp,
		Notes:   []byte("# Notes\n\nThe PM's memory of this client and project.\n"),
		Members: []botstore.TemplateMember{m("pm", "PM"), m("tech-lead", "Tech Lead"), m("designer", "Designer"), m("qa", "QA"), m("devops", "DevOps")}}
}

func (h *home) open(t *testing.T) *Store {
	t.Helper()
	return h.openWith(t, func(path string) error {
		h.trashed = append(h.trashed, path)
		return os.RemoveAll(path)
	})
}

func (h *home) openWith(t *testing.T, trash func(path string) error) *Store {
	t.Helper()
	h.bots = botstore.Open(h.db, h.state, trash)
	s, err := Open(h.bots, h.reg.Load, h.state, house())
	if err != nil {
		t.Fatal(err)
	}
	return s
}

var at = time.UnixMilli(1_790_000_000_000)

func TestATeamIsMadeInItsProjectWithItsFolderAndListedInOrder(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	if _, err := s.Create("team-b", h.p, at); err != nil {
		t.Fatal(err)
	}
	if _, err := s.Create("team-a", h.q, at); err != nil {
		t.Fatal(err)
	}
	want := []proto.Team{{ID: "team-b", Project: h.p, Kind: "software-house", CreatedAt: at.UnixMilli()}, {ID: "team-a", Project: h.q, Kind: "software-house", CreatedAt: at.UnixMilli()}}
	if got := s.List(); !reflect.DeepEqual(got, want) {
		t.Fatalf("%+v", got)
	}
	if got := h.open(t).List(); !reflect.DeepEqual(got, want) {
		t.Fatalf("after a restart: %+v", got)
	}
	if notes, err := os.ReadFile(filepath.Join(s.Dir("team-b"), "NOTES.md")); err != nil || !strings.HasPrefix(string(notes), "# Notes") {
		t.Fatalf("%q %v", notes, err)
	}
	if st, err := os.Stat(filepath.Join(s.Dir("team-b"), "requests")); err != nil || !st.IsDir() {
		t.Fatal(err)
	}
}

func TestATeamOutsideAProjectOrUnderATakenIdIsRefusedAndSavesNothing(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	if _, err := s.Create("team-a", t.TempDir(), at); !errors.Is(err, registry.ErrUnknownProject) {
		t.Fatal(err)
	}
	if _, err := s.Create("team-a", h.p, at); err != nil {
		t.Fatal(err)
	}
	if _, err := s.Create("team-a", h.q, at); !errors.Is(err, ErrExists) {
		t.Fatal(err)
	}
	if _, err := s.Create("../a", h.q, at); err == nil {
		t.Fatal("made a team whose id leaves the teams folder")
	}
	if got := s.List(); len(got) != 1 || got[0].Project != h.p {
		t.Fatalf("%+v", got)
	}
}

func TestASecondTeamOnAProjectIsRefusedAndTheFirstStays(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	if _, err := s.Create("team-a", h.p, at); err != nil {
		t.Fatal(err)
	}
	if _, err := s.Create("team-b", h.p, at); !errors.Is(err, ErrProjectTaken) {
		t.Fatal(err)
	}
	if _, err := os.Stat(s.Dir("team-b")); !os.IsNotExist(err) {
		t.Fatalf("the refused team left a folder: %v", err)
	}
	if _, err := s.Create("team-c", h.q, at); err != nil {
		t.Fatalf("another project: %v", err)
	}
	want := []proto.Team{{ID: "team-a", Project: h.p, Kind: "software-house", CreatedAt: at.UnixMilli()}, {ID: "team-c", Project: h.q, Kind: "software-house", CreatedAt: at.UnixMilli()}}
	if got := h.open(t).List(); !reflect.DeepEqual(got, want) {
		t.Fatalf("%+v", got)
	}
}

func TestCreatesForOneProjectAtOnceLeaveOneTeam(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	const n = 8
	errs := make([]error, n)
	var wg sync.WaitGroup
	for i := range n {
		wg.Go(func() { _, errs[i] = s.Create("team-"+string(rune('a'+i)), h.p, at) })
	}
	wg.Wait()
	made := 0
	for _, err := range errs {
		switch {
		case err == nil:
			made++
		case !errors.Is(err, ErrProjectTaken):
			t.Fatal(err)
		}
	}
	if got := h.open(t).List(); made != 1 || len(got) != 1 || got[0].Project != h.p {
		t.Fatalf("%d made, %+v", made, got)
	}
}

func TestAResetPMIsTheTeamsNewSessionAndTheFolderStays(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	s.Create("team-a", h.p, at)
	os.WriteFile(filepath.Join(s.Dir("team-a"), "NOTES.md"), []byte("Prefers Go."), 0o600)
	if err := s.SetPM("team-a", "a1", "t1"); err != nil {
		t.Fatal(err)
	}
	if err := s.SetPM("team-a", "a2", "t2"); err != nil {
		t.Fatal(err)
	}
	if got, ok := h.open(t).Get("team-a"); !ok || got.PM != "a2" || got.TerminalID != "t2" {
		t.Fatalf("%+v %v", got, ok)
	}
	if notes, _ := os.ReadFile(filepath.Join(s.Dir("team-a"), "NOTES.md")); string(notes) != "Prefers Go." {
		t.Fatalf("%q", notes)
	}
	if err := s.SetPM("team-x", "a3", "t3"); !errors.Is(err, ErrUnknown) {
		t.Fatal(err)
	}
}

func TestDeletingATeamTrashesItsFolderAndAMadeAgainOneKeepsNoNotes(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	s.Create("team-a", h.p, at)
	ms, err := h.bots.Members("team-a")
	if err != nil {
		t.Fatal(err)
	}
	want := []string{s.Dir("team-a")}
	for _, b := range ms {
		want = append(want, botstore.BotDir(h.state, b.ID))
	}
	if err := s.Delete("team-a"); err != nil {
		t.Fatal(err)
	}
	if len(s.List()) != 0 || len(h.open(t).List()) != 0 {
		t.Fatal("the team stayed")
	}
	if len(want) != 6 || !reflect.DeepEqual(h.trashed, want) {
		t.Fatalf("trashed %v, want %v", h.trashed, want)
	}
	if err := s.Delete("team-a"); !errors.Is(err, ErrUnknown) {
		t.Fatal(err)
	}
}

func TestATeamWhoseFolderCantBeTrashedStays(t *testing.T) {
	h := newHome(t)
	s := h.openWith(t, func(string) error { return errors.New("no Trash") })
	s.Create("team-a", h.p, at)
	if err := s.Delete("team-a"); err == nil {
		t.Fatal("deleted")
	}
	if _, ok := s.Get("team-a"); !ok {
		t.Fatal("the team went")
	}
}

func TestEveryChangeIsPublishedAsTheWholeList(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	msgs, stop := s.Subscribe()
	defer stop()
	s.Create("team-a", h.p, at)
	s.SetPM("team-a", "a1", "t1")
	for _, want := range []string{"", "a1"} {
		var got proto.TeamList
		json.Unmarshal(<-msgs, &got)
		if got.Type != "team.list" || len(got.Teams) != 1 || got.Teams[0].PM != want {
			t.Fatalf("%+v, want pm %q", got, want)
		}
	}
}

func TestRemovingItsProjectDropsTheTeamOnReload(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	s.Create("team-a", h.p, at)
	if err := h.reg.RemoveProject(h.p); err != nil {
		t.Fatal(err)
	}
	if err := s.Reload(); err != nil {
		t.Fatal(err)
	}
	if len(s.List()) != 0 {
		t.Fatalf("%+v", s.List())
	}
	if _, err := os.Stat(s.Dir("team-a")); err != nil {
		t.Fatal("the folder went with the project")
	}
}

func TestATeamIsAGroupFromTheTemplateWithThePMLeading(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	if _, err := s.Create("team-a", h.p, at); err != nil {
		t.Fatal(err)
	}
	g, err := h.bots.Group("team-a")
	if err != nil {
		t.Fatal(err)
	}
	if g.Template != bots.Kind || g.Project != h.reg.Load().Repos[h.p].ID || g.Folder != "teams/team-a" {
		t.Fatalf("%+v", g)
	}
	if ms, err := h.bots.Members("team-a"); err != nil || len(ms) != 5 {
		t.Fatalf("%+v %v", ms, err)
	}
	lead, err := s.Lead("team-a")
	if err != nil || lead.ID != g.LeadBot || lead.TemplateKey != "pm" || lead.Name != "PM" {
		t.Fatalf("%+v %v", lead, err)
	}
	if _, err := s.Lead("team-x"); !errors.Is(err, ErrUnknown) {
		t.Fatal(err)
	}
}

// A Team's bots come with their souls written, and team.create already sends the PM its kickoff: none of them
// starts a first-run setup, so the PM's turns carry no first-run rules.
func TestABotFromTeamCreateStartsPastSetup(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	if _, err := s.Create("team-a", h.p, at); err != nil {
		t.Fatal(err)
	}
	ms, err := h.bots.Members("team-a")
	if err != nil || len(ms) != 5 {
		t.Fatalf("%+v %v", ms, err)
	}
	for _, m := range ms {
		if m.FirstRun {
			t.Errorf("%s starts a first-run setup; a Team's bot starts past it", m.Name)
		}
	}
}

func TestSettingThePMMakesItsChatTheLeadsHomeChat(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	s.Create("team-a", h.p, at)
	if err := s.SetPM("team-a", "a1", "t1"); err != nil {
		t.Fatal(err)
	}
	if lead, err := s.Lead("team-a"); err != nil || lead.Terminal != "t1" {
		t.Fatalf("%+v %v", lead, err)
	}
	if g, err := h.bots.Group("team-a"); err != nil || g.PM != "a1" || g.Terminal != "t1" {
		t.Fatalf("%+v %v", g, err)
	}
}

func TestDeletingATeamDeletesItsBots(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	s.Create("team-a", h.p, at)
	if err := s.Delete("team-a"); err != nil {
		t.Fatal(err)
	}
	if bs, err := h.bots.Bots(); err != nil || len(bs) != 0 {
		t.Fatalf("%+v %v", bs, err)
	}
	if _, err := h.bots.Group("team-a"); !errors.Is(err, botstore.ErrUnknown) {
		t.Fatal(err)
	}
}

func TestAGroupNotFromTheTemplateIsNoTeamAndKeepsItsId(t *testing.T) {
	h := newHome(t)
	s := h.open(t)
	crew := botstore.Group{ID: "team-z", Name: "Crew", Project: h.reg.Load().Repos[h.p].ID}
	if _, err := h.bots.CreateGroup(crew, nil, 1); err != nil {
		t.Fatal(err)
	}
	if got := h.open(t).List(); len(got) != 0 {
		t.Fatalf("%+v", got)
	}
	if _, err := s.Create("team-z", h.q, at); !errors.Is(err, ErrExists) {
		t.Fatal(err)
	}
}

func TestThePMIsAClaudeChatAsThePMInTheMainCheckout(t *testing.T) {
	lead := botstore.Bot{ID: "bot_pm", Name: "PM 2", TemplateKey: "pm"}
	s := PMSpec(proto.Team{ID: "team-a", Project: "/p"}, lead, "")
	want := proto.LaunchSpec{Project: "/p", Checkout: proto.Checkout{Worktree: "/p"}, Provider: "claude", Access: "full", Prompt: Kickoff, Chat: true,
		Bot: &bots.Bot{Role: bots.PM, Team: "team-a", ID: "bot_pm", Name: "PM 2", Kind: botstore.KindChat, Group: "team-a", Approver: botstore.Owner}}
	if !reflect.DeepEqual(s, want) {
		t.Fatalf("%+v", s)
	}
	if PMSpec(proto.Team{ID: "team-a", Project: "/p"}, lead, "edits").Access != "edits" {
		t.Fatal("the client's access was dropped")
	}
}

func TestAScratchIsARepositoryOnMainWithOneCommit(t *testing.T) {
	if _, err := exec.LookPath("git"); err != nil {
		t.Skip("no git")
	}
	root := filepath.Join(t.TempDir(), "sessions")
	dir, err := Scratch(root, "team-a")
	if err != nil {
		t.Fatal(err)
	}
	if dir != filepath.Join(root, "team-a") {
		t.Fatal(dir)
	}
	out, err := exec.Command("git", "-C", dir, "rev-list", "--count", "main").Output()
	if err != nil || strings.TrimSpace(string(out)) != "1" {
		t.Fatalf("%q %v", out, err)
	}
	if _, err := Scratch(root, "team-a"); err == nil {
		t.Fatal("made a second scratch in the same folder")
	}
}
