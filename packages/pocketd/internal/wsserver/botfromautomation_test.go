package wsserver

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"pocketd/internal/automation"
	"pocketd/internal/proto"
	"pocketd/internal/registry"
	"pocketd/internal/statedb/dbtest"
)

// Turning an automation into a bot: the bot takes its prompt as the soul's first draft and its project, and the
// automation becomes the bot's wake, once.
func TestABotMadeFromAnAutomationTakesItsPromptAndMakesItItsWake(t *testing.T) {
	var autos *automation.Store
	h := newBotsHost(t, func(s *Server) {
		db := dbtest.Open(t, filepath.Join(t.TempDir(), "autos.db"))
		reg, err := registry.Open(db)
		if err != nil {
			t.Fatal(err)
		}
		for _, p := range s.Registry.Load().Projects {
			if err := reg.AddProject(p, nil); err != nil {
				t.Fatal(err)
			}
		}
		if autos, err = automation.Open(db, reg.Load); err != nil {
			t.Fatal(err)
		}
		s.Automations, s.Scheduler = autos, &automation.Scheduler{Store: autos, Now: time.Now}
	})
	prompt := "Label each new GitHub issue."
	auto, err := autos.Save(proto.Automation{Name: "Triage new GitHub issues", Prompt: prompt, Provider: "claude", Folder: h.project,
		Schedule: proto.Schedule{Kind: "interval", EveryMin: 60}, Enabled: true}, time.Now())
	if err != nil {
		t.Fatal(err)
	}
	if m := h.ask("c1", map[string]any{"type": "bot.create", "name": "Issue Triage", "avatar": "face:wink:slate", "automationId": auto.ID}); m["type"] != "ack" {
		t.Fatalf("create = %v", m)
	}
	b := h.bot("Issue Triage")
	if wake, _ := autos.Automation(auto.ID); wake.BotID != b.ID || b.Project == "" || b.Avatar != "face:wink:slate" {
		t.Fatalf("bot %+v, automation's bot %q", b, wake.BotID)
	}
	if soul, err := os.ReadFile(filepath.Join(h.store.Dir(b.ID), "SOUL.md")); err != nil || !strings.HasPrefix(string(soul), prompt) {
		t.Fatalf("SOUL.md = %q, %v", soul, err)
	}
	if m := h.ask("c2", map[string]any{"type": "bot.create", "name": "Twice", "automationId": auto.ID}); m["type"] != "error" {
		t.Fatalf("a wake made into a bot again = %v", m)
	}
	if m := h.ask("c3", map[string]any{"type": "bot.create", "name": "Gone", "automationId": "auto_gone"}); m["type"] != "error" {
		t.Fatalf("a gone automation = %v", m)
	}
	if bots, _ := h.store.Bots(); len(bots) != 1 {
		t.Fatalf("bots = %+v, want only Issue Triage", bots)
	}
}
