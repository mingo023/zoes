//go:build unix

package e2e

import (
	"encoding/json"
	"slices"
	"strings"
	"testing"

	"pocketd/internal/proto"
)

func TestABotMadeFromTheCIWatcherStarterGreetsAndHasItsHourlyScheduleSwitchedOff(t *testing.T) {
	h := Start(t, launchReady(""))
	phone := h.Owner(proto.CapBotsV2)
	phone.Send(map[string]any{"type": "bot.create", "id": "bc", "name": "Sentry", "starter": "ci-watcher"})
	var bot string
	phone.WaitFor("the bot", func(m Message) bool {
		for _, b := range botList(m) {
			if b.Name == "Sentry" {
				bot = b.ID
			}
		}
		return bot != ""
	})
	home, terminal := homeChat(phone, bot)
	phone.WaitAll("the kickoff turn's end and the bot list to name the chat", namesTerminal(bot, terminal), turnEnd(home))
	var greeting []string
	for _, c := range botTimeline(phone, "greeted", map[string]any{"botId": bot}).Chats {
		for _, it := range c.Items {
			if it.Kind == "assistant" {
				greeting = append(greeting, it.Text)
			}
		}
	}
	if !slices.ContainsFunc(greeting, func(s string) bool { return s != "" }) {
		t.Fatalf("the bot said nothing: %q", greeting)
	}

	var got proto.Automations
	h.Owner(proto.CapAutomations).WaitFor("the bot's schedule", func(m Message) bool {
		return m.Type == "automations" && json.Unmarshal([]byte(m.Raw), &got) == nil
	})
	if len(got.Automations) != 1 {
		t.Fatalf("automations = %+v", got.Automations)
	}
	a := got.Automations[0]
	if a.BotID != bot || a.Name != "CI watcher" || a.Folder != h.Repo || a.Schedule.Kind != "interval" || a.Schedule.EveryMin != 60 || a.Enabled {
		t.Fatalf("schedule = %+v", a)
	}
	rows := work[proto.WorkList](h.Owner(proto.CapBotsV2, proto.CapBotTasksV2), "bottask.list", "", map[string]any{"botIds": []string{bot}}).Rows
	if len(got.Runs) != 0 || len(rows) != 0 {
		t.Fatalf("something ran: %+v %+v", got.Runs, rows)
	}
}

// unlisted is h with no project, and a client of it that knows bot tasks.
func unlisted(h *Harness) *Phone {
	owner := h.Owner("registry.v2", proto.CapBotsV2, proto.CapBotTasksV2, proto.CapAutomations)
	owner.Send(map[string]any{"type": "project.remove", "id": "remove", "path": h.Repo})
	registryList(owner, "no project", func(l proto.RegistryList) bool { return len(l.Projects) == 0 })
	return owner
}

func ciWatcher(p *Phone) (bot string) {
	p.Send(map[string]any{"type": "bot.create", "id": "bc", "name": "Sentry", "starter": "ci-watcher"})
	p.WaitFor("the bot", func(m Message) bool {
		for _, b := range botList(m) {
			if b.Name == "Sentry" {
				bot = b.ID
			}
		}
		return bot != ""
	})
	return bot
}

// schedules are what a client of h that knows bot tasks is told of on connecting.
func schedules(h *Harness) []proto.Automation {
	var got proto.Automations
	h.Owner(proto.CapBotsV2, proto.CapBotTasksV2, proto.CapAutomations).WaitFor("the schedules", func(m Message) bool {
		return m.Type == "automations" && json.Unmarshal([]byte(m.Raw), &got) == nil
	})
	return got.Automations
}

func TestAStarterScheduleWithNoProjectWaitsThroughARestartForOne(t *testing.T) {
	h := Start(t, launchReady(""))
	bot := ciWatcher(unlisted(h))
	h.Restart()
	got := schedules(h)
	if len(got) != 1 || got[0].BotID != bot || got[0].Folder != "" || got[0].Enabled || got[0].Schedule.EveryMin != 60 {
		t.Fatalf("waiting = %+v", got)
	}

	owner := h.Owner("registry.v2", proto.CapBotsV2, proto.CapBotTasksV2, proto.CapAutomations)
	owner.Send(map[string]any{"type": "project.add", "id": "add", "path": h.Repo})
	registryList(owner, "the project", func(l proto.RegistryList) bool { return len(l.Projects) == 1 })
	a := got[0]
	answerTo[Message](owner, "save", map[string]any{"type": "automation.save", "automation": map[string]any{"id": a.ID, "botId": bot,
		"name": a.Name, "prompt": a.Prompt, "provider": a.Provider, "folder": h.Repo, "schedule": a.Schedule, "enabled": false}})
	h.Restart()
	got = schedules(h)
	if len(got) != 1 || got[0].ID != a.ID || got[0].BotID != bot || got[0].Folder != h.Repo || got[0].Enabled {
		t.Fatalf("saved = %+v", got)
	}
}

// Its wakes are kept on the owner's computer wherever the bot runs.
func TestAStarterScheduleWithNoProjectStaysWithItsBotWhenItMovesToAnotherComputer(t *testing.T) {
	mac, host := linkedHost(t)
	phone := unlisted(mac)
	bot := ciWatcher(phone)
	moveBot(phone, bot, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") })
	if got := schedules(mac); len(got) != 1 || got[0].BotID != bot || got[0].Folder != "" {
		t.Fatalf("here = %+v", got)
	}
	if got := schedules(host); len(got) != 0 {
		t.Fatalf("on the host = %+v", got)
	}
}
