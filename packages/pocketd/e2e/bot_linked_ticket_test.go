//go:build unix

package e2e

import (
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"syscall"
	"testing"

	"pocketd/internal/proto"
)

func openCall(title string) string {
	return `mcp bot_task_open {"title":"` + title + `","request":"Look"}`
}

// movedBot is a bot that filed a ticket per title here and was then moved to a linked computer: theirs is its Home
// chat's id there.
func movedBot(t *testing.T, mac *Harness, titles ...string) (phone *Phone, bot, home, theirs string, tickets []proto.Ticket) {
	t.Helper()
	phone = mac.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBoard, proto.CapBoardComments)
	bot, here := startBot(phone, mac, "Watcher")
	phone.Send(map[string]any{"type": "bot.update", "id": "bu", "botId": bot, "patch": map[string]any{"codeWork": "queued", "tickets": true}})
	for _, title := range titles {
		phone.Prompt(here, `mcp file_ticket {"title":"`+title+`","prompt":"Wait."}`)
		tickets = append(tickets, filedTicket(phone, title))
		phone.WaitFor("the filing's end", turnEnd(here))
	}
	b := moveBot(phone, bot, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") })
	_, theirs, _ = strings.Cut(b.HomeAgentID, "/")
	return phone, bot, b.HomeAgentID, theirs, tickets
}

// saidThere waits for the end of the turn of id that says text.
func saidThere(h *Harness, p *Phone, id, text string) {
	h.eventually("the end of the turn that says "+text, func() bool {
		items := scriptedItems(p, id)
		i := slices.IndexFunc(items, func(it proto.Item) bool { return it.Kind == "assistant" && it.Text == text })
		return i >= 0 && slices.ContainsFunc(items[i:], func(it proto.Item) bool { return it.Kind == "result" })
	})
}

func refusals(t *testing.T, p *Phone, id string) (refused int) {
	t.Helper()
	for _, it := range scriptedItems(p, id) {
		if it.Kind != "tool" {
			continue
		}
		t.Logf("%s %s %.200s", it.Call.Name, it.Call.Status, output(*it.Call))
		if strings.Contains(output(*it.Call), "which opens no task") {
			refused++
		}
	}
	return refused
}

// A bot's ticket turn opens no task on the linked computer either, where the wake arrives as a prompt from this one,
// nor does the turn its worker there wakes. The owner's turns there open tasks as before, sent from either computer.
func TestAMovedBotsTicketTurnOpensNoTaskOnTheLinkedComputer(t *testing.T) {
	mac, host := linkedHost(t)
	phone, bot, home, theirs, tickets := movedBot(t, mac, "moved-ticket")
	there := host.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)

	hostScript(t, host, "moved-ticket", openCall("From the ticket"),
		`mcp delegate_task {"task":"night-chore","title":"Tidy","project":"`+host.Repo+`"}`, "say night-done")
	hostScript(t, host, "night-chore", "say chore-report")
	hostScript(t, host, "chore-report", openCall("From the report"), "say report-done")
	phone.Send(map[string]any{"type": "board.close", "id": "cl", "ticketId": tickets[0].ID})
	saidThere(host, there, theirs, "night-done")
	saidThere(host, there, theirs, "report-done")

	phone.Prompt(home, openCall("Owner from here"))
	host.eventually("the task of the owner's turn sent from here", func() bool { return slices.Contains(taskTitles(there, bot), "Owner from here") })
	// Only the parent's pocketd can say a prompt is about a ticket.
	there.Send(map[string]any{"type": "agent.prompt", "id": "claimed", "agentId": theirs, "text": openCall("Owner there"), "aboutTicket": true})
	host.eventually("the task of the owner's turn there", func() bool { return slices.Contains(taskTitles(there, bot), "Owner there") })

	if n := refusals(t, there, theirs); n != 2 {
		t.Errorf("bot_task_open was refused %d times, want 2", n)
	}
	// A start adopts delegations no task holds.
	host.Stop(syscall.SIGTERM)
	host.up()
	there = host.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
	if got := taskTitles(there, bot); !slices.Equal(got, []string{"Owner from here", "Owner there"}) {
		t.Errorf("tasks = %q; want only the owner's two", got)
	}
}

// A hand-off a ticket turn makes to a bot on the linked computer is answered, also when it waited for the owner's turn
// there, and neither the turn that answers it nor the one its answer wakes here opens a task.
func TestAHandOffFromATicketTurnToABotOnALinkedHostIsAnsweredAndOpensNoTask(t *testing.T) {
	mac, host := linkedHost(t)
	phone := mac.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2, proto.CapBoard, proto.CapBoardComments)
	lead, here := startBot(phone, mac, "Lead")
	phone.Send(map[string]any{"type": "bot.update", "id": "bu", "botId": lead, "patch": map[string]any{"codeWork": "queued", "tickets": true}})
	phone.Prompt(here, `mcp file_ticket {"title":"lead-ticket","prompt":"Wait."}`)
	ticket := filedTicket(phone, "lead-ticket")
	phone.WaitFor("the filing's end", turnEnd(here))
	builder := createBot(phone, mac, "Builder")
	b := moveBot(phone, builder, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") })
	_, theirs, _ := strings.Cut(b.HomeAgentID, "/")
	there := host.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)

	fakeScript(t, mac, "lead-ticket", `mcp delegate_task {"task":"greet-chore","title":"Greet","bot":"Builder"}`, "say handed")
	fakeScript(t, mac, "answer-report", openCall("From the answer"), "say heard")
	hostScript(t, host, "owner-hold", "await owner-go", "say held-done")
	hostScript(t, host, "greet-chore", openCall("From the hand-off"), "say answer-report")
	there.Prompt(theirs, "Do owner-hold")
	there.WaitStatus(theirs, "working")
	phone.Send(map[string]any{"type": "board.close", "id": "cl", "ticketId": ticket.ID})
	n := 0
	mac.eventually("the hand-off waiting for that turn", func() bool {
		n++
		id := fmt.Sprintf("q-%d", n)
		phone.Send(map[string]any{"type": "queue.list", "id": id, "agentId": b.HomeAgentID})
		return strings.Contains(phone.WaitFor("the queue", func(m Message) bool { return m.ID == id }).Raw, "greet-chore")
	})
	if err := os.WriteFile(filepath.Join(host.UserHome(), "owner-go"), nil, 0o600); err != nil {
		t.Fatal(err)
	}
	mac.eventually("the hand-off's answer", func() bool {
		return slices.ContainsFunc(delegationsOf(phone, here), func(d proto.Delegation) bool {
			return d.Title == "Greet" && d.Status == "completed" && strings.Contains(d.Summary, "answer-report")
		})
	})
	saidThere(mac, phone, here, "heard")

	if got := taskTitles(there, builder); len(got) != 0 {
		t.Errorf("the linked bot's tasks = %q; want none", got)
	}
	if refused := refusals(t, there, theirs); refused != 1 {
		t.Errorf("bot_task_open was refused %d times there, want 1", refused)
	}
	if got := taskTitles(phone, lead); len(got) != 0 {
		t.Errorf("the sender's tasks = %q; want none", got)
	}
}

// linkTo is a second connection from the parent's pocketd, for what its own queue would otherwise hold back.
func linkTo(host *Harness) *Phone {
	p := host.DialOwner()
	p.Send(map[string]any{"type": "hello", "id": "h", "clientId": "pocketd-host-link", "protocolVersion": 3})
	p.WaitFor("hello.ok", func(m Message) bool { return m.Type == "hello.ok" })
	return p
}

// A ticket's wake that waits behind a turn on the linked computer is still one after its pocketd restarts, and arrives
// once, whether this computer holds it meanwhile or the one it was sent to.
func TestATicketWakeWaitingForALinkedComputerOpensNoTaskAfterARestart(t *testing.T) {
	mac, host := linkedHost(t)
	phone, bot, home, theirs, tickets := movedBot(t, mac, "late-ticket")
	there := host.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
	restartAndRelease := func(release string) {
		t.Helper()
		host.Stop(syscall.SIGTERM)
		host.up()
		there = host.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
		if err := os.WriteFile(filepath.Join(host.UserHome(), release), nil, 0o600); err != nil {
			t.Fatal(err)
		}
	}
	queued := func(p *Phone, h *Harness, id, text string) {
		n := 0
		h.eventually(text+" queued", func() bool {
			n++
			req := fmt.Sprintf("q-%s-%d", text, n)
			p.Send(map[string]any{"type": "queue.list", "id": req, "agentId": id})
			return strings.Contains(p.WaitFor("the queue", func(m Message) bool { return m.ID == req }).Raw, text)
		})
	}

	hostScript(t, host, "owner-hold", "await owner-go", openCall("Owner first"), "say held-done")
	hostScript(t, host, "late-ticket", openCall("From late"), "say late-done")
	phone.Prompt(home, "Do owner-hold")
	there.WaitStatus(theirs, "working")
	phone.Send(map[string]any{"type": "board.close", "id": "cl", "ticketId": tickets[0].ID})
	queued(phone, mac, home, "late-ticket")
	restartAndRelease("owner-go")
	saidThere(host, there, theirs, "late-done")

	hostScript(t, host, "second-hold", "await second-go", "say second-done")
	hostScript(t, host, "sent-ticket", openCall("From sent"), "say sent-done")
	there.Prompt(theirs, "Do second-hold")
	there.WaitStatus(theirs, "working")
	link := linkTo(host)
	link.Send(map[string]any{"type": "agent.prompt", "id": "sent", "agentId": theirs, "text": "Do sent-ticket", "aboutTicket": true})
	queued(there, host, theirs, "sent-ticket")
	restartAndRelease("second-go")
	saidThere(host, there, theirs, "sent-done")

	if got := taskTitles(there, bot); !slices.Equal(got, []string{"Owner first"}) {
		t.Errorf("tasks = %q; want only the owner's", got)
	}
	if n := refusals(t, there, theirs); n != 2 {
		t.Errorf("bot_task_open was refused %d times, want 2", n)
	}
	woken := map[string]int{}
	for _, it := range scriptedItems(there, theirs) {
		for _, name := range []string{"late-ticket", "sent-ticket"} {
			if it.Kind == "user" && strings.Contains(it.Text, name) {
				woken[name]++
			}
		}
	}
	if woken["late-ticket"] != 1 || woken["sent-ticket"] != 1 {
		t.Errorf("the prompts reached the chat %v times", woken)
	}
}
