package botstore

import (
	"database/sql"
	"errors"
	"reflect"
	"testing"
)

func ptr[T any](v T) *T { return &v }

// A group is checked by one set of rules whether it is made on its own or inside another write's transaction.
func TestAGroupIsCheckedThroughTheTransactionThatMakesIt(t *testing.T) {
	f := newStore(t)
	taken, err := f.s.CreateGroup(Group{Name: "Crew"}, nil, 1)
	if err != nil {
		t.Fatal(err)
	}
	err = f.s.inTx(func(tx *sql.Tx) error {
		g, err := prepareGroup(tx, Group{Name: " Desk "}, 2)
		if err != nil || g.Name != "Desk" || g.GitHubIdentity != IdentityApp || g.Folder != "groups/"+g.ID || g.CreatedAt != 2 {
			t.Fatalf("prepared = %+v, %v", g, err)
		}
		if _, err := prepareGroup(tx, Group{ID: taken.ID, Name: "Again"}, 2); err == nil {
			t.Fatal("a group id already taken passed")
		}
		if _, err := prepareGroup(tx, Group{Name: "Mine", GitHubIdentity: "someone"}, 2); err == nil {
			t.Fatal("an unknown identity passed")
		}
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
}

// Members that are replaced keep the new order, and a lead who left the group is no longer its lead.
func TestAGroupsMembersAreReplacedInOrderAndALeadWhoLeftIsDropped(t *testing.T) {
	f := newStore(t)
	a, b, c := f.bot(t, Bot{Name: "A"}), f.bot(t, Bot{Name: "B"}), f.bot(t, Bot{Name: "C"})
	g := f.group(t, Group{Name: "House", LeadBot: a.ID}, a, b)

	got, _, err := f.s.UpdateGroup(g.ID, GroupPatch{Members: ptr([]string{c.ID, b.ID})})
	if err != nil {
		t.Fatal(err)
	}
	if got.LeadBot != "" {
		t.Fatalf("lead %q stayed after leaving", got.LeadBot)
	}
	if ms, _ := f.s.Members(g.ID); !reflect.DeepEqual(names(ms), []string{"C", "B"}) {
		t.Fatal(names(ms))
	}
	if back, _ := f.s.Group(g.ID); !reflect.DeepEqual(back, got) {
		t.Fatalf("read back %+v, returned %+v", back, got)
	}

	got, _, err = f.s.UpdateGroup(g.ID, GroupPatch{Members: ptr([]string{a.ID, c.ID}), LeadBot: ptr(a.ID)})
	if err != nil || got.LeadBot != a.ID {
		t.Fatalf("%+v %v", got, err)
	}
	if got, _, err = f.s.UpdateGroup(g.ID, GroupPatch{LeadBot: ptr("")}); err != nil || got.LeadBot != "" {
		t.Fatalf("%+v %v", got, err)
	}
}

// A change naming a bot twice, a bot that isn't there or a lead outside the group is refused and changes nothing.
func TestAGroupChangeNamingABotTwiceAnUnknownBotOrALeadOutsideItChangesNothing(t *testing.T) {
	f := newStore(t)
	a, b := f.bot(t, Bot{Name: "A"}), f.bot(t, Bot{Name: "B"})
	g := f.group(t, Group{Name: "House", LeadBot: a.ID}, a, b)

	for name, p := range map[string]GroupPatch{
		"twice":        {Members: ptr([]string{a.ID, a.ID})},
		"unknown":      {Members: ptr([]string{a.ID, "bot_nope"})},
		"outside lead": {LeadBot: ptr("bot_nope")},
		"left lead":    {Members: ptr([]string{b.ID}), LeadBot: ptr(a.ID)},
		"no name":      {Name: ptr("  ")},
		"identity":     {GitHubIdentity: ptr("mine")},
	} {
		if _, _, err := f.s.UpdateGroup(g.ID, p); err == nil {
			t.Fatalf("%s: accepted", name)
		}
	}
	if _, _, err := f.s.UpdateGroup(g.ID, GroupPatch{Members: ptr([]string{a.ID, "bot_nope"})}); !errors.Is(err, ErrUnknownMember) {
		t.Fatal(err)
	}
	if _, _, err := f.s.UpdateGroup(g.ID, GroupPatch{LeadBot: ptr("bot_nope")}); !errors.Is(err, ErrNotMember) {
		t.Fatal(err)
	}
	if _, _, err := f.s.UpdateGroup("grp_nope", GroupPatch{Name: ptr("X")}); !errors.Is(err, ErrUnknown) {
		t.Fatal(err)
	}
	if back, _ := f.s.Group(g.ID); !reflect.DeepEqual(back, g) {
		t.Fatalf("changed to %+v", back)
	}
	if ms, _ := f.s.Members(g.ID); !reflect.DeepEqual(names(ms), []string{"A", "B"}) {
		t.Fatal(names(ms))
	}

	if err := f.s.CheckRoster([]string{a.ID, b.ID}, b.ID); err != nil {
		t.Fatal(err)
	}
	if err := f.s.CheckRoster([]string{a.ID, a.ID}, ""); err == nil {
		t.Fatal("a bot listed twice passed")
	}
	if err := f.s.CheckRoster([]string{a.ID, "bot_nope"}, ""); !errors.Is(err, ErrUnknownMember) {
		t.Fatal(err)
	}
	if err := f.s.CheckRoster([]string{a.ID}, b.ID); !errors.Is(err, ErrNotMember) {
		t.Fatal(err)
	}
}

// A change says whose roster it changed: every member before and after for a new name, members or lead; nobody for
// the GitHub identity alone, which only new runs read.
func TestAGroupChangeTellsWhichBotsRosterChanged(t *testing.T) {
	f := newStore(t)
	a, b, c := f.bot(t, Bot{Name: "A"}), f.bot(t, Bot{Name: "B"}), f.bot(t, Bot{Name: "C"})
	g := f.group(t, Group{Name: "House"}, a, b)

	if got, touched, err := f.s.UpdateGroup(g.ID, GroupPatch{GitHubIdentity: ptr(IdentityOwner)}); err != nil || touched != nil || got.GitHubIdentity != IdentityOwner {
		t.Fatalf("%+v %v %v", got, touched, err)
	}
	if _, touched, _ := f.s.UpdateGroup(g.ID, GroupPatch{Name: ptr("Studio")}); !reflect.DeepEqual(touched, []string{a.ID, b.ID}) {
		t.Fatal(touched)
	}
	if _, touched, _ := f.s.UpdateGroup(g.ID, GroupPatch{Members: ptr([]string{b.ID, c.ID})}); !reflect.DeepEqual(touched, []string{a.ID, b.ID, c.ID}) {
		t.Fatal(touched)
	}
	if _, touched, _ := f.s.UpdateGroup(g.ID, GroupPatch{LeadBot: ptr(c.ID)}); !reflect.DeepEqual(touched, []string{b.ID, c.ID}) {
		t.Fatal(touched)
	}
	if _, touched, _ := f.s.UpdateGroup(g.ID, GroupPatch{Members: ptr([]string{b.ID, c.ID}), Name: ptr("Studio")}); touched != nil {
		t.Fatalf("an unchanged patch touched %v", touched)
	}
}

// A new lead never inherits the old lead's session, which team.list shows as the group's PM.
func TestALeadChangeForgetsTheOldLeadsSession(t *testing.T) {
	f := newStore(t)
	a, b := f.bot(t, Bot{Name: "A"}), f.bot(t, Bot{Name: "B"})
	g := f.group(t, Group{Name: "House", LeadBot: a.ID}, a, b)
	if err := f.s.SetGroupSession(g.ID, "agent-a", "term-a"); err != nil {
		t.Fatal(err)
	}
	if got, _, _ := f.s.UpdateGroup(g.ID, GroupPatch{Name: ptr("Studio")}); got.PM != "agent-a" || got.Terminal != "term-a" {
		t.Fatalf("a rename lost the lead's session: %+v", got)
	}
	got, _, err := f.s.UpdateGroup(g.ID, GroupPatch{LeadBot: ptr(b.ID)})
	if err != nil || got.LeadBot != b.ID || got.PM != "" || got.Terminal != "" {
		t.Fatalf("%+v %v", got, err)
	}
	if back, _ := f.s.Group(g.ID); back.PM != "" || back.Terminal != "" {
		t.Fatalf("%+v", back)
	}
}

// A group's front door is its lead; a group with no lead has none, and one that isn't there is unknown.
func TestAGroupsLeadIsItsFrontDoor(t *testing.T) {
	f := newStore(t)
	a, b := f.bot(t, Bot{Name: "A"}), f.bot(t, Bot{Name: "B"})
	led := f.group(t, Group{Name: "Led", LeadBot: b.ID}, a, b)
	open := f.group(t, Group{Name: "Open"}, a, b)

	if lead, ok, err := f.s.GroupLead(led.ID); err != nil || !ok || lead.ID != b.ID {
		t.Fatalf("%+v %v %v", lead, ok, err)
	}
	if _, ok, err := f.s.GroupLead(open.ID); err != nil || ok {
		t.Fatalf("%v %v", ok, err)
	}
	if _, _, err := f.s.GroupLead("grp_nope"); !errors.Is(err, ErrUnknown) {
		t.Fatal(err)
	}
}

// The runs a roster change reaches are each terminal's latest run, of the bots named; a run with no terminal, an
// older run of the same terminal and another bot's run are left alone.
func TestTheRunsARosterChangeReachesAreEachTerminalsLatestRunOfThoseBots(t *testing.T) {
	f := newStore(t)
	a, b := f.bot(t, Bot{Name: "A"}), f.bot(t, Bot{Name: "B"})
	chat := RunSpec{Kind: KindChat, Approver: Owner}
	old, last, other, loose := chat, chat, chat, chat
	old.BotID, last.BotID, other.BotID, loose.BotID = a.ID, a.ID, b.ID, a.ID
	r1, r2, r3 := f.run(t, old, "s1"), f.run(t, last, "s2"), f.run(t, other, "s3")
	f.run(t, loose, "s4")
	for run, term := range map[string]string{r1.ID: "t1", r2.ID: "t1", r3.ID: "t2"} {
		if err := f.s.Bind(run, term, "agent-"+run); err != nil {
			t.Fatal(err)
		}
	}
	got, err := f.s.TerminalRuns([]string{a.ID})
	if err != nil || len(got) != 1 || got[0].ID != r2.ID {
		t.Fatalf("%+v %v", got, err)
	}
	if got, _ := f.s.TerminalRuns([]string{a.ID, b.ID}); len(got) != 2 {
		t.Fatalf("%+v", got)
	}
	if got, err := f.s.TerminalRuns(nil); err != nil || got != nil {
		t.Fatalf("%+v %v", got, err)
	}
}
