//go:build unix

package e2e

import (
	"encoding/json"
	"testing"

	"pocketd/internal/proto"
)

func TestABotsAutomationOpensATaskThatItsHomeChatWorks(t *testing.T) {
	h := Start(t, launchReady(""))
	phone := h.Owner(proto.CapBotsV2, proto.CapAutomations, proto.CapBotTasksV2)
	bot, home := startBot(phone, h, "Scout")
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
