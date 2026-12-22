//go:build unix

package e2e

import (
	"encoding/json"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"pocketd/internal/proto"
)

// A wake about a ticket opens no task, by name or by itself, nor does the turn its worker's report wakes. The owner's
// turns open tasks as before, the one a ticket turn waits behind and the one after it.
func TestATicketTurnAndTheWorkItStartsOpenNoTask(t *testing.T) {
	h := Start(t, launchReady(""))
	p := h.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2, proto.CapBoard, proto.CapBoardComments)
	bot, home := startBot(p, h, "Watcher")
	p.Send(map[string]any{"type": "bot.update", "id": "bu", "botId": bot, "patch": map[string]any{"codeWork": "queued", "tickets": true}})
	p.Prompt(home, `mcp file_ticket {"title":"night-ticket","prompt":"Wait."}`)
	night := filedTicket(p, "night-ticket")
	p.WaitFor("the first filing's end", turnEnd(home))
	p.Prompt(home, `mcp file_ticket {"title":"late-ticket","prompt":"Wait."}`)
	late := filedTicket(p, "late-ticket")
	p.WaitFor("the second filing's end", turnEnd(home))

	open := func(title string) string {
		return `mcp bot_task_open {"title":"` + title + `","request":"Look"}`
	}
	fakeScript(t, h, "owner-hold", "await owner-go", open("Owner first"), "say held-done")
	fakeScript(t, h, "late-ticket", open("From late"), "say late-done")
	fakeScript(t, h, "night-ticket", open("From night"), `mcp goal_open {"text":"Keep it green"}`,
		`mcp delegate_task {"task":"night-chore","title":"Tidy","project":"`+h.Repo+`"}`, "say night-done")
	fakeScript(t, h, "night-chore", "say chore-report")
	fakeScript(t, h, "chore-report", open("From report"), "say report-done")

	p.Prompt(home, "Do owner-hold")
	p.WaitStatus(home, "working")
	p.Send(map[string]any{"type": "board.close", "id": "cl-late", "ticketId": late.ID})
	h.eventually("the ticket's wake queued behind the owner's turn", func() bool {
		p.Send(map[string]any{"type": "queue.list", "id": "q", "agentId": home})
		return strings.Contains(p.WaitFor("the queue", func(m Message) bool { return m.ID == "q" }).Raw, "late-ticket")
	})
	if err := os.WriteFile(filepath.Join(h.Home, "owner-go"), nil, 0o600); err != nil {
		t.Fatal(err)
	}
	said := func(text string) {
		h.eventually("the end of the turn that says "+text, func() bool {
			items := scriptedItems(p, home)
			i := slices.IndexFunc(items, func(it proto.Item) bool { return it.Kind == "assistant" && it.Text == text })
			return i >= 0 && slices.ContainsFunc(items[i:], func(it proto.Item) bool { return it.Kind == "result" })
		})
	}
	said("late-done")
	p.Send(map[string]any{"type": "board.close", "id": "cl-night", "ticketId": night.ID})
	said("night-done")
	said("report-done")
	p.Send(map[string]any{"type": "agent.prompt", "id": "after", "agentId": home, "text": open("Owner after"), "queue": true})
	h.eventually("the owner's next task", func() bool { return slices.Contains(taskTitles(p, bot), "Owner after") })

	if got := taskTitles(p, bot); !slices.Equal(got, []string{"Owner after", "Owner first"}) {
		t.Errorf("tasks = %q; want only the owner's two", got)
	}
	items := scriptedItems(p, home)
	var refused int
	for _, it := range items {
		if it.Kind != "tool" {
			continue
		}
		t.Logf("%s %s %.160s", it.Call.Name, it.Call.Status, output(*it.Call))
		if strings.Contains(output(*it.Call), "which opens no task") {
			refused++
		}
	}
	if refused != 3 {
		t.Errorf("bot_task_open was refused %d times, want 3", refused)
	}
	if w := workOf(p, home, "Tidy"); w.Status != "completed" {
		t.Errorf("the ticket turn's worker: %+v", w)
	}
}

// A bot that asks first still asks for a ticket turn's worker, which no task holds.
func TestATicketTurnsWorkerWaitsForStartOfABotThatAsks(t *testing.T) {
	h := Start(t, launchReady(""))
	p := h.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2, proto.CapBoard, proto.CapBoardComments)
	bot, home := startBot(p, h, "Watcher")
	p.Send(map[string]any{"type": "bot.update", "id": "bu", "botId": bot, "patch": map[string]any{"codeWork": "queued", "tickets": true, "newWork": "ask"}})
	waitBot(p, "the bot asking first", bot, func(b proto.BotInfo) bool { return b.NewWork == "ask" })
	p.Prompt(home, `mcp file_ticket {"title":"asked-ticket","prompt":"Wait."}`)
	ticket := filedTicket(p, "asked-ticket")
	p.WaitFor("the filing's end", turnEnd(home))
	fakeScript(t, h, "asked-ticket", `mcp delegate_task {"task":"asked-chore","title":"Tidy","project":"`+h.Repo+`"}`, "say asked")
	fakeScript(t, h, "asked-chore", "say done")
	p.Send(map[string]any{"type": "board.close", "id": "cl", "ticketId": ticket.ID})

	question := "Start a worker on “Tidy”?"
	card := p.WaitFor("the Start card", func(m Message) bool { return asked(m) && strings.Contains(m.Raw, question) })
	resolve(p, card, map[string]any{"decision": "allow", "answers": map[string]string{question: "Start"}})
	h.eventually("the worker done", func() bool { return workOf(p, home, "Tidy").Status == "completed" })
	if got := taskTitles(p, bot); len(got) != 0 {
		t.Errorf("tasks = %q", got)
	}
}

func filedTicket(p *Phone, title string) (ticket proto.Ticket) {
	p.t.Helper()
	p.WaitFor("the ticket "+title, func(m Message) bool {
		var b proto.Board
		if m.Type == "board" && json.Unmarshal([]byte(m.Raw), &b) == nil {
			for _, x := range b.Tickets {
				if x.Title == title {
					ticket = x
				}
			}
		}
		return ticket.ID != ""
	})
	return ticket
}

func taskTitles(p *Phone, bot string) []string {
	p.t.Helper()
	var titles []string
	all := []string{"planned", "working", "needs", "review", "approved", "closed"}
	for _, r := range work[proto.WorkList](p, "bottask.list", "", map[string]any{"botIds": []string{bot}, "states": all}).Rows {
		titles = append(titles, r.Title)
	}
	slices.Sort(titles)
	return titles
}
