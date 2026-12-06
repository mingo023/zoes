package mcp

import (
	"testing"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
)

const newSoul = "I watch example.com's search ranking every Monday.\n\n## How I work\n\nReports go to the owner."

// A bot in its first run ends its setup with its new soul: SOUL.md holds it, first run is cleared, and a second
// call is refused as a conflict.
func TestABotEndsItsSetupOnceWithItsNewSoul(t *testing.T) {
	f := newFixture(t)
	store, _ := botStoreFixture(t, f)
	seo, err := store.CreateBot(botstore.Bot{Name: "SEO watcher", FirstRun: true}, []byte("starter soul"), nil, 1)
	if err != nil {
		t.Fatal(err)
	}
	asBot(f, seo)

	if got := f.ok(t, "bot_setup_done", `{"soul":"I watch example.com's search ranking every Monday.\n\n## How I work\n\nReports go to the owner."}`); got["done"] != true {
		t.Fatalf("reply %v, want done", got)
	}
	file, err := store.ReadBotFile(seo.ID, "SOUL.md")
	if err != nil || file.Content != newSoul+"\n" {
		t.Fatalf("SOUL.md = %q, %v", file.Content, err)
	}
	if b, _ := store.Bot(seo.ID); b.FirstRun {
		t.Fatal("first run still set")
	}
	if sc, isErr := f.call(t, "bot_setup_done", `{"soul":"I write blog posts."}`); !isErr || errorCode(sc) != orch.CodeConflict {
		t.Fatalf("second call = %v (error %v), want %s", sc, isErr, orch.CodeConflict)
	}
}

// A blank soul is refused as invalid and leaves the bot in its first run; a session that is no bot is refused.
func TestABlankSoulOrACallerThatIsNoBotEndsNoSetup(t *testing.T) {
	f := newFixture(t)
	store, _ := botStoreFixture(t, f)
	seo, err := store.CreateBot(botstore.Bot{Name: "SEO watcher", FirstRun: true}, []byte("starter soul"), nil, 1)
	if err != nil {
		t.Fatal(err)
	}
	if sc, isErr := f.call(t, "bot_setup_done", `{"soul":"I watch rankings."}`); !isErr || errorCode(sc) != orch.CodeForbidden {
		t.Fatalf("a session that is no bot = %v (error %v), want %s", sc, isErr, orch.CodeForbidden)
	}
	asBot(f, seo)
	if sc, isErr := f.call(t, "bot_setup_done", `{"soul":"   "}`); !isErr || errorCode(sc) != orch.CodeInvalid {
		t.Fatalf("blank soul = %v (error %v), want %s", sc, isErr, orch.CodeInvalid)
	}
	if b, _ := store.Bot(seo.ID); !b.FirstRun {
		t.Fatal("a refused call cleared first run")
	}
}
