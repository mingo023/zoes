//go:build unix

package e2e

import (
	"fmt"
	"slices"
	"syscall"
	"testing"
	"time"

	"pocketd/internal/orch"
	"pocketd/internal/state"
)

// loseEntries strips the agents from terminals.json. Only while pocketd is down.
func (h *Harness) loseEntries() {
	h.t.Helper()
	f, err := state.Load(state.Path(h.Home))
	if err != nil {
		h.t.Fatal(err)
	}
	for i, e := range f.Terminals {
		f.Terminals[i] = state.Terminal{TerminalID: e.TerminalID, LaunchDir: e.LaunchDir, Cols: e.Cols, Rows: e.Rows}
	}
	if err := state.Save(state.Path(h.Home), f); err != nil {
		h.t.Fatal(err)
	}
}

func (h *Harness) onlyListed(want ...string) {
	h.t.Helper()
	slices.Sort(want)
	p := h.Owner()
	h.eventually(fmt.Sprintf("only %q listed", want), func() bool { return slices.Equal(listed(p), want) })
	time.Sleep(2 * time.Second)
	if got := listed(p); !slices.Equal(got, want) {
		h.t.Fatalf("listed %q, want %q", got, want)
	}
}

func (h *Harness) goesOn(id string) {
	h.t.Helper()
	p := h.Owner()
	h.eventually("the session takes a prompt", func() bool {
		p.Prompt(id, "after")
		return p.WaitFor("the prompt's answer", func(m Message) bool {
			return m.ID == "prompt-after" && (m.Type == "ack" || m.Type == "error")
		}).Type == "ack"
	})
	h.eventually("the reply after the restart", func() bool { return hasReply(p, id, "after") })
	if n := countOf(timelineOf(p, id), "assistant echo: before"); n != 1 {
		h.t.Fatalf("%s shows the reply before the restart %d times", id, n)
	}
}

func TestAnAgentWhoseSavedEntryIsGoneKeepsItsSession(t *testing.T) {
	h, phone, _, chat := chatClaude(t, func(h *Harness) { h.resume = true })
	create(phone, "r2", inRepo(h, map[string]any{}))
	created := reply(phone, "agent.created", "error")
	if created.Type != "agent.created" {
		t.Fatalf("got %s", created.Raw)
	}
	inTerm := created.AgentID
	h.WaitScreen(created.TerminalID, "fake claude ready")
	for _, id := range []string{chat, inTerm} {
		phone.Prompt(id, "before")
		h.eventually("the reply", func() bool { return hasReply(phone, id, "before") })
	}

	h.Stop(syscall.SIGKILL)
	h.loseEntries()
	for range 2 {
		h.up()
		h.onlyListed(chat, inTerm)
		h.Stop(syscall.SIGTERM)
	}
	h.up()

	h.goesOn(chat)
	h.goesOn(inTerm)
}

func TestACodexWhoseSavedEntryIsGoneKeepsItsSession(t *testing.T) {
	h, phone, _, chat := chatCodex(t, nil, func(h *Harness) { h.resume = true })
	phone.Prompt(chat, "before")
	h.eventually("the reply", func() bool { return hasReply(phone, chat, "before") })

	h.Stop(syscall.SIGKILL)
	h.loseEntries()
	h.up()

	h.onlyListed(chat)
	h.goesOn(chat)
}

// What a pocketd that lost the entry leaves: the session closed, and an empty one in its Terminal per restart.
func TestAnAgentLeftWithAnEmptySessionGetsItsOwnBack(t *testing.T) {
	h, phone, term, chat := chatClaude(t, func(h *Harness) { h.resume = true })
	phone.Prompt(chat, "before")
	h.eventually("the reply", func() bool { return hasReply(phone, chat, "before") })
	h.Stop(syscall.SIGKILL)
	h.loseEntries()
	store, err := orch.Open(h.Home)
	if err != nil {
		t.Fatal(err)
	}
	// The restart that lost it came well after the agent started.
	now := time.Now().Add(time.Minute).UnixMilli()
	err = store.Tx(func(tx *orch.Tx) error {
		if _, err := tx.Exec(`UPDATE sessions SET status = 'closed', closed_at = ?, saved = '' WHERE id = ?`, now, chat); err != nil {
			return err
		}
		_, err := tx.Exec(`INSERT INTO sessions (id, agent, terminal, chat, status, created_at, updated_at, closed_at) VALUES
			('empty-1', 'claude', ?1, 1, 'closed', ?2 + 1, ?2, ?2 + 2), ('empty-2', 'claude', ?1, 1, 'idle', ?2 + 3, ?2, 0)`, term, now)
		return err
	})
	store.Close()
	if err != nil {
		t.Fatal(err)
	}

	h.up()

	h.onlyListed(chat)
	h.goesOn(chat)
}

func TestAnAgentDoesntGetTheSessionOfOneThatEndedBeforeItInItsTerminal(t *testing.T) {
	h := Start(t)
	phone := h.Owner()
	// Without its plugin the second claude names no conversation, as in a folder the user hasn't trusted. The trailing
	// true keeps sh from exec'ing it, which would give it sh's start time.
	term := h.Spawn("sh", "-c", `(echo before; sleep 1) | claude; CLAUDE_CODE_PLUGIN_DIRS= claude; true`)
	first := phone.WaitFor("the first claude's session", func(m Message) bool {
		return m.Type == "agent.update" && m.Agent.TerminalID == term && m.Agent.ProviderSessionID != ""
	}).Agent.ID
	h.eventually("the second claude's session", func() bool {
		got := listed(phone)
		return len(got) == 1 && got[0] != first
	})
	h.eventually("the first session's entry gone", func() bool {
		f, _ := state.Load(state.Path(h.Home))
		return len(f.Terminals) == 1 && f.Terminals[0].AgentID == ""
	})

	h.Stop(syscall.SIGKILL)
	h.up()

	again := h.Owner()
	h.eventually("a session for the second claude", func() bool { return len(listed(again)) == 1 })
	if got := listed(again); got[0] == first {
		t.Fatalf("the second claude took the first one's session %s", first)
	}
}
