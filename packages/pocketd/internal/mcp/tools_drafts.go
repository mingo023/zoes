package mcp

import (
	"cmp"
	"context"
	"errors"
	"strings"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
)

func init() { botToolLists = append(botToolLists, draftTools) }

// newBotProps are a proposed bot's fields, shared by propose_bot and a new member of propose_group.
const newBotProps = `"name":{"type":"string"},` +
	`"soul":{"type":"string","description":"The new bot's SOUL.md: who it is, its job, and how it works."},` +
	`"skills":{"type":"array","items":{"type":"object","required":["name","body"],"properties":{"name":{"type":"string","description":"Folder name: lower-case letters, digits and dashes."},"body":{"type":"string","description":"The skill's SKILL.md."}}}},` +
	`"connectors":{"type":"array","items":{"type":"string"},"description":"Names of the MCP servers it needs, such as Jira. Never a secret."}`

const draftNext = "Nothing exists until the owner accepts this proposal; they may edit or dismiss it, and it expires after 14 days. Tell the owner what you proposed and why, then go on with your work."

func draftTools() []Tool {
	return []Tool{
		{Name: "propose_bot", Group: "bots",
			Description: "Bots only. Propose a new bot to the owner: its name, soul, skills and the connectors it needs, and why. Makes a draft the owner edits and accepts; creates nothing and changes no permission.",
			Schema:      `{"type":"object","required":["name","soul","why"],"properties":{` + newBotProps + `,"why":{"type":"string","description":"Why the owner needs this bot, in a sentence or two."}}}`,
			Run:         proposeBot},
		{Name: "propose_group", Group: "bots",
			Description: "Bots only. Propose a group, led by you unless you name another member: existing bots by name and new bots by their draft, and why. Use it when the work splits into long-running roles. Makes a draft the owner edits and accepts; creates nothing and changes no permission.",
			Schema: `{"type":"object","required":["name","members","why"],"properties":{"name":{"type":"string"},` +
				`"members":{"type":"array","description":"Each member is an existing bot {\"bot\": name} or a new one {name, soul, skills, connectors}. You are a member even when left out.","items":{"type":"object","properties":{"bot":{"type":"string","description":"An existing bot, by name."},` + newBotProps + `}}},` +
				`"lead":{"type":"string","description":"A member's name; you when left out."},"why":{"type":"string","description":"Why the owner needs this group, in a sentence or two."}}}`,
			Run: proposeGroup},
	}
}

func proposeBot(_ context.Context, c *Call) (any, error) {
	var p struct {
		botstore.BotDraft
		Why string `json:"why"`
	}
	if err := c.args(&p); err != nil {
		return nil, err
	}
	s, bot, err := proposer(c, p.Why)
	if err != nil {
		return nil, err
	}
	d, err := s.ProposeBot(bot, p.BotDraft, p.Why, time.Now().UnixMilli())
	if err != nil {
		return nil, draftRefusal(err)
	}
	return draftReply(d), nil
}

// memberKey is the key a member of a proposed group gets from its name: lower case, runs of spaces as one dash.
func memberKey(name string) string { return strings.ToLower(strings.Join(strings.Fields(name), "-")) }

func proposeGroup(_ context.Context, c *Call) (any, error) {
	var p struct {
		Name    string `json:"name"`
		Members []struct {
			Bot string `json:"bot"`
			botstore.BotDraft
		} `json:"members"`
		Lead string `json:"lead"`
		Why  string `json:"why"`
	}
	if err := c.args(&p); err != nil {
		return nil, err
	}
	s, bot, err := proposer(c, p.Why)
	if err != nil {
		return nil, err
	}
	me, err := s.Bot(bot)
	if err != nil {
		return nil, fail(orch.CodeForbidden, "This bot can't be found, so it can't propose")
	}
	type named struct {
		m    botstore.DraftMember
		name string
	}
	var ms []named
	in := false
	for _, m := range p.Members {
		if m.Bot == "" {
			nb := m.BotDraft
			ms = append(ms, named{botstore.DraftMember{Bot: &nb}, nb.Name})
			continue
		}
		if m.Name != "" || m.Soul != "" {
			return nil, fail(orch.CodeInvalid, "A member is an existing bot (bot) or a new one (name and soul), not both")
		}
		b, err := s.BotByName(m.Bot)
		if err != nil {
			return nil, fail(orch.CodeNotFound, "No bot is called "+m.Bot+"; propose it as a new member with a name and a soul")
		}
		in = in || b.ID == bot
		ms = append(ms, named{botstore.DraftMember{BotID: b.ID}, b.Name})
	}
	if !in {
		ms = append([]named{{botstore.DraftMember{BotID: bot}, me.Name}}, ms...)
	}
	lead := cmp.Or(strings.TrimSpace(p.Lead), me.Name)
	g := botstore.GroupDraft{Name: p.Name}
	for _, x := range ms {
		x.m.Key = memberKey(x.name)
		if strings.EqualFold(strings.TrimSpace(x.name), lead) {
			g.Lead = x.m.Key
		}
		g.Members = append(g.Members, x.m)
	}
	if g.Lead == "" {
		return nil, fail(orch.CodeInvalid, "The lead "+lead+" isn't a member: name one of them, or leave lead out to lead yourself")
	}
	d, err := s.ProposeGroup(bot, g, p.Why, time.Now().UnixMilli())
	if err != nil {
		return nil, draftRefusal(err)
	}
	return draftReply(d), nil
}

// proposer is the store and the calling bot for a proposal, which must say why.
func proposer(c *Call, why string) (*botstore.Store, string, error) {
	s, err := botStore(c)
	if err != nil {
		return nil, "", err
	}
	bot, err := callerBot(c)
	if err != nil {
		return nil, "", err
	}
	if strings.TrimSpace(why) == "" {
		return nil, "", fail(orch.CodeInvalid, "Say why the owner needs this (why)")
	}
	return s, bot, nil
}

// draftReply is what the proposer learns: the draft's id and state, never its body back.
func draftReply(d botstore.Draft) map[string]any {
	return map[string]any{"draftId": d.ID, "status": d.Status,
		"expiresAt": time.UnixMilli(d.ExpiresAt).UTC().Format(time.RFC3339), "next": draftNext}
}

// draftRefusal is a refused proposal as the bot reads it: a member that is gone is not found, the rest invalid.
func draftRefusal(err error) error {
	if errors.Is(err, botstore.ErrUnknown) {
		return fail(orch.CodeNotFound, err.Error())
	}
	return fail(orch.CodeInvalid, err.Error())
}
