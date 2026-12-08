package mcp

import (
	"os"
	"path/filepath"
	"testing"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
)

// remember saves a New fact from the calling chat into MEMORY.md, and the same fact again saves nothing.
func TestRememberSavesANewFactFromTheChatAndTheSameFactAgainSavesNothing(t *testing.T) {
	f := newFixture(t)
	store, pm := botStoreFixture(t, f)
	asBot(f, pm)
	if got := f.ok(t, "remember", `{"text":"Times in Vietnam time"}`); got["remembered"] != true || got["state"] != botstore.FactNew {
		t.Fatalf("remember = %v", got)
	}
	if got := f.ok(t, "remember", `{"text":"times in vietnam time"}`); got["remembered"] != false {
		t.Fatalf("again = %v", got)
	}
	facts, _, err := store.Memory(pm.ID)
	if err != nil || len(facts) != 1 || facts[0].SourceKind != botstore.SourceChat || facts[0].SourceLabel != "home chat" {
		t.Fatalf("facts = %+v, %v", facts, err)
	}
	if b, _ := os.ReadFile(filepath.Join(store.Dir(pm.ID), "MEMORY.md")); string(b) != "- Times in Vietnam time\n" {
		t.Fatalf("MEMORY.md = %q", b)
	}
}

// A fact saved in a job another bot handed on says which bot it came from.
func TestRememberInAHandedOnJobNamesTheBotItCameFrom(t *testing.T) {
	f := newFixture(t)
	store, pm := botStoreFixture(t, f)
	qa, err := store.CreateBot(botstore.Bot{Name: "QA"}, []byte("soul"), nil, 1)
	if err != nil {
		t.Fatal(err)
	}
	botCaller(f, orch.Hop{Caller: &botstore.Run{ID: "run_qa", BotID: qa.ID, Kind: botstore.KindDelegated, Chain: []string{pm.ID, qa.ID}}})
	f.ok(t, "remember", `{"text":"Staging is at staging.acme.dev"}`)
	facts, _, _ := store.Memory(qa.ID)
	if len(facts) != 1 || facts[0].SourceKind != botstore.SourceBot || facts[0].SourceLabel != "from PM" {
		t.Fatalf("facts = %+v", facts)
	}
}

// A fact saved on a scheduled run names that run; one of two lines is refused.
func TestRememberOnAScheduledRunNamesTheRunAndRefusesTwoLines(t *testing.T) {
	f := newFixture(t)
	store, pm := botStoreFixture(t, f)
	at := time.Date(2026, 12, 1, 9, 5, 0, 0, time.Local)
	botCaller(f, orch.Hop{Caller: &botstore.Run{ID: "run_1", BotID: pm.ID, Kind: botstore.KindAutomation, Chain: []string{pm.ID}, CreatedAt: at.UnixMilli()}})
	f.ok(t, "remember", `{"text":"login.spec.ts is flaky"}`)
	facts, _, _ := store.Memory(pm.ID)
	if len(facts) != 1 || facts[0].SourceKind != botstore.SourceRun || facts[0].SourceLabel != "run Dec 1 9:05" {
		t.Fatalf("facts = %+v", facts)
	}
	if sc, isErr := f.call(t, "remember", `{"text":"one\ntwo"}`); !isErr || errorCode(sc) != orch.CodeInvalid {
		t.Fatalf("two lines = %v (error %v)", sc, isErr)
	}
}
