package botstore

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"slices"
	"sync"
	"testing"
)

const day = int64(24 * 60 * 60 * 1000)

func seoDraft() BotDraft {
	return BotDraft{Name: "SEO", Soul: "You audit the site.",
		Skills: []SkillDraft{{Name: "audit-checklist", Body: "# Audit\n"}}, Connectors: []string{"Search Console"}}
}

// A proposed bot is an open draft for fourteen days, with the proposer's reason; nothing else exists until it is accepted.
func TestAProposedBotIsAnOpenDraftForFourteenDaysAndMakesNoBot(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "Marketing lead"})
	d, err := f.s.ProposeBot(lead.ID, seoDraft(), "Search traffic needs an owner", 1000)
	if err != nil {
		t.Fatal(err)
	}
	if d.Kind != DraftBot || d.Status != DraftOpen || d.Proposer != lead.ID || d.Why != "Search traffic needs an owner" || d.ExpiresAt != 1000+14*day {
		t.Fatalf("draft = %+v", d)
	}
	ds, err := f.s.Drafts(2000)
	if err != nil || len(ds) != 1 || ds[0].ID != d.ID || ds[0].Status != DraftOpen || ds[0].Why != d.Why {
		t.Fatalf("drafts = %+v, %v", ds, err)
	}
	got, err := ds[0].Bot()
	if err != nil || got.Name != "SEO" || got.Skills[0].Name != "audit-checklist" || got.Connectors[0] != "Search Console" {
		t.Fatalf("body = %+v, %v", got, err)
	}
	if bs, _ := f.s.Bots(); len(bs) != 1 {
		t.Fatalf("bots = %v, want only the proposer", names(bs))
	}
}

// A bot draft is refused without a name or a soul, with a skill name that leaves its folder, or with two skills of one name.
func TestABotDraftNeedsANameASoulAndSkillNamesThatStayInTheirFolder(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "Lead"})
	for name, d := range map[string]BotDraft{
		"no name":         {Soul: "x"},
		"no soul":         {Name: "SEO"},
		"skill escapes":   {Name: "SEO", Soul: "x", Skills: []SkillDraft{{Name: "../evil", Body: "x"}}},
		"skill twice":     {Name: "SEO", Soul: "x", Skills: []SkillDraft{{Name: "a", Body: "x"}, {Name: "a", Body: "y"}}},
		"empty connector": {Name: "SEO", Soul: "x", Connectors: []string{" "}},
	} {
		if _, err := f.s.ProposeBot(lead.ID, d, "why", 1); err == nil {
			t.Errorf("%s: proposed", name)
		}
	}
	if ds, _ := f.s.Drafts(1); len(ds) != 0 {
		t.Fatalf("drafts = %+v, want none", ds)
	}
}

// A group draft needs two members with distinct keys, each an existing bot or a new one, and a lead (a member's key)
// among them.
func TestAGroupDraftNeedsTwoMembersThatExistAndALeadAmongThem(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "PM"})
	seo := seoDraft()
	ok := GroupDraft{Name: "Marketing", Lead: "pm", Members: []DraftMember{{Key: "pm", BotID: lead.ID}, {Key: "seo", Bot: &seo}}}
	if _, err := f.s.ProposeGroup(lead.ID, ok, "why", 1); err != nil {
		t.Fatal(err)
	}
	for name, g := range map[string]GroupDraft{
		"one member":     {Name: "G", Lead: "pm", Members: []DraftMember{{Key: "pm", BotID: lead.ID}}},
		"unknown bot":    {Name: "G", Lead: "pm", Members: []DraftMember{{Key: "pm", BotID: lead.ID}, {Key: "x", BotID: "bot_gone"}}},
		"lead not in it": {Name: "G", Lead: "qa", Members: []DraftMember{{Key: "pm", BotID: lead.ID}, {Key: "seo", Bot: &seo}}},
		"lead by name":   {Name: "G", Lead: "PM", Members: []DraftMember{{Key: "pm", BotID: lead.ID}, {Key: "seo", Bot: &seo}}},
		"both kinds":     {Name: "G", Lead: "pm", Members: []DraftMember{{Key: "pm", BotID: lead.ID, Bot: &seo}, {Key: "seo", Bot: &seo}}},
		"one key twice":  {Name: "G", Members: []DraftMember{{Key: "pm", BotID: lead.ID}, {Key: "pm", Bot: &seo}}},
		"no name":        {Lead: "pm", Members: []DraftMember{{Key: "pm", BotID: lead.ID}, {Key: "seo", Bot: &seo}}},
	} {
		if _, err := f.s.ProposeGroup(lead.ID, g, "why", 1); err == nil {
			t.Errorf("%s: proposed", name)
		}
	}
}

// Propose is the one way in: a skill draft is stored as its proposer sent it (slice D checks skills), and a kind
// that is none of bot, group or skill is refused.
func TestProposeStoresASkillDraftAndRefusesAKindThatIsNone(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "Lead"})
	d, err := f.s.Propose(lead.ID, DraftSkill, json.RawMessage(`{"name":"weekly-report","body":"List the pages that fell."}`), "asked twice", 1)
	if err != nil || d.Kind != DraftSkill || d.Why != "asked twice" || d.Proposer != lead.ID {
		t.Fatalf("skill draft = %+v, %v", d, err)
	}
	if _, err := f.s.Propose(lead.ID, "team", json.RawMessage(`{}`), "x", 1); err == nil {
		t.Fatal("a team draft was proposed")
	}
	if ds, _ := f.s.Drafts(2); len(ds) != 1 || string(ds[0].Body) != `{"name":"weekly-report","body":"List the pages that fell."}` {
		t.Fatalf("drafts = %+v", ds)
	}
}

// A dismissed draft is closed: dismissing it again is refused as gone.
func TestADismissedDraftIsClosedAndCannotBeDismissedAgain(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "Lead"})
	d, _ := f.s.ProposeBot(lead.ID, seoDraft(), "why", 1)
	if err := f.s.DismissDraft(d.ID, 2); err != nil {
		t.Fatal(err)
	}
	if err := f.s.DismissDraft(d.ID, 3); !errors.Is(err, ErrDraftGone) {
		t.Fatalf("second dismiss = %v, want ErrDraftGone", err)
	}
	if err := f.s.DismissDraft("drf_unknown", 3); !errors.Is(err, ErrDraftGone) {
		t.Fatalf("unknown draft = %v, want ErrDraftGone", err)
	}
	if ds, _ := f.s.Drafts(4); ds[0].Status != DraftDismissed || ds[0].ClosedAt != 2 {
		t.Fatalf("draft = %+v, want dismissed at 2", ds[0])
	}
}

// An open draft is expired from its fourteenth day: it lists as expired, can't be dismissed, and ExpireDrafts writes
// that down once, telling subscribers only when something changed.
func TestAnOpenDraftExpiresAfterFourteenDays(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "Lead"})
	d, _ := f.s.ProposeBot(lead.ID, seoDraft(), "why", 0)
	heard := 0
	f.s.Subscribe(func() { heard++ })
	if n, err := f.s.ExpireDrafts(14*day - 1); err != nil || n != 0 || heard != 0 {
		t.Fatalf("a day early: expired %d, %v, heard %d", n, err, heard)
	}
	if ds, _ := f.s.Drafts(14 * day); ds[0].Status != DraftExpired {
		t.Fatalf("status on day 14 = %s, want expired", ds[0].Status)
	}
	if err := f.s.DismissDraft(d.ID, 14*day); !errors.Is(err, ErrDraftGone) {
		t.Fatalf("dismissing an expired draft = %v, want ErrDraftGone", err)
	}
	if n, err := f.s.ExpireDrafts(14 * day); err != nil || n != 1 || heard != 1 {
		t.Fatalf("on day 14: expired %d, %v, heard %d", n, err, heard)
	}
	if ds, _ := f.s.Drafts(29 * day); len(ds) != 0 {
		t.Fatalf("drafts after four weeks = %+v, want none listed", ds)
	}
}

func newMember(key, name string) DraftMember {
	return DraftMember{Key: key, Bot: &BotDraft{Name: name, Soul: "You are " + name + "."}}
}

// groupEdits is g as draft.accept's edits: a DraftBody holding the group.
func groupEdits(t *testing.T, g GroupDraft) json.RawMessage {
	t.Helper()
	raw, err := json.Marshal(map[string]any{"group": g})
	if err != nil {
		t.Fatal(err)
	}
	return raw
}

func dirs(t *testing.T, path string) []string {
	t.Helper()
	es, err := os.ReadDir(path)
	if err != nil && !os.IsNotExist(err) {
		t.Fatal(err)
	}
	var out []string
	for _, e := range es {
		out = append(out, e.Name())
	}
	return out
}

// Accepting a bot draft with the owner's edits makes that bot once: its folder with the soul, each skill written
// and approved by hash, first-run set; the draft is accepted and names it, and a second accept is refused.
func TestAcceptingABotDraftMakesTheBotWithItsApprovedSkillsOnce(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "Marketing lead"})
	d, _ := f.s.ProposeBot(lead.ID, seoDraft(), "why", 1)
	edits := json.RawMessage(`{"bot":{"name":"SEO watcher","soul":"You audit the site.","skills":[{"name":"audit-checklist","body":"# Audit\n"}],"connectors":[]}}`)
	res, err := f.s.AcceptDraft(d.ID, edits, 2)
	if err != nil {
		t.Fatal(err)
	}
	if len(res.BotIDs) != 1 || res.GroupID != "" {
		t.Fatalf("result = %+v", res)
	}
	b, err := f.s.Bot(res.BotIDs[0])
	if err != nil || b.Name != "SEO watcher" || b.Project != "" || !b.FirstRun || b.Access != "ask" {
		t.Fatalf("bot = %+v, %v", b, err)
	}
	soul, _ := os.ReadFile(filepath.Join(BotDir(f.state, b.ID), "SOUL.md"))
	skill, _ := os.ReadFile(filepath.Join(SkillsDir(f.state, b.ID), "audit-checklist", "SKILL.md"))
	if string(soul) != "You audit the site." || string(skill) != "# Audit\n" {
		t.Fatalf("SOUL.md = %q, SKILL.md = %q", soul, skill)
	}
	var sha string
	if err := f.db.QueryRow(`SELECT sha256 FROM bot_skills WHERE bot_id = ? AND name = 'audit-checklist'`, b.ID).Scan(&sha); err != nil {
		t.Fatal(err)
	}
	if sum := sha256.Sum256(skill); sha != hex.EncodeToString(sum[:]) {
		t.Fatalf("approved hash %s isn't SKILL.md's", sha)
	}
	ds, _ := f.s.Drafts(3)
	if ds[0].Status != DraftAccepted || ds[0].Result.BotIDs[0] != b.ID || ds[0].ClosedAt != 2 {
		t.Fatalf("draft = %+v", ds[0])
	}
	if got, _ := ds[0].Bot(); got.Name != "SEO watcher" {
		t.Fatalf("accepted body = %+v, want the owner's edits", got)
	}
	if _, err := f.s.AcceptDraft(d.ID, nil, 3); !errors.Is(err, ErrDraftGone) {
		t.Fatalf("second accept = %v, want ErrDraftGone", err)
	}
	if bs, _ := f.s.Bots(); len(bs) != 2 {
		t.Fatalf("bots = %v, want the lead and SEO watcher", names(bs))
	}
}

// Edits of another kind than the draft are refused, and the draft stays open.
func TestEditsOfAnotherKindAreRefusedAndTheDraftStaysOpen(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "Lead"})
	d, _ := f.s.ProposeBot(lead.ID, seoDraft(), "why", 1)
	if _, err := f.s.AcceptDraft(d.ID, json.RawMessage(`{"skill":{"name":"seo","body":"x"}}`), 2); err == nil {
		t.Fatal("a bot draft was accepted with skill edits")
	}
	if ds, _ := f.s.Drafts(2); ds[0].Status != DraftOpen {
		t.Fatalf("status = %s, want open", ds[0].Status)
	}
}

// Accepting a group draft with one member removed makes the group, the kept new bots and the lead, once.
func TestAcceptingAGroupDraftWithAMemberRemovedMakesTheGroupTheKeptBotsAndTheLead(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "Marketing lead"})
	d, err := f.s.ProposeGroup(lead.ID, GroupDraft{Name: "Marketing", Lead: "lead",
		Members: []DraftMember{{Key: "lead", BotID: lead.ID}, newMember("seo", "SEO"), newMember("content", "Content"), newMember("social", "Social")}}, "why", 1)
	if err != nil {
		t.Fatal(err)
	}
	g, _ := d.Group()
	g.Members = g.Members[:3] // the owner drops Social
	res, err := f.s.AcceptDraft(d.ID, groupEdits(t, g), 2)
	if err != nil {
		t.Fatal(err)
	}
	group, err := f.s.Group(res.GroupID)
	if err != nil || group.Name != "Marketing" || group.LeadBot != lead.ID || group.GitHubIdentity != IdentityApp {
		t.Fatalf("group = %+v, %v", group, err)
	}
	ms, _ := f.s.Members(group.ID)
	if got := names(ms); !slices.Equal(got, []string{"Marketing lead", "SEO", "Content"}) {
		t.Fatalf("members = %v", got)
	}
	if bs, _ := f.s.Bots(); len(bs) != 3 || len(res.BotIDs) != 2 {
		t.Fatalf("bots = %v, made %v; want Social never made", names(bs), res.BotIDs)
	}
	if _, err := os.Stat(filepath.Join(GroupDir(f.state, group), "NOTES.md")); err != nil {
		t.Fatalf("group folder: %v", err)
	}
}

// Two clients accepting one draft at once: one makes the group and its bots, every other is refused as gone.
func TestTwoClientsAcceptingOneDraftAtOnceMakeEachBotOnce(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "PM"})
	d, _ := f.s.ProposeGroup(lead.ID, GroupDraft{Name: "Delivery", Lead: "pm",
		Members: []DraftMember{{Key: "pm", BotID: lead.ID}, newMember("tl", "Tech Lead"), newMember("qa", "QA")}}, "why", 1)
	const clients = 8
	errs := make([]error, clients)
	var start, done sync.WaitGroup
	start.Add(1)
	for i := range clients {
		done.Add(1)
		go func() {
			defer done.Done()
			start.Wait()
			_, errs[i] = f.s.AcceptDraft(d.ID, nil, 2)
		}()
	}
	start.Done()
	done.Wait()
	won := 0
	for _, err := range errs {
		switch {
		case err == nil:
			won++
		case !errors.Is(err, ErrDraftGone):
			t.Fatalf("an accept failed with %v, want ErrDraftGone", err)
		}
	}
	gs, _ := f.s.Groups()
	bs, _ := f.s.Bots()
	if won != 1 || len(gs) != 1 || len(bs) != 3 || len(dirs(t, filepath.Join(f.state, "bots"))) != 3 {
		t.Fatalf("won %d, groups %d, bots %v, folders %v", won, len(gs), names(bs), dirs(t, filepath.Join(f.state, "bots")))
	}
}

// An accept that fails half way (a new member's name was taken since) leaves no row and no folder, and the draft
// stays open, so the owner renames and accepts again.
func TestAFailedAcceptLeavesNothingAndTheDraftOpen(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "PM"})
	d, _ := f.s.ProposeGroup(lead.ID, GroupDraft{Name: "Delivery", Lead: "pm",
		Members: []DraftMember{{Key: "pm", BotID: lead.ID}, newMember("tl", "Tech Lead"), newMember("qa", "QA")}}, "why", 1)
	f.bot(t, Bot{Name: "qa"}) // made by hand after the proposal
	before := dirs(t, filepath.Join(f.state, "bots"))
	if _, err := f.s.AcceptDraft(d.ID, nil, 2); !errors.Is(err, ErrNameTaken) {
		t.Fatalf("accept = %v, want ErrNameTaken", err)
	}
	if after := dirs(t, filepath.Join(f.state, "bots")); !slices.Equal(before, after) {
		t.Fatalf("bot folders %v after a failed accept, want %v", after, before)
	}
	if gs, _ := f.s.Groups(); len(gs) != 0 || len(dirs(t, filepath.Join(f.state, "groups"))) != 0 {
		t.Fatalf("groups = %v after a failed accept", gs)
	}
	var skills int
	f.db.QueryRow(`SELECT COUNT(*) FROM bot_skills`).Scan(&skills)
	if ds, _ := f.s.Drafts(2); ds[0].Status != DraftOpen || skills != 0 {
		t.Fatalf("draft = %s, skill rows %d; want open and none", ds[0].Status, skills)
	}
	g, _ := d.Group()
	g.Members[2].Bot.Name = "QA 2"
	if _, err := f.s.AcceptDraft(d.ID, groupEdits(t, g), 3); err != nil {
		t.Fatalf("accept after renaming = %v", err)
	}
}

// A draft is refused from its fourteenth day, and an edit that removes the lead's member is refused.
func TestAnExpiredDraftOrALeadWhoLeftCannotBeAccepted(t *testing.T) {
	f := newStore(t)
	lead := f.bot(t, Bot{Name: "PM"})
	d, _ := f.s.ProposeBot(lead.ID, seoDraft(), "why", 0)
	if _, err := f.s.AcceptDraft(d.ID, nil, 14*day); !errors.Is(err, ErrDraftGone) {
		t.Fatalf("accepting on day 14 = %v, want ErrDraftGone", err)
	}
	gd, _ := f.s.ProposeGroup(lead.ID, GroupDraft{Name: "G", Lead: "pm",
		Members: []DraftMember{{Key: "pm", BotID: lead.ID}, newMember("a", "A"), newMember("b", "B")}}, "why", 1)
	g, _ := gd.Group()
	g.Members = g.Members[1:]
	if _, err := f.s.AcceptDraft(gd.ID, groupEdits(t, g), 2); !errors.Is(err, ErrNotMember) {
		t.Fatalf("accept without the lead = %v, want ErrNotMember", err)
	}
}
