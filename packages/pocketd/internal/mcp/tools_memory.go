package mcp

import (
	"context"
	"errors"
	"fmt"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
)

func init() { botToolLists = append(botToolLists, memoryTools) }

func memoryTools() []Tool {
	return []Tool{{Name: "remember", Group: "bots",
		Description: "Bots only. Save one fact to your memory: one line of at most 300 characters, short and current, no secrets. Your owner keeps or archives it; you read the facts they haven't archived in MEMORY.md at the start of every run. A fact you already have is not saved twice. Never write MEMORY.md yourself: pocketd rewrites it.",
		Schema:      `{"type":"object","properties":{"text":{"type":"string"}},"required":["text"]}`,
		Run:         remember}}
}

func remember(_ context.Context, c *Call) (any, error) {
	var a struct{ Text string }
	if err := c.args(&a); err != nil {
		return nil, err
	}
	b, run, err := callerRun(c)
	if err != nil {
		return nil, err
	}
	s, err := botStore(c)
	if err != nil {
		return nil, err
	}
	kind, label := factSource(s, run)
	f, added, err := s.Remember(b.ID, a.Text, kind, label, time.Now().UnixMilli())
	switch {
	case errors.Is(err, botstore.ErrBadFact):
		return nil, fail(orch.CodeInvalid, err.Error())
	case err != nil:
		return nil, err
	}
	return map[string]any{"id": f.ID, "remembered": added, "state": f.State}, nil
}

// factSource is where a fact the bot saves in run comes from: its Home chat, a run of one of its wakes or a worker of
// it, or another bot that handed it the job. A turn a ticket woke runs in the Home chat, so it reads as the chat.
func factSource(s *botstore.Store, run botstore.Run) (kind, label string) {
	switch run.Kind {
	case botstore.KindAutomation, botstore.KindWorker:
		t := time.UnixMilli(run.CreatedAt)
		return botstore.SourceRun, fmt.Sprintf("run %s %d:%02d", t.Format("Jan 2"), t.Hour(), t.Minute())
	case botstore.KindDelegated:
		if len(run.Chain) > 1 {
			if from, err := s.Bot(run.Chain[len(run.Chain)-2]); err == nil {
				return botstore.SourceBot, "from " + from.Name
			}
		}
	}
	return botstore.SourceChat, "home chat"
}
