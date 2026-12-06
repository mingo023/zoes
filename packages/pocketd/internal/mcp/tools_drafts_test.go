package mcp

import (
	"strings"
	"testing"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
)

// A bot's propose_bot writes one open draft with its reason and returns its id and status only; no bot is made.
func TestABotProposesABotAsADraftAndNoBotIsMade(t *testing.T) {
	f := newFixture(t)
	store, pm := botStoreFixture(t, f)
	asBot(f, pm)
	sc := f.ok(t, "propose_bot", `{"name":"SEO","soul":"You audit the site.","why":"Search needs an owner","skills":[{"name":"audit-checklist","body":"# Audit"}],"connectors":["Search Console"]}`)
	id, _ := sc["draftId"].(string)
	if !strings.HasPrefix(id, "drf_") || sc["status"] != "open" || sc["expiresAt"] == nil {
		t.Fatalf("reply = %v", sc)
	}
	if _, has := sc["soul"]; has {
		t.Fatalf("reply %v hands the draft's body back", sc)
	}
	ds, _ := store.Drafts(0)
	if len(ds) != 1 || ds[0].ID != id || ds[0].Proposer != pm.ID || ds[0].Kind != botstore.DraftBot || ds[0].Why != "Search needs an owner" {
		t.Fatalf("drafts = %+v", ds)
	}
	if b, _ := ds[0].Bot(); b.Name != "SEO" || b.Skills[0].Name != "audit-checklist" || b.Connectors[0] != "Search Console" {
		t.Fatalf("body = %+v", b)
	}
	if bs, _ := store.Bots(); len(bs) != 1 {
		t.Fatalf("bots = %d, want only PM", len(bs))
	}
}

// A session that is no bot can't propose, and a draft with no reason, or no bot could be made from, is refused as invalid.
func TestOnlyABotProposesAndABadDraftIsRefused(t *testing.T) {
	f := newFixture(t)
	store, pm := botStoreFixture(t, f)
	if sc, isErr := f.call(t, "propose_bot", `{"name":"SEO","soul":"x","why":"y"}`); !isErr || errorCode(sc) != orch.CodeForbidden {
		t.Fatalf("from a plain session = %v, want %s", sc, orch.CodeForbidden)
	}
	asBot(f, pm)
	for _, args := range []string{
		`{"name":"SEO","soul":"x"}`,
		`{"name":"SEO","soul":"x","why":"y","skills":[{"name":"../escape","body":"x"}]}`,
		`{"name":"","soul":"x","why":"y"}`,
	} {
		if sc, isErr := f.call(t, "propose_bot", args); !isErr || errorCode(sc) != orch.CodeInvalid {
			t.Fatalf("%s = %v, want %s", args, sc, orch.CodeInvalid)
		}
	}
	if ds, _ := store.Drafts(0); len(ds) != 0 {
		t.Fatalf("drafts = %+v, want none", ds)
	}
}

// propose_group names existing bots by name and new ones by their draft; the proposer joins first and leads, each
// member gets a key from its name, and the lead is a key.
func TestABotProposesAGroupItLeadsWithExistingAndNewBots(t *testing.T) {
	f := newFixture(t)
	store, pm := botStoreFixture(t, f)
	tl, err := store.CreateBot(botstore.Bot{Name: "Tech Lead"}, []byte("soul"), nil, 2)
	if err != nil {
		t.Fatal(err)
	}
	asBot(f, pm)
	f.ok(t, "propose_group", `{"name":"Delivery","why":"The epic splits into long-running roles","members":[{"bot":"tech lead"},{"name":"QA","soul":"You test."}]}`)
	ds, _ := store.Drafts(0)
	if len(ds) != 1 || ds[0].Kind != botstore.DraftGroup {
		t.Fatalf("drafts = %+v", ds)
	}
	g, _ := ds[0].Group()
	if g.Lead != "pm" || len(g.Members) != 3 || g.Members[0].Key != "pm" || g.Members[0].BotID != pm.ID ||
		g.Members[1].Key != "tech-lead" || g.Members[1].BotID != tl.ID || g.Members[2].Key != "qa" || g.Members[2].Bot == nil || g.Members[2].Bot.Name != "QA" {
		t.Fatalf("group draft = %+v", g)
	}
	tid := f.ok(t, "propose_group", `{"name":"Testing","why":"y","lead":"qa","members":[{"bot":"Tech Lead"},{"name":"QA","soul":"You test."}]}`)["draftId"]
	ds, _ = store.Drafts(0)
	for _, d := range ds {
		if g, _ := d.Group(); d.ID == tid && g.Lead != "qa" {
			t.Fatalf("a lead named by the bot = %+v", g)
		}
	}
	if len(ds) != 2 {
		t.Fatalf("drafts = %d, want 2", len(ds))
	}
	if sc, isErr := f.call(t, "propose_group", `{"name":"G","why":"y","members":[{"bot":"Nobody"}]}`); !isErr || errorCode(sc) != orch.CodeNotFound {
		t.Fatalf("an unknown member = %v, want %s", sc, orch.CodeNotFound)
	}
	if sc, isErr := f.call(t, "propose_group", `{"name":"G","why":"y","members":[{"bot":"Tech Lead","name":"QA","soul":"x"}]}`); !isErr || errorCode(sc) != orch.CodeInvalid {
		t.Fatalf("a member both existing and new = %v, want %s", sc, orch.CodeInvalid)
	}
	if sc, isErr := f.call(t, "propose_group", `{"name":"G","why":"y","lead":"Nobody","members":[{"bot":"Tech Lead"}]}`); !isErr || errorCode(sc) != orch.CodeInvalid {
		t.Fatalf("a lead who is no member = %v, want %s", sc, orch.CodeInvalid)
	}
}
