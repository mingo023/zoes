//go:build unix

package e2e

import (
	"encoding/json"
	"slices"
	"strings"
	"testing"

	"pocketd/internal/proto"
)

func TestABotsAutomationOpensATaskThatItsHomeChatWorks(t *testing.T) {
	h := Start(t, launchReady(""))
	phone := h.Owner(proto.CapBotsV2, proto.CapAutomations, proto.CapBotTasksV2)
	bot, home := startBot(phone, h, "Scout")
	runHomeAutomation(h, phone, bot)
	var task string
	phone.WaitFor("the run's task", runsAre(func(runs []proto.Run) bool {
		if len(runs) == 1 {
			task = runs[0].BotTask
		}
		return task != ""
	}))
	h.eventually("the Home chat on the task", func() bool {
		g := work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": task})
		return len(g.Runs) == 1 && g.Runs[0].SessionID == home
	})
}

func runHomeAutomation(h *Harness, phone *Phone, bot string) {
	h.t.Helper()
	phone.Send(map[string]any{"type": "automation.save", "id": "as", "automation": map[string]any{
		"name": "Nightly", "prompt": "nightly check", "provider": "claude", "folder": h.Repo, "botId": bot, "resultsTo": "home",
		"schedule": map[string]any{"kind": "days", "days": []int{1}, "time": "09:00"}, "enabled": true}})
	var auto string
	phone.WaitFor("the automation", func(m Message) bool {
		var a proto.Automations
		if m.Type == "automations" && json.Unmarshal([]byte(m.Raw), &a) == nil && len(a.Automations) == 1 {
			auto = a.Automations[0].ID
		}
		return auto != ""
	})
	phone.Send(map[string]any{"type": "automation.run", "id": "ar", "automationId": auto})
}

func TestAnAutomationOfABotOnALinkedHostRunsInItsHomeChatThereAndOpensNoTaskHere(t *testing.T) {
	mac, _ := linkedHost(t)
	phone := mac.Owner(proto.CapBotsV2, proto.CapAutomations, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot := createBot(phone, mac, "Scout")
	home := moveBot(phone, bot, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") }).HomeAgentID
	runHomeAutomation(mac, phone, bot)
	var run proto.Run
	phone.WaitFor("the run in its Home chat", runsAre(func(runs []proto.Run) bool {
		if len(runs) == 1 {
			run = runs[0]
		}
		return run.AgentID == home
	}))
	if run.BotTask != "" {
		t.Errorf("run = %+v, want no task here", run)
	}
	botSaid(mac, phone, bot, "nightly check", home)
	if l := work[proto.WorkList](phone, "bottask.list", "", nil); slices.ContainsFunc(l.Rows, func(r proto.WorkRow) bool { return r.Origin == proto.WorkOriginSchedule }) {
		t.Errorf("tasks = %+v, want none for a wake that ran on the host", l.Rows)
	}
}
