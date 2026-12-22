package wsserver

import (
	"encoding/json"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
	"time"

	"pocketd/internal/automation"
	"pocketd/internal/botstore"
	"pocketd/internal/proto"
	"pocketd/internal/registry"
	"pocketd/internal/statedb/dbtest"
)

func TestEachStarterSetsItsPurposeAndASwitchedOffSchedule(t *testing.T) {
	h, autos := automationBotsHost(t)
	for _, from := range starters {
		if m := h.ask(from.Key, map[string]any{"type": "bot.create", "name": from.Name, "starter": from.Key}); m["type"] != "ack" {
			t.Fatalf("%s: %v", from.Key, m)
		}
		b := h.bot(from.Name)
		soul, err := os.ReadFile(filepath.Join(botstore.BotDir(h.state, b.ID), "SOUL.md"))
		if first, _, _ := strings.Cut(string(soul), "\n\n"); err != nil || first != from.Purpose {
			t.Fatalf("%s: SOUL.md = %q, %v", from.Key, soul, err)
		}
		all, _ := autos.Snapshot()
		var made []proto.Automation
		for _, a := range all {
			if a.BotID == b.ID {
				made = append(made, a)
			}
		}
		if from.every == nil {
			if len(made) != 0 {
				t.Fatalf("%s: schedules %+v", from.Key, made)
			}
			continue
		}
		if len(made) != 1 || made[0].Enabled || made[0].NextRunAt != 0 || made[0].Prompt != from.Purpose || made[0].Folder != h.project || !reflect.DeepEqual(made[0].Schedule, *from.every) {
			t.Fatalf("%s: schedules %+v", from.Key, made)
		}
	}
}

func TestAnUnknownStarterMakesNoBot(t *testing.T) {
	h := newBotsHost(t)
	if m := h.ask("c1", map[string]any{"type": "bot.create", "name": "Scout", "starter": "scout"}); m["type"] != "error" {
		t.Fatalf("reply = %v", m)
	}
	if _, err := h.store.BotByName("Scout"); err == nil {
		t.Fatal("the bot was made")
	}
}

// noProjectHost is a bots host that lists no project yet, its automations in the bots' database as pocketd keeps them.
func noProjectHost(t *testing.T) (*botsHost, *registry.Registry) {
	t.Helper()
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	reg, err := registry.Open(db)
	if err != nil {
		t.Fatal(err)
	}
	autos, err := automation.Open(db, reg.Load)
	if err != nil {
		t.Fatal(err)
	}
	state := t.TempDir()
	store := botstore.Open(db, state, os.RemoveAll)
	h := newBotsHost(t, func(s *Server) {
		s.Bots, s.Registry, s.Automations, s.Scheduler = store, reg, autos, &automation.Scheduler{Store: autos, Now: time.Now}
		s.Projects = func() (out []proto.Project) {
			for _, p := range reg.Load().Projects {
				out = append(out, proto.Project{Path: p})
			}
			return out
		}
	})
	h.store, h.state = store, state
	h.p = h.connect(proto.CapBotsV2, proto.CapAutomations, proto.CapBotTasksV2)
	return h, reg
}

func (h *botsHost) connect(caps ...string) *phone {
	h.t.Helper()
	p := &phone{t: h.t, url: h.p.url}
	ws, _, err := p.dial(nil)
	if err != nil {
		h.t.Fatal(err)
	}
	p.ws = ws
	helloWith(p, caps...)
	return p
}

// pushed reads p up to an automations list ok accepts, and gives it.
func pushed(t *testing.T, p *phone, ok func([]proto.Automation) bool) []proto.Automation {
	t.Helper()
	for range 100 {
		m := p.recv()
		if m["type"] != "automations" {
			continue
		}
		var list proto.Automations
		raw, err := json.Marshal(m)
		if err != nil || json.Unmarshal(raw, &list) != nil {
			t.Fatalf("automations: %v", m)
		}
		if ok(list.Automations) {
			return list.Automations
		}
	}
	t.Fatal("no such automations list")
	return nil
}

// automations is what a client of caps is told on connecting.
func (h *botsHost) automations(caps ...string) []proto.Automation {
	h.t.Helper()
	return pushed(h.t, h.connect(append([]string{proto.CapAutomations}, caps...)...), func([]proto.Automation) bool { return true })
}

func count(n int) func([]proto.Automation) bool {
	return func(a []proto.Automation) bool { return len(a) == n }
}

// ciWatcher makes a CI watcher on h and gives the schedule that waits for a project.
func ciWatcher(h *botsHost) proto.Automation {
	h.t.Helper()
	watch := h.connect(proto.CapAutomations, proto.CapBotTasksV2)
	if m := h.ask("new", map[string]any{"type": "bot.create", "name": "CI", "starter": "ci-watcher"}); m["type"] != "ack" {
		h.t.Fatalf("create: %v", m)
	}
	return pushed(h.t, watch, count(1))[0]
}

func saveIn(wake proto.Automation, folder string, enabled bool) map[string]any {
	return map[string]any{"type": "automation.save", "automation": map[string]any{"id": wake.ID, "botId": wake.BotID, "name": wake.Name,
		"prompt": wake.Prompt, "provider": wake.Provider, "folder": folder, "schedule": wake.Schedule, "enabled": enabled}}
}

func TestAStarterScheduleWithNoProjectIsListedOffInNoFolder(t *testing.T) {
	h, _ := noProjectHost(t)
	wake := ciWatcher(h)
	want := proto.Automation{ID: "starter_" + h.bot("CI").ID, BotID: h.bot("CI").ID, Name: "CI watcher", Provider: "claude",
		Prompt: "Find failing checks, explain the cause and suggest a fix.", Schedule: proto.Schedule{Kind: "interval", EveryMin: 60}}
	if !reflect.DeepEqual(wake, want) {
		t.Fatalf("wake = %+v", wake)
	}
}

func TestChoosingAProjectMakesOneAutomationThatIsStillOff(t *testing.T) {
	h, reg := noProjectHost(t)
	wake := ciWatcher(h)
	if err := reg.AddProject(h.project, nil); err != nil {
		t.Fatal(err)
	}
	for _, id := range []string{"s1", "s1-again"} {
		if m := h.ask(id, saveIn(wake, h.project, id == "s1")); m["type"] != "ack" {
			t.Fatalf("%s: %v", id, m)
		}
		all := h.automations(proto.CapBotTasksV2)
		if len(all) != 1 || all[0].ID != wake.ID || all[0].Folder != h.project || all[0].BotID != wake.BotID || all[0].Enabled || all[0].NextRunAt != 0 {
			t.Fatalf("%s: %+v", id, all)
		}
	}
	if kept, err := h.store.Starters(); err != nil || len(kept) != 0 {
		t.Fatalf("starters = %v, %v", kept, err)
	}
}

func TestAStarterScheduleWithNoProjectIsRefusedWhenTurnedOnOrRun(t *testing.T) {
	h, _ := noProjectHost(t)
	wake := ciWatcher(h)
	for id, msg := range map[string]map[string]any{
		"on":  {"type": "automation.enable", "automationId": wake.ID, "enabled": true},
		"run": {"type": "automation.run", "automationId": wake.ID},
	} {
		if m := h.ask(id, msg); m["type"] != "error" || m["code"] != proto.CodeInvalidAutomation || m["message"] != "Choose a project to turn this on." {
			t.Fatalf("%s: %v", id, m)
		}
	}
	if all := h.automations(proto.CapBotTasksV2); len(all) != 1 || all[0].Enabled {
		t.Fatalf("automations = %+v", all)
	}
}

func TestADeletedStarterScheduleStaysDeletedAndGoesWithItsBot(t *testing.T) {
	h, _ := noProjectHost(t)
	wake := ciWatcher(h)
	if m := h.ask("del", map[string]any{"type": "automation.delete", "automationId": wake.ID}); m["type"] != "ack" {
		t.Fatalf("delete: %v", m)
	}
	pushed(t, h.p, count(0))
	if kept, err := h.store.Starters(); err != nil || len(kept) != 0 {
		t.Fatalf("starters = %v, %v", kept, err)
	}

	if m := h.ask("new2", map[string]any{"type": "bot.create", "name": "Docs", "starter": "docs-keeper"}); m["type"] != "ack" {
		t.Fatalf("create: %v", m)
	}
	watch := h.connect(proto.CapAutomations, proto.CapBotTasksV2)
	pushed(t, watch, count(1))
	if m := h.ask("gone", map[string]any{"type": "bot.delete", "botId": h.bot("Docs").ID}); m["type"] != "ack" {
		t.Fatalf("bot.delete: %v", m)
	}
	pushed(t, watch, count(0))
}

// An older app, phone or linked pocketd reads every automation as one with a folder.
func TestOnlyAClientThatKnowsBotTasksIsToldOfAScheduleInNoFolder(t *testing.T) {
	h, _ := noProjectHost(t)
	ciWatcher(h)
	if all := h.automations(proto.CapBotsV2); len(all) != 0 {
		t.Fatalf("an older client was told %+v", all)
	}
	if all := h.automations(proto.CapBotsV2, proto.CapBotTasksV2); len(all) != 1 {
		t.Fatalf("automations = %+v", all)
	}
}
