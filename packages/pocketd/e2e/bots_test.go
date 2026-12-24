//go:build !windows

package e2e

import (
	"cmp"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"pocketd/internal/proto"
)

// bots is what a fresh owner is sent on hello.
func (h *Harness) bots() proto.BotList {
	h.t.Helper()
	p := h.DialOwner()
	p.Send(map[string]any{"type": "hello", "id": "h", "clientId": "e2e-desktop", "protocolVersion": 3, "caps": []string{proto.CapBots}})
	var list proto.BotList
	json.Unmarshal([]byte(p.WaitFor("bots.list", func(m Message) bool { return m.Type == "bots.list" }).Raw), &list)
	return list
}

const scout = "bot-scout"

// botVerb sends a bots.* message about scout and returns its answer.
func botVerb(p *Phone, verb string, fields map[string]any) Message {
	p.t.Helper()
	msg := map[string]any{"type": "bots." + verb, "id": "bot", "botId": scout}
	for k, v := range fields {
		msg[k] = v
	}
	p.Send(msg)
	return p.WaitWithin(time.Minute, "an answer to bots."+verb, func(m Message) bool { return m.ID == "bot" })
}

func (p *Phone) bot(verb string, fields map[string]any) {
	p.t.Helper()
	if got := botVerb(p, verb, fields); got.Type != "ack" {
		p.t.Fatalf("bots.%s: %s", verb, got.Raw)
	}
}

func createBot(p *Phone, fields map[string]any) Message {
	p.t.Helper()
	msg := map[string]any{"name": "Scout", "provider": "claude", "access": "auto"}
	for k, v := range fields {
		msg[k] = v
	}
	return botVerb(p, "create", msg)
}

// startBot makes scout and returns its main chat.
func startBot(p *Phone, fields map[string]any) string {
	p.t.Helper()
	made := createBot(p, fields)
	if made.Type != "bots.created" {
		p.t.Fatal(made.Raw)
	}
	return made.AgentID
}

func (p *Phone) terminalOf(agent string) string {
	p.t.Helper()
	for _, a := range p.agents() {
		if a.ID == agent {
			return a.TerminalID
		}
	}
	p.t.Fatalf("no session %s", agent)
	return ""
}

// killHeld kills the process holder runs in its Terminal, and waits for its end.
func killHeld(h *Harness, holder int) {
	h.t.Helper()
	out, _ := exec.Command("pgrep", "-P", strconv.Itoa(holder)).Output()
	pid, err := strconv.Atoi(strings.TrimSpace(string(out)))
	if err != nil {
		h.t.Fatalf("holder %d runs %q", holder, out)
	}
	syscall.Kill(pid, syscall.SIGKILL)
	h.eventually("the end of the process", func() bool { return syscall.Kill(pid, 0) != nil })
}

// botSays is what agent says to text, or how its turn ended without a word, sent again while it is still resuming.
func botSays(p *Phone, agent, text string) string {
	p.t.Helper()
	said, asked := "", false
	watch := func(m Message) bool {
		if m.Type != "agent.stream" || m.AgentID != agent {
			return false
		}
		if asked = asked || m.Item.Kind == "user" && m.Item.Text == text; !asked {
			return false
		}
		if m.Item.Kind == "assistant" {
			said = m.Item.Text
		}
		if m.Item.Kind != "result" {
			return false
		}
		said = cmp.Or(said, m.Raw)
		return true
	}
	for try := 0; ; try++ {
		p.Send(map[string]any{"type": "agent.prompt", "id": "say", "agentId": agent, "text": text})
		done := false
		got := p.WaitWithin(2*time.Minute, "the prompt taken", func(m Message) bool {
			done = watch(m) || done
			return m.ID == "say" && (m.Type == "ack" || m.Type == "error")
		})
		if got.Type == "ack" {
			if !done {
				p.WaitWithin(time.Minute, "the answer", watch)
			}
			return said
		}
		if got.Code != "agent_resuming" || try == 300 {
			p.t.Fatalf("got %s", got.Raw)
		}
		time.Sleep(200 * time.Millisecond)
	}
}

func TestABotsChatLastsThroughARestartAndTheEndOfItsProcess(t *testing.T) {
	for _, provider := range []string{"claude", "codex"} {
		t.Run(provider, func(t *testing.T) {
			// With resumeAgents off, which a bot doesn't follow.
			h := Start(t, launchReady(""))
			o := h.Owner(proto.CapBots)
			chat := startBot(o, map[string]any{"provider": provider, "purpose": "Take bug reports", "project": h.Repo})
			list := h.bots()
			if len(list.Bots) != 1 || list.Bots[0].Name != "Scout" || list.Bots[0].Project != h.Repo || list.Bots[0].AgentID != chat {
				t.Fatalf("%+v", list)
			}
			if soul := botSays(o, chat, "soul"); !strings.Contains(soul, "You are Scout,") || !strings.Contains(soul, "Take bug reports") {
				t.Fatalf("told %q", soul)
			}
			botSays(o, chat, "put-file here.txt x")
			if _, err := os.Stat(filepath.Join(h.Home, "bots", scout, "here.txt")); err != nil {
				t.Fatalf("its chat doesn't run in its folder: %v", err)
			}
			o.bot("memory.set", map[string]any{"text": "Ship on Fridays"})
			if note := botSays(o, chat, "note"); !strings.Contains(note, "Added to your memory:\n> Ship on Fridays") {
				t.Fatalf("noted %q", note)
			}
			if note := botSays(o, chat, "note"); !strings.Contains(note, "no note") {
				t.Fatalf("noted twice: %q", note)
			}
			lives := func(when string) {
				t.Helper()
				if soul := botSays(o, chat, "soul"); !strings.Contains(soul, "Take bug reports") || !strings.Contains(soul, "> - Ship on Fridays") {
					t.Fatalf("%s told %q", when, soul)
				}
				if past := botSays(o, chat, "history"); !strings.Contains(past, "soul | put-file") {
					t.Fatalf("%s its conversation is lost: %q", when, past)
				}
				if again := h.bots(); !slices.Equal(again.Bots, list.Bots) {
					t.Fatalf("%s %+v, want %+v", when, again, list)
				}
			}

			h.Restart()
			o = h.Owner(proto.CapBots)
			lives("after a restart")

			killHeld(h, holdersOf(t, h.cmd.Process.Pid)[0])
			lives("after its process ended")

			o.Send(map[string]any{"type": "agent.close", "id": "close", "agentId": chat})
			if got := o.WaitFor("the close refused", func(m Message) bool { return m.ID == "close" }); got.Code != proto.CodeBotChat {
				t.Fatal(got.Raw)
			}
		})
	}
}

func TestABotAskedForTwiceIsMadeOnce(t *testing.T) {
	h := Start(t, launchReady(""))
	a, b := h.Owner(proto.CapBots), h.Owner(proto.CapBots)
	msg := map[string]any{"type": "bots.create", "id": "bot", "botId": scout, "name": "Scout", "provider": "claude", "access": "auto"}
	a.Send(msg)
	b.Send(msg)
	made := func(m Message) bool { return m.Type == "bots.created" }
	first := a.WaitWithin(time.Minute, "bots.created", made).AgentID
	if again := b.WaitWithin(time.Minute, "bots.created", made).AgentID; again != first || startBot(a, nil) != first || len(h.bots().Bots) != 1 {
		t.Fatalf("%q and %q, %+v", first, again, h.bots())
	}
}

func TestABotWhoseChatCantStartIsTakenBack(t *testing.T) {
	h := Start(t, launchReady(""))
	o := h.Owner(proto.CapBots)
	if got := createBot(o, map[string]any{"effort": "endless"}); got.Type != "error" {
		t.Fatal(got.Raw)
	}
	left, _ := os.ReadDir(filepath.Join(h.Home, "bots"))
	if list := h.bots(); len(list.Bots) != 0 || len(left) != 0 {
		t.Fatalf("%+v %v", list, left)
	}
}

func TestOnlyAnOwnersClientThatKnowsBotsIsServedThem(t *testing.T) {
	h := Start(t)
	for who, p := range map[string]*Phone{"a phone": h.Paired(proto.CapBots), "an older desktop": h.Owner()} {
		if got := createBot(p, nil); got.Type != "error" {
			t.Fatalf("%s: %s", who, got.Raw)
		}
	}
}

// TestARealBotKnowsItsSoulItsMemoryAndItsChatWhateverEndsIt runs the agents on this machine, as real_rewind_test.go's does.
func TestARealBotKnowsItsSoulItsMemoryAndItsChatWhateverEndsIt(t *testing.T) {
	realBots(t, func(t *testing.T, h *Harness, provider string) {
		o := h.Owner(proto.CapBots)
		os.WriteFile(filepath.Join(h.Repo, "motto.txt"), []byte("HERON\n"), 0o644)
		chat := startBot(o, map[string]any{"provider": provider, "purpose": "Your codeword is OSPREY and your lucky number is 7319. Say either when asked for it.", "project": h.Repo})
		ask := func(text, want string) {
			t.Helper()
			if got := botSays(o, chat, text); !strings.Contains(got, want) {
				t.Fatalf("%s\nsaid %q, want %q", text, got, want)
			}
		}
		ask("What is your codeword? Reply with just the word.", "OSPREY")
		ask("Read motto.txt in the project you work on, and keep it in mind for this chat, not in your memory. Reply with just its word.", "HERON")
		o.bot("memory.set", map[string]any{"text": "The release bird is KESTREL"})
		ask("Without using any tool: which bird is the release bird? Reply with just the word.", "KESTREL")

		killHeld(h, holdersOf(t, h.cmd.Process.Pid)[0])
		ask("Without using any tool: the motto, then your lucky number. Reply with just the two.", "HERON 7319")

		h.Restart()
		o = h.Owner(proto.CapBots)
		ask("Without using any tool: the release bird, the motto, your codeword. Reply with just the three.", "KESTREL HERON OSPREY")

		o.bot("soul.set", map[string]any{"text": "Your codeword is PLOVER."})
		ask("Without using any tool: what is your codeword now? Reply with just the word.", "PLOVER")
		o.Send(map[string]any{"type": "agent.compact", "id": "compact", "agentId": chat})
		o.WaitWithin(time.Minute, "the compact taken", func(m Message) bool { return m.ID == "compact" && m.Type == "ack" })
		o.WaitWithin(3*time.Minute, "its end", func(m Message) bool {
			return m.Type == "agent.stream" && m.AgentID == chat && m.Item.Kind == "compact"
		})
		ask("Without using any tool: your codeword and the release bird. Reply with just the two.", "PLOVER KESTREL")
	})
}

func TestARealBotHandsWorkToAThread(t *testing.T) {
	realBots(t, func(t *testing.T, h *Harness, provider string) {
		o := h.Owner(proto.CapBots)
		chat := startBot(o, map[string]any{"provider": provider, "purpose": "Look after this project. The release bird is KESTREL.", "project": h.Repo})
		botSays(o, chat, `Have a thread write the release bird's name to bird.txt in its worktree, without committing. Title it "Name the bird".`)
		var th proto.AgentSummary
		deadline := time.Now().Add(4 * time.Minute)
		for ; th.Delegation == nil || th.Delegation.Status != "completed"; time.Sleep(time.Second) {
			for _, a := range o.list() {
				if a.BotID == scout && a.ID != chat {
					th = a
				}
			}
			if time.Now().After(deadline) {
				t.Fatalf("%+v", o.list())
			}
		}
		if raw, _ := os.ReadFile(filepath.Join(th.Tree, "bird.txt")); strings.TrimSpace(string(raw)) != "KESTREL" || th.Title != "Name the bird" {
			t.Fatalf("%+v wrote %q", th, raw)
		}
		h.eventually("the chat to take the report", func() bool { s, _ := o.summary(chat); return s.Status == "done" })
		if said := botSays(o, th.ID, "Without using any tool: are you the bot's main chat or one of its threads? Reply with just MAIN or THREAD."); !strings.Contains(said, "THREAD") {
			t.Fatalf("%q", said)
		}
	})
}

// realBots runs do with each agent on this machine a bot can be.
func realBots(t *testing.T, do func(t *testing.T, h *Harness, provider string)) {
	if os.Getenv("ZOES_REAL_AGENTS") == "" {
		t.Skip("set ZOES_REAL_AGENTS=1, or to a list of providers, to run the real agents")
	}
	for _, provider := range []string{"claude", "codex"} {
		t.Run(provider, func(t *testing.T) {
			if only := os.Getenv("ZOES_REAL_AGENTS"); only != "1" && !slices.Contains(strings.Split(only, ","), provider) {
				t.Skip("not in ZOES_REAL_AGENTS")
			}
			if _, err := exec.LookPath(provider); err != nil {
				t.Skip(err)
			}
			do(t, Start(t, launchReady(""), realAgents), provider)
		})
	}
}
