//go:build !windows

package e2e

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"pocketd/internal/proto"
	"pocketd/internal/worktree"
)

func (p *Phone) summary(agent string) (proto.AgentSummary, bool) {
	p.t.Helper()
	all := p.list()
	if i := slices.IndexFunc(all, func(a proto.AgentSummary) bool { return a.ID == agent }); i >= 0 {
		return all[i], true
	}
	return proto.AgentSummary{}, false
}

// startThread has the bot in chat hand brief to a thread, and returns it once its report woke the chat.
func startThread(h *Harness, p *Phone, chat, title, brief string) proto.AgentSummary {
	p.t.Helper()
	args, _ := json.Marshal(map[string]any{"task": brief, "title": title})
	said := botSays(p, chat, "mcp delegate_task "+string(args))
	defer func() {
		if p.t.Failed() {
			p.t.Logf("said %s, then %+v", said, p.list())
		}
	}()
	var thread proto.AgentSummary
	h.eventually("the thread "+title, func() bool {
		for _, a := range p.list() {
			if a.Title == title {
				thread = a
			}
		}
		return thread.Delegation != nil && thread.Delegation.Status == "completed"
	})
	h.eventually("the chat to take the report", func() bool { s, _ := p.summary(chat); return s.Status == "done" })
	return thread
}

func (p *Phone) list() []proto.AgentSummary {
	p.t.Helper()
	p.Send(map[string]any{"type": "agent.list", "id": "agents"})
	var page struct {
		Agents []proto.AgentSummary `json:"agents"`
	}
	json.Unmarshal([]byte(p.WaitFor("agent.list", func(m Message) bool { return m.Type == "agent.list" && m.ID == "agents" }).Raw), &page)
	return page.Agents
}

// toolNames is what the Claude chat in terminal is sent for tools/list.
func toolNames(h *Harness, terminal string) string {
	h.t.Helper()
	url, auth := zoesOf(h.t, h, terminal)
	req, _ := http.NewRequest(http.MethodPost, url, strings.NewReader(`{"jsonrpc":"2.0","id":1,"method":"tools/list"}`))
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("Authorization", auth)
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		h.t.Fatal(err)
	}
	defer resp.Body.Close()
	raw, _ := io.ReadAll(resp.Body)
	return string(raw)
}

func promptError(p *Phone, agent, text string) string {
	p.t.Helper()
	p.Send(map[string]any{"type": "agent.prompt", "id": "refused?", "agentId": agent, "text": text})
	return p.WaitFor("an answer to the prompt", func(m Message) bool { return m.ID == "refused?" && (m.Type == "ack" || m.Type == "error") }).Code
}

func TestABotsThreadsWorkInTheirOwnWorktreesAndKnowTheBot(t *testing.T) {
	h := Start(t, launchReady(""))
	o := h.Owner(proto.CapBots)
	chat := startBot(o, map[string]any{"purpose": "Take bug reports", "project": h.Repo})
	held := holdersOf(t, h.cmd.Process.Pid)[0]
	// Its worktree starts from the project's default branch, whatever the user works on.
	if out, err := exec.Command("git", "-C", h.Repo, "-c", "user.name=e2e", "-c", "user.email=e2e@x", "checkout", "-q", "-b", "mine").CombinedOutput(); err != nil {
		t.Fatalf("%s", out)
	}
	if out, err := exec.Command("git", "-C", h.Repo, "-c", "user.name=e2e", "-c", "user.email=e2e@x", "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "mine").CombinedOutput(); err != nil {
		t.Fatalf("%s", out)
	}
	clean := startThread(h, o, chat, "Look around", "look around")
	dirty := startThread(h, o, chat, "Fix login", "put-file login.txt fixed")
	var list proto.ProjectList
	o.Send(map[string]any{"type": "project.list", "id": "projects"})
	json.Unmarshal([]byte(o.WaitFor("project.list", func(m Message) bool { return m.Type == "project.list" && m.ID == "projects" }).Raw), &list)
	project := list.Projects[0]
	for _, th := range []proto.AgentSummary{clean, dirty} {
		if th.BotID != scout || th.Parent != chat || th.Relationship != "subagent" || !strings.HasPrefix(th.Tree, h.Home) && !strings.Contains(th.Tree, "/wt/") || th.Branch != th.Worktree || th.ProjectID == "" || th.ProjectID != project.ID || project.Path != h.bots().Bots[0].Project {
			t.Fatalf("%+v", th)
		}
		if log, _ := exec.Command("git", "-C", th.Tree, "log", "--format=%s").Output(); string(log) != "init\n" {
			t.Fatalf("it starts from %q", log)
		}
		if listed := listedTrees(t, o, "trees"); slices.Contains(listed, th.Tree) || worktree.MadeAt(th.Tree) == 0 {
			t.Fatalf("the sidebar lists %v", listed)
		}
	}
	if soul := botSays(o, clean.ID, "soul"); !strings.Contains(soul, "one of your threads") || !strings.Contains(soul, "Take bug reports") {
		t.Fatalf("told %q", soul)
	}
	if note := botSays(o, clean.ID, "note"); !strings.Contains(note, "no note") {
		t.Fatalf("noted twice: %q", note)
	}
	botSays(o, dirty.ID, "all good")
	if note := botSays(o, clean.ID, "note"); !strings.Contains(note, `"Fix login" (threadId `+dirty.ID+`), idle, branch fix-login. Last said: "echo: all good"`) || strings.Contains(note, clean.ID) {
		t.Fatalf("noted %q", note)
	}
	if list := botSays(o, chat, "mcp zoes_thread_list {}"); !strings.Contains(list, clean.ID) || !strings.Contains(list, dirty.ID) {
		t.Fatalf("listed %q", list)
	}
	for _, refused := range []string{`create_threads {"threads":[{"prompt":"x"}]}`, `zoes_thread_launch {"prompt":"x"}`} {
		if said := botSays(o, chat, "mcp "+refused); !strings.Contains(said, "delegate_task") {
			t.Fatalf("%s: %q", refused, said)
		}
	}

	o.bot("thread.done", map[string]any{"agentId": clean.ID, "done": true})
	if done := h.bots().Done; !slices.Equal(done, []string{clean.ID}) {
		t.Fatalf("done %v", done)
	}
	if note := botSays(o, dirty.ID, "note"); strings.Contains(note, clean.ID) {
		t.Fatalf("a done thread is still told of: %q", note)
	}
	botSays(o, clean.ID, "one more thing")
	if done := h.bots().Done; len(done) != 0 {
		t.Fatalf("a message didn't open it again: %v", done)
	}

	// The main chat's end doesn't touch them.
	killHeld(h, held)
	if said := botSays(o, clean.ID, "still here"); !strings.Contains(said, "still here") {
		t.Fatalf("%q", said)
	}
	if past := botSays(o, chat, "history"); !strings.Contains(past, "delegate_task") {
		t.Fatalf("%q", past)
	}

	if got := botVerb(o, "thread.delete", map[string]any{"agentId": chat}); got.Code != proto.CodeUnknownBotThread {
		t.Fatal(got.Raw)
	}
	o.bot("thread.delete", map[string]any{"agentId": clean.ID})
	o.bot("thread.delete", map[string]any{"agentId": dirty.ID})
	h.eventually("the clean worktree to go", func() bool { _, err := os.Stat(clean.Tree); return os.IsNotExist(err) })
	if _, err := os.Stat(filepath.Join(dirty.Tree, "login.txt")); err != nil {
		t.Fatalf("uncommitted work is gone: %v", err)
	}
	asked := 0
	h.eventually("the kept worktree on the sidebar", func() bool {
		asked++
		return slices.Contains(listedTrees(t, o, "kept"+strconv.Itoa(asked)), dirty.Tree)
	})
	for _, th := range []proto.AgentSummary{clean, dirty} {
		if _, ok := o.summary(th.ID); ok {
			t.Fatalf("%s still runs", th.Title)
		}
	}
}

func TestACodexBotStartsThreadsToo(t *testing.T) {
	h := Start(t, launchReady(""))
	o := h.Owner(proto.CapBots)
	chat := startBot(o, map[string]any{"provider": "codex", "purpose": "Take bug reports", "project": h.Repo})
	if said := botSays(o, chat, `mcp remember {"action":"add","text":"The user likes herons"}`); !strings.Contains(said, "remembered") {
		t.Fatalf("%q", said)
	}
	th := startThread(h, o, chat, "Look around", "look around")
	if soul := botSays(o, th.ID, "soul"); th.Provider != "codex" || th.BotID != scout || worktree.MadeAt(th.Tree) == 0 || !strings.Contains(soul, "one of your threads") || !strings.Contains(soul, "Take bug reports") {
		t.Fatalf("%+v told %q", th, soul)
	}
}

func TestAPausedBotTakesNoMessage(t *testing.T) {
	h := Start(t, launchReady(""))
	o := h.Owner(proto.CapBots)
	chat := startBot(o, map[string]any{"project": h.Repo})
	th := startThread(h, o, chat, "Look around", "look around")
	o.bot("pause", map[string]any{"paused": true})
	for _, agent := range []string{chat, th.ID} {
		if code := promptError(o, agent, "hi"); code != proto.CodeBotPaused {
			t.Fatalf("got %q", code)
		}
		if _, ok := o.summary(agent); !ok {
			t.Fatal("pausing ended it")
		}
	}
	o.bot("pause", map[string]any{"paused": false})
	if said := botSays(o, chat, "hi"); !strings.Contains(said, "hi") {
		t.Fatalf("%q", said)
	}
}

func TestABotAndItsMainChatKeepTheSameSettings(t *testing.T) {
	h := Start(t, launchReady(""))
	o := h.Owner(proto.CapBots)
	chat := startBot(o, map[string]any{"purpose": "Take bug reports"})
	is := func(what string, ok func(b proto.Bot, s proto.AgentSummary) bool) {
		t.Helper()
		var b proto.Bot
		var s proto.AgentSummary
		deadline := time.Now().Add(10 * time.Second)
		for ; time.Now().Before(deadline); time.Sleep(50 * time.Millisecond) {
			b = h.bots().Bots[0]
			if s, _ = o.summary(chat); ok(b, s) {
				return
			}
		}
		t.Fatalf("%s: bot %+v, chat %+v", what, b, s)
	}
	botSays(o, chat, "remember the heron")
	o.bot("update", map[string]any{"model": "opus", "access": "edits"})
	is("the bot's settings reach its chat", func(b proto.Bot, s proto.AgentSummary) bool {
		return b.Model == "opus" && b.Access == "edits" && strings.Contains(s.Model, "opus") && s.Access == "edits"
	})
	o.Send(map[string]any{"type": "agent.settings", "id": "set", "agentId": chat, "model": "sonnet"})
	o.Send(map[string]any{"type": "agent.settings", "id": "set2", "agentId": chat, "access": "ask"})
	is("the chat's settings reach the bot", func(b proto.Bot, _ proto.AgentSummary) bool { return b.Model == "sonnet" && b.Access == "ask" })

	o.bot("update", map[string]any{"project": h.Repo, "provider": "codex"})
	is("the bot changes agent at once", func(b proto.Bot, s proto.AgentSummary) bool {
		return b.Provider == "codex" && b.Model == "" && b.Project == h.Repo && s.Provider == "claude"
	})
	if said := botSays(o, chat, "go on"); !strings.Contains(said, "remember the heron") {
		t.Fatalf("the other agent isn't handed the chat: %q", said)
	}
	if soul := botSays(o, chat, "soul"); !strings.Contains(soul, "Take bug reports") {
		t.Fatalf("told %q", soul)
	}
	is("its chat with the next message", func(b proto.Bot, s proto.AgentSummary) bool {
		return b.Provider == "codex" && s.Provider == "codex" && s.BotID == scout
	})
	if got := botVerb(o, "update", map[string]any{"provider": "pi"}); got.Code != proto.CodeBotInvalid {
		t.Fatal(got.Raw)
	}
}

func TestOnlyABotsSessionsHaveItsMemoryTool(t *testing.T) {
	h := Start(t, launchReady(""))
	o := h.Owner(proto.CapBots, proto.CapLaunch)
	chat := startBot(o, map[string]any{"project": h.Repo})
	one := startThread(h, o, chat, "One", `mcp remember {"action":"add","text":"from one"}`)
	startThread(h, o, chat, "Two", `mcp remember {"action":"add","text":"from two"}`)
	botSays(o, chat, `mcp remember {"action":"add","text":"from the chat"}`)
	if tools := toolNames(h, o.terminalOf(chat)); !strings.Contains(tools, `"remember"`) {
		t.Fatalf("%q", tools)
	}
	got := botVerb(o, "memory.get", nil)
	var memory proto.BotMemory
	json.Unmarshal([]byte(got.Raw), &memory)
	var texts []string
	for _, l := range memory.Lines {
		texts = append(texts, l.Text)
	}
	if !slices.Equal(texts, []string{"from one", "from two", "from the chat"}) || memory.Lines[0].AgentID != one.ID || memory.Lines[0].By != "bot" {
		t.Fatal(got.Raw)
	}
	if note := botSays(o, one.ID, "note"); !strings.Contains(note, "> from two") {
		t.Fatalf("noted %q", note)
	}
	o.bot("memory.undo", map[string]any{"lineId": memory.Lines[1].ID})
	if got := botVerb(o, "memory.get", nil); strings.Contains(got.Raw, "from two") {
		t.Fatal(got.Raw)
	}

	plain := chatBeside(h, o)
	if tools := toolNames(h, o.terminalOf(plain)); !strings.Contains(tools, "delegate_task") || strings.Contains(tools, "remember") {
		t.Fatalf("%q", tools)
	}
	for call, no := range map[string]string{`remember {"action":"add","text":"x"}`: "remembered", `tool_search {"query":"remember memory"}`: `"remember"`, `zoes_thread_list {"allProjects":true,"includeSubagents":true}`: chat, `zoes_thread_read {"threadId":"` + one.ID + `"}`: "from one"} {
		if said := botSays(o, plain, "mcp "+call); strings.Contains(said, no) {
			t.Errorf("%s: %q", call, said)
		}
	}
}

func TestABotsAutomationsRunInItsMainChat(t *testing.T) {
	h := Start(t, launchReady(""))
	o := h.Owner(proto.CapBots, proto.CapAutomations)
	chat := startBot(o, map[string]any{"project": h.Repo})
	a := draft(h, "check the issues")
	a["folder"], a["botId"] = "", scout
	if got := o.Automation("save", "s", map[string]any{"automation": a}); got.Type != "ack" {
		t.Fatal(got.Raw)
	}
	botSays(o, chat, `mcp schedule_task {"name":"From the bot","prompt":"look again","schedule":{"kind":"interval","everyMin":60}}`)
	autos := map[string]proto.Automation{}
	fresh := h.Owner(proto.CapBots, proto.CapAutomations)
	fresh.WaitFor("both automations", func(m Message) bool {
		for _, a := range m.Automations {
			autos[a.Name] = a
		}
		return len(autos) == 2
	})
	mine, its := autos["Morning review"], autos["From the bot"]
	if mine.BotID != scout || its.BotID != scout || its.CreatedBy != chat || its.Folder != "" || its.Access != "auto" {
		t.Fatalf("%+v", autos)
	}

	sessions := len(o.list())
	o.bot("update", map[string]any{"access": "edits"})
	o.Automation("run", "r", map[string]any{"automationId": mine.ID})
	run := o.WaitRun("the run to end", func(r proto.Run) bool { return r.AutomationID == mine.ID && r.Status == "succeeded" })
	if run.AgentID != chat || run.Access != "edits" || run.Summary != "echo: check the issues" || len(o.list()) != sessions {
		t.Fatalf("%+v with %d sessions, had %d", run, len(o.list()), sessions)
	}
	o.bot("pause", map[string]any{"paused": true})
	o.Automation("run", "r2", map[string]any{"automationId": its.ID})
	if run := o.WaitRun("the paused run", func(r proto.Run) bool { return r.AutomationID == its.ID && r.Status != "pending" }); run.Status != "skipped" || run.Why == "" {
		t.Fatalf("%+v", run)
	}
	if got := o.Automation("save", "s2", map[string]any{"automation": map[string]any{"name": "x", "prompt": "x", "provider": "claude", "folder": "", "botId": "bot-gone", "enabled": true, "schedule": a["schedule"]}}); got.Code != proto.CodeUnknownBot {
		t.Fatal(got.Raw)
	}
}

// overhear keeps every frame a client is sent.
func overhear(p *Phone) func() []string {
	var mu sync.Mutex
	var frames []string
	go func() {
		for {
			_, raw, err := p.ws.Read(context.Background())
			if err != nil {
				return
			}
			mu.Lock()
			frames = append(frames, string(raw))
			mu.Unlock()
		}
	}()
	return func() []string {
		mu.Lock()
		defer mu.Unlock()
		return slices.Clone(frames)
	}
}

func TestAClientThatDoesntKnowBotsNeverHearsOfOne(t *testing.T) {
	h := Start(t, launchReady(""), func(h *Harness) { h.resume = true })
	all := []string{proto.CapAutomations, proto.CapOrchestrator, proto.CapSubagents, proto.CapDelivery, proto.CapNames, proto.CapRetitle, proto.CapHost, proto.CapWorkspace,
		proto.CapWorktrees, proto.CapCheckpoints, proto.CapTerminal, proto.CapLaunch, proto.CapAccess, proto.CapSettings, proto.CapCommands, proto.CapRestore, proto.CapRegistry,
		proto.CapSessionMove, proto.CapShareWork, proto.CapPorts, proto.CapGit, proto.CapGitHub}
	old := h.Owner(all...)
	heard := overhear(old)
	phone := h.Paired(all...)
	phoneHeard := overhear(phone)

	o := h.Owner(append(all, proto.CapBots)...)
	chat := startBot(o, map[string]any{"project": h.Repo, "access": "ask"})
	o.Prompt(chat, "run ls")
	ask := o.WaitFor("the permission request", func(m Message) bool { return m.Type == "permission.request" && m.Request.AgentID == chat })
	late := h.Owner(all...)
	lateHeard := overhear(late)
	o.Send(map[string]any{"type": "agent.prompt", "id": "queued", "agentId": chat, "text": "and then", "queue": true})
	o.WaitFor("the queue", func(m Message) bool { return m.Type == "queue.update" && strings.Contains(m.Raw, "and then") })
	o.Send(map[string]any{"type": "permission.resolve", "id": "res", "requestId": ask.Request.RequestID, "decision": "allow"})
	o.WaitStatus(chat, "done")
	th := startThread(h, o, chat, "Look around", "look around")
	a := draft(h, "check the issues")
	a["folder"], a["botId"], a["name"] = "", scout, "Scouting"
	o.Automation("save", "s", map[string]any{"automation": a})
	var auto string
	h.Owner(proto.CapBots, proto.CapAutomations).WaitFor("the automation", func(m Message) bool {
		if len(m.Automations) > 0 {
			auto = m.Automations[0].ID
		}
		return auto != ""
	})
	o.Automation("run", "r", map[string]any{"automationId": auto})
	o.WaitRun("the run to end", func(r proto.Run) bool { return r.Status == "succeeded" })

	for _, m := range []map[string]any{
		{"type": "agent.list", "id": "list"},
		{"type": "agent.prompt", "id": "prompt", "agentId": chat, "text": "hi"},
		{"type": "agent.timeline", "id": "timeline", "agentId": th.ID},
		{"type": "automation.run", "id": "run", "automationId": auto},
		{"type": "automation.delete", "id": "delete", "automationId": auto},
		{"type": "agent.close", "id": "close", "agentId": th.ID},
	} {
		old.Send(m)
	}
	h.eventually("its answers", func() bool {
		return slices.ContainsFunc(heard(), func(f string) bool { return strings.Contains(f, `"id":"close"`) })
	})
	if _, ok := o.summary(th.ID); !ok {
		t.Fatal("it closed the thread")
	}
	h.Restart()
	o = h.Owner(proto.CapBots)
	h.eventually("both sessions back", func() bool {
		c, ok := o.summary(chat)
		x, there := o.summary(th.ID)
		return ok && there && c.BotID == scout && x.BotID == scout
	})
	after := h.Owner(all...)
	afterHeard := overhear(after)
	after.Send(map[string]any{"type": "agent.list", "id": "list"})
	botSays(o, chat, "hello again")
	o.bot("thread.delete", map[string]any{"agentId": th.ID})
	after.Send(map[string]any{"type": "agent.list", "id": "list2"})
	o.bot("delete", nil)
	time.Sleep(500 * time.Millisecond)
	for who, frames := range map[string][]string{"an older desktop": heard(), "one that came later": lateHeard(), "one that came after a restart": afterHeard(), "a phone": phoneHeard()} {
		if len(frames) < 3 {
			t.Fatalf("%s heard only %q", who, frames)
		}
		for _, f := range frames {
			for _, secret := range []string{scout, chat, th.ID, auto, ask.Request.RequestID, "Scouting", "and then"} {
				// What it asked about it knows already.
				if strings.Contains(f, secret) && !strings.Contains(f, `"type":"error"`) {
					t.Errorf("%s heard of %s: %.300s", who, secret, f)
				}
			}
		}
	}

	if list := h.bots(); len(list.Bots) != 0 {
		t.Fatalf("%+v", list)
	}
	if left := o.list(); len(left) != 0 {
		t.Fatalf("%+v", left)
	}
	if _, err := os.Stat(filepath.Join(h.Home, "bots", scout)); !os.IsNotExist(err) {
		t.Fatal(err)
	}
	fresh := h.Owner(proto.CapBots, proto.CapAutomations)
	if m := fresh.WaitFor("no automation", func(m Message) bool { return m.Type == "automations" }); len(m.Automations) != 0 || len(m.Runs) != 0 {
		t.Fatal(m.Raw)
	}
}
