package mcp

import (
	"context"
	"errors"
	"strings"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
)

func init() { botToolLists = append(botToolLists, createBotTools) }

const createBotNext = "It exists now and has your message; it greets the owner in its own chat, which doesn't show your message. Tell the owner in one line that you made it, then go on with your work."

func createBotTools() []Tool {
	return []Tool{
		{Name: "create_bot", Group: "bots",
			Description: "Bots only. Create a new bot when the owner asks for one: its name, its SOUL.md, any skills, and the first message you send it. The bot exists at once, on your harness, and its first turn reads your message, hidden from the owner, then greets the owner in its own chat. Changes no permission.",
			Schema: `{"type":"object","required":["name","soul","firstMessage"],"properties":{"name":{"type":"string"},` +
				`"soul":{"type":"string","description":"The new bot's SOUL.md: who it is, its job, and how it works."},` +
				`"skills":{"type":"array","items":{"type":"object","required":["name","body"],"properties":{"name":{"type":"string","description":"Folder name: lower-case letters, digits and dashes."},"body":{"type":"string","description":"The skill's SKILL.md."}}}},` +
				`"firstMessage":{"type":"string","description":"What it does on its first turn, as you'd brief a teammate: how to introduce itself to the owner, in which language, and what to ask them first."}}}`,
			Run: createBot},
	}
}

func createBot(_ context.Context, c *Call) (any, error) {
	var p struct {
		Name         string `json:"name"`
		Soul         string `json:"soul"`
		FirstMessage string `json:"firstMessage"`
		Skills       []struct {
			Name string `json:"name"`
			Body string `json:"body"`
		} `json:"skills"`
	}
	if err := c.args(&p); err != nil {
		return nil, err
	}
	if strings.TrimSpace(p.Name) == "" || strings.TrimSpace(p.Soul) == "" || strings.TrimSpace(p.FirstMessage) == "" {
		return nil, fail(orch.CodeInvalid, "A new bot needs a name, a soul and a first message")
	}
	s, err := botStore(c)
	if err != nil {
		return nil, err
	}
	id, err := callerBot(c)
	if err != nil {
		return nil, err
	}
	maker, err := s.Bot(id)
	if err != nil {
		return nil, err
	}
	skills := map[string][]byte{}
	for _, sk := range p.Skills {
		skills[sk.Name] = []byte(sk.Body)
	}
	b := botstore.Bot{Name: strings.TrimSpace(p.Name), Agent: maker.Agent, FirstRun: true,
		Brief: maker.Name + " made you and says:\n" + strings.TrimSpace(p.FirstMessage)}
	made, err := s.CreateBot(b, []byte(p.Soul), skills, time.Now().UnixMilli())
	if errors.Is(err, botstore.ErrNameTaken) {
		return nil, fail(orch.CodeInvalid, "A bot named "+b.Name+" already exists")
	}
	if err != nil {
		return nil, fail(orch.CodeInvalid, err.Error())
	}
	if err := c.Host.KickoffBot(made.ID); err != nil {
		return nil, err
	}
	return map[string]any{"botId": made.ID, "name": made.Name, "next": createBotNext}, nil
}
