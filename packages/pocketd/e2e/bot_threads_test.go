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

// startThread has the bot in chat hand brief to a thread, and returns its session once the main chat was told of it.
func startThread(h *Harness, p *Phone, chat, title, brief string) proto.AgentSummary {
	p.t.Helper()
	args, _ := json.Marshal(map[string]any{"brief": brief, "title": title})
	said := botSays(p, chat, "mcp bot_thread_start "+string(args))
	defer func() {
		if p.t.Failed() {
			p.t.Logf("said %s, then %+v", said, p.chat(""))
		}
	}()
	return reported(h, p, title, 10*time.Second)
}

// reported is the session of scout's thread title once the main chat took its report.
func reported(h *Harness, p *Phone, title string, wait time.Duration) proto.AgentSummary {
	p.t.Helper()
	for deadline := time.Now().Add(wait); time.Now().Before(deadline); time.Sleep(100 * time.Millisecond) {
		list := h.bots()
		i := slices.IndexFunc(list.Threads, func(t proto.BotThread) bool { return t.Title == title && t.AgentID != "" })
		if i < 0 {
			continue
		}
		t := list.Threads[i]
		inBot.Store(t.AgentID, t.ID)
		told := slices.ContainsFunc(p.chat(t.ID), func(m proto.BotMessage) bool { return m.Told })
		if s, _ := p.summary(list.Bots[0].AgentID); told && s.Status == "done" {
			thread, _ := p.summary(t.AgentID)
			return thread
		}
	}
	p.t.Fatalf("the main chat wasn't told of %s: %+v", title, p.chat(""))
	return proto.AgentSummary{}
}

func threadOf(agent string) string {
	id, _ := inBot.Load(agent)
	return id.(string)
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
	p.say("refused?", agent, text)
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
	clean := startThread(h, o, chat, "Look around", "note")
	dirty := startThread(h, o, chat, "Fix login", "put-file login.txt fixed")
	var list proto.ProjectList
	o.Send(map[string]any{"type": "project.list", "id": "projects"})
	json.Unmarshal([]byte(o.WaitFor("project.list", func(m Message) bool { return m.Type == "project.list" && m.ID == "projects" }).Raw), &list)
	project := list.Projects[0]
	for _, th := range []proto.AgentSummary{clean, dirty} {
		if th.BotID != scout || th.Parent != "" || th.Delegation != nil || !strings.HasPrefix(th.Tree, h.Home) && !strings.Contains(th.Tree, "/wt/") || th.Branch != th.Worktree || th.ProjectID == "" || th.ProjectID != project.ID || project.Path != h.bots().Bots[0].Project {
			t.Fatalf("%+v", th)
		}
		if log, _ := exec.Command("git", "-C", th.Tree, "log", "--format=%s").Output(); string(log) != "init\n" {
			t.Fatalf("it starts from %q", log)
		}
		if listed := listedTrees(t, o, "trees"); slices.Contains(listed, th.Tree) || worktree.MadeAt(th.Tree) == 0 {
			t.Fatalf("the sidebar lists %v", listed)
		}
	}
	if brief := o.chat(threadOf(clean.ID)); !slices.ContainsFunc(brief, func(m proto.BotMessage) bool {
		return strings.Contains(m.Text, "You are Scout.") && strings.Contains(m.Text, "> Take bug reports")
	}) {
		t.Fatalf("its brief came without the bot: %+v", brief)
	}
	if soul := botSays(o, clean.ID, "soul"); !strings.Contains(soul, "one of your threads") {
		t.Fatalf("told %q", soul)
	}
	if note := botSays(o, clean.ID, "note"); !strings.Contains(note, "no note") {
		t.Fatalf("noted twice: %q", note)
	}
	botSays(o, dirty.ID, "all good")
	if note := botSays(o, clean.ID, "note"); !strings.Contains(note, `"Fix login" (thread `+threadOf(dirty.ID)+`), idle, branch fix-login. Last said: "echo: all good"`) || strings.Contains(note, threadOf(clean.ID)) {
		t.Fatalf("noted %q", note)
	}
	if list := botSays(o, chat, "mcp bot_thread_list {}"); !strings.Contains(list, threadOf(clean.ID)) || !strings.Contains(list, threadOf(dirty.ID)) {
		t.Fatalf("listed %q", list)
	}
	for _, refused := range []string{`create_threads {"threads":[{"prompt":"x"}]}`, `zoes_thread_launch {"prompt":"x"}`, `delegate_task {"task":"x"}`} {
		if said := botSays(o, chat, "mcp "+refused); !strings.Contains(said, "bot_thread_start") {
			t.Fatalf("%s: %q", refused, said)
		}
	}

	done := func() (ids []string) {
		for _, t := range h.bots().Threads {
			if t.Done {
				ids = append(ids, t.ID)
			}
		}
		return ids
	}
	o.bot("thread.done", map[string]any{"threadId": threadOf(clean.ID), "done": true})
	if done := done(); !slices.Equal(done, []string{threadOf(clean.ID)}) {
		t.Fatalf("done %v", done)
	}
	if note := botSays(o, dirty.ID, "note"); strings.Contains(note, threadOf(clean.ID)) {
		t.Fatalf("a done thread is still told of: %q", note)
	}
	botSays(o, clean.ID, "one more thing")
	if done := done(); len(done) != 0 {
		t.Fatalf("a message didn't open it again: %v", done)
	}

	// The main chat's end doesn't touch them.
	killHeld(h, held)
	if said := botSays(o, clean.ID, "still here"); !strings.Contains(said, "still here") {
		t.Fatalf("%q", said)
	}
	if past := botSays(o, chat, "history"); !strings.Contains(past, "bot_thread_start") {
		t.Fatalf("%q", past)
	}

	if got := botVerb(o, "thread.delete", map[string]any{"threadId": chat}); got.Code != proto.CodeUnknownBotThread {
		t.Fatal(got.Raw)
	}
	o.bot("thread.delete", map[string]any{"threadId": threadOf(clean.ID)})
	o.bot("thread.delete", map[string]any{"threadId": threadOf(dirty.ID)})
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

func TestAThreadDeletedWhileItsWorktreeIsSetUpNeverStarts(t *testing.T) {
	setup, release := heldSetup(t)
	h := Start(t, launchReady(setup))
	o := h.Owner(proto.CapBots)
	chat := startBot(o, map[string]any{"project": h.Repo})
	botSays(o, chat, `mcp bot_thread_start {"title":"Look around","brief":"look around"}`)
	o.bot("thread.delete", map[string]any{"threadId": h.bots().Threads[0].ID})
	os.WriteFile(release, nil, 0o644)
	o.WaitFor("its agent's end", func(m Message) bool {
		return m.Type == "agent.update" && m.Agent.ID != chat && m.Agent.Status == "closed"
	})
	if list := o.list(); len(list) != 1 || list[0].ID != chat {
		t.Fatalf("%+v", list)
	}
}

func TestACodexBotStartsThreadsToo(t *testing.T) {
	h := Start(t, launchReady(""))
	o := h.Owner(proto.CapBots)
	chat := startBot(o, map[string]any{"provider": "codex", "purpose": "Take bug reports", "project": h.Repo})
	if said := botSays(o, chat, `mcp remember {"action":"add","text":"The user likes herons"}`); !strings.Contains(said, "remembered") {
		t.Fatalf("%q", said)
	}
	th := startThread(h, o, chat, "Look around", "note")
	if brief := o.chat(threadOf(th.ID)); !slices.ContainsFunc(brief, func(m proto.BotMessage) bool { return strings.Contains(m.Text, "> Take bug reports") }) {
		t.Fatalf("its brief came without the bot: %+v", brief)
	}
	if soul := botSays(o, th.ID, "soul"); th.Provider != "codex" || th.BotID != scout || worktree.MadeAt(th.Tree) == 0 || !strings.Contains(soul, "one of your threads") {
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
	if noted := codexPrompts(t, h); strings.Count(noted, "You are Scout.") != 1 || !strings.Contains(noted, `\u003e Take bug reports`) {
		t.Fatalf("the other agent was told %s", noted)
	}
	is("its chat with the next message", func(b proto.Bot, s proto.AgentSummary) bool {
		return b.Provider == "codex" && s.Provider == "codex" && s.BotID == scout
	})
	if got := botVerb(o, "update", map[string]any{"provider": "pi"}); got.Code != proto.CodeBotInvalid {
		t.Fatal(got.Raw)
	}
}

// codexPrompts are the threads the fake codex keeps, with all they were sent.
func codexPrompts(t *testing.T, h *Harness) string {
	t.Helper()
	files, _ := filepath.Glob(filepath.Join(h.Home, ".codex-fake", "*.json"))
	var all strings.Builder
	for _, f := range files {
		raw, _ := os.ReadFile(f)
		all.Write(raw)
	}
	return all.String()
}

func TestOnlyABotsSessionsHaveItsMemoryTool(t *testing.T) {
	h := Start(t, launchReady(""))
	o := h.Owner(proto.CapBots, proto.CapLaunch)
	chat := startBot(o, map[string]any{"project": h.Repo})
	one := startThread(h, o, chat, "One", `mcp remember {"action":"add","text":"from one"}`)
	startThread(h, o, chat, "Two", `mcp remember {"action":"add","text":"from two"}`)
	botSays(o, chat, `mcp remember {"action":"add","text":"from the chat"}`)
	if tools := toolNames(h, o.terminalOf(chat)); !strings.Contains(tools, `"remember"`) || !strings.Contains(tools, `"bot_thread_start"`) || strings.Contains(tools, `"delegate_task"`) {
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
	if tools := toolNames(h, one.TerminalID); !strings.Contains(tools, `"bot_thread_send"`) || strings.Contains(tools, `"bot_thread_start"`) || !strings.Contains(tools, `"delegate_task"`) {
		t.Fatalf("a thread has %q", tools)
	}
	if note := botSays(o, one.ID, "note"); !strings.Contains(note, "> from two") {
		t.Fatalf("noted %q", note)
	}
	o.bot("memory.undo", map[string]any{"lineId": memory.Lines[1].ID})
	if got := botVerb(o, "memory.get", nil); strings.Contains(got.Raw, "from two") {
		t.Fatal(got.Raw)
	}

	plain := chatBeside(h, o)
	if tools := toolNames(h, o.terminalOf(plain)); !strings.Contains(tools, "delegate_task") || strings.Contains(tools, "remember") || strings.Contains(tools, "bot_thread") {
		t.Fatalf("%q", tools)
	}
	for call, no := range map[string]string{`bot_thread_list {}`: "threads", `remember {"action":"add","text":"x"}`: "remembered", `tool_search {"query":"remember memory"}`: `"remember"`, `zoes_thread_list {"allProjects":true,"includeSubagents":true}`: chat, `zoes_thread_read {"threadId":"` + one.ID + `"}`: "from one"} {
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
	if m := o.chat(""); !slices.ContainsFunc(m, func(m proto.BotMessage) bool {
		return m.From == proto.FromAutomation && m.Text == "check the issues" && m.Title == "Morning review"
	}) {
		t.Fatalf("the chat doesn't show what the automation asked: %+v", m)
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
	o.say("ls", chat, "run ls")
	ask := o.WaitFor("the permission request", func(m Message) bool { return m.Type == "permission.request" && m.Request.AgentID == chat })
	late := h.Owner(all...)
	lateHeard := overhear(late)
	o.say("queued", chat, "and then")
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
	o.bot("thread.delete", map[string]any{"threadId": threadOf(th.ID)})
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

func TestABotsChatIsItsOwnAndLastsWhateverBecomesOfItsSession(t *testing.T) {
	h := Start(t, launchReady(""))
	o := h.Owner(proto.CapBots)
	chat := startBot(o, map[string]any{"project": h.Repo})
	botSays(o, chat, "hello")
	h.eventually("the answer in the chat", func() bool { return len(o.chat("")) == 2 })
	th := startThread(h, o, chat, "Look around", "look around")
	texts := func(thread string) (out []string) {
		for _, m := range o.chat(thread) {
			if m.Kind == proto.SaysText {
				out = append(out, m.From+": "+m.Text)
			}
		}
		return out
	}
	if got := texts(threadOf(th.ID)); !slices.Equal(got, []string{"main: look around", "bot: echo: look around"}) {
		t.Fatalf("%q", got)
	}
	if got := texts(""); !slices.Equal(got[:2], []string{"user: hello", "bot: echo: hello"}) || !slices.Contains(got, "bot: echo: look around") {
		t.Fatalf("%q", got)
	}
	o.Send(map[string]any{"type": "agent.prompt", "id": "past", "agentId": chat, "text": "past the bot"})
	if got := o.WaitFor("the prompt refused", func(m Message) bool { return m.ID == "past" }); got.Code != proto.CodeBotChat {
		t.Fatal(got.Raw)
	}
	h.Restart()
	o = h.Owner(proto.CapBots)
	botSays(o, chat, "back")
	h.eventually("everything said, once", func() bool {
		said := o.chat("")
		var ids []string
		for _, m := range said {
			ids = append(ids, m.ID)
		}
		slices.Sort(ids)
		got := texts("")
		return len(slices.Compact(ids)) == len(said) && slices.Contains(got, "user: hello") && slices.Contains(got, "bot: echo: look around") &&
			slices.ContainsFunc(got, func(m string) bool { return strings.HasPrefix(m, "bot: echo: From Zoes") }) && got[len(got)-1] == "bot: echo: back"
	})
}

func TestAThreadsQuestionIsAnsweredFromTheMainChat(t *testing.T) {
	h := Start(t, launchReady(""))
	o := h.Owner(proto.CapBots)
	chat := startBot(o, map[string]any{"project": h.Repo})
	botSays(o, chat, `mcp bot_thread_start {"title":"Parser","brief":"ask Which parser?"}`)
	asked := func() (m proto.BotMessage) {
		for _, m := range o.chat("") {
			if m.Kind == proto.SaysAsk {
				return m
			}
		}
		return m
	}
	h.eventually("the question in the main chat", func() bool { return asked().Ask != nil })
	ask := asked()
	if ask.Closed || !ask.Main || ask.ThreadID == "" {
		t.Fatalf("%+v", ask)
	}
	o.Send(map[string]any{"type": "permission.resolve", "id": "res", "requestId": ask.Ask.RequestID, "decision": "allow", "answers": map[string]string{"Which parser?": "Pratt"}})
	reported(h, o, "Parser", 10*time.Second)
	if m := asked(); !m.Closed || m.Answer == nil || m.Answer.Answers["Which parser?"] != "Pratt" {
		t.Fatalf("%+v", m)
	}
}
