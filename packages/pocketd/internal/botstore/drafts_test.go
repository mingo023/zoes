package botstore

import (
	"encoding/json"
	"errors"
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
