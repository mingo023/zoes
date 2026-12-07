package mcp

import (
	"context"
	"errors"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
)

func init() { botToolLists = append(botToolLists, setupTools) }

func setupTools() []Tool {
	return []Tool{{Name: "bot_setup_done", Group: "bots",
		Description: "Bots only. End your first-run setup: soul is your new SOUL.md in full, rewritten from what you learned in your first chats. " +
			"Its first line is your job in one sentence, shown to other bots beside your name. Call it once, after the setup steps; your next turns no longer carry the first-run rules.",
		Schema: `{"type":"object","required":["soul"],"properties":{"soul":{"type":"string","description":"Your whole new SOUL.md: who you are, your job, how you work. First line: your job in one sentence."}}}`,
		Run:    setupDone}}
}

func setupDone(_ context.Context, c *Call) (any, error) {
	var p struct {
		Soul string `json:"soul"`
	}
	if err := c.args(&p); err != nil {
		return nil, err
	}
	if err := botstore.CheckSoul(p.Soul); err != nil {
		return nil, fail(orch.CodeInvalid, err.Error())
	}
	s, err := botStore(c)
	if err != nil {
		return nil, err
	}
	bot, err := callerBot(c)
	if err != nil {
		return nil, err
	}
	switch _, err := s.FinishSetup(bot, p.Soul); {
	case errors.Is(err, botstore.ErrSetupDone):
		return nil, fail(orch.CodeConflict, "Your first-run setup is already done; edit SOUL.md in your folder to change your soul")
	case errors.Is(err, botstore.ErrUnknown):
		return nil, fail(orch.CodeNotFound, "Your bot is gone")
	case err != nil:
		return nil, err
	}
	return map[string]any{"done": true, "next": "Setup is done. Tell the owner in one line, then go on with your work."}, nil
}
