package proto

import "pocketd/internal/botstore"

// CapBotsV2 gates bot.list and group.list, the generic bots' read side. bots.v1 (the team verbs and team.list) keeps
// working beside it for the shipped desktop.
const CapBotsV2 = "bots.v2"

// The error codes a hand-off between bots is refused with.
const (
	CodeNotAMember   = botstore.CodeNotAMember
	CodeChainTooDeep = botstore.CodeChainTooDeep
	CodeChainLoop    = botstore.CodeChainLoop
)

// BotInfo is a bot as clients see it. Project is the project's path, "" for a bot of no project; Access is its mode
// (ask, edits, auto, full); TerminalID its home chat.
type BotInfo struct {
	ID             string `json:"id"`
	Name           string `json:"name"`
	Project        string `json:"project,omitempty"`
	Template       string `json:"template,omitempty"`
	Model          string `json:"model,omitempty"`
	Effort         string `json:"effort,omitempty"`
	Access         string `json:"access"`
	GitHubIdentity string `json:"githubIdentity,omitempty"`
	Paused         bool   `json:"paused,omitempty"`
	TerminalID     string `json:"terminalId,omitempty"`
	CreatedAt      int64  `json:"createdAt"`
}

// GroupInfo is a group of bots as clients see it. Members are bot ids in order; GitHubIdentity is "" when it inherits.
type GroupInfo struct {
	ID             string   `json:"id"`
	Name           string   `json:"name"`
	Project        string   `json:"project,omitempty"`
	Template       string   `json:"template,omitempty"`
	LeadBotID      string   `json:"leadBotId,omitempty"`
	GitHubIdentity string   `json:"githubIdentity"`
	Members        []string `json:"members"`
	CreatedAt      int64    `json:"createdAt"`
}

// BotList is every bot in order, sent whole on hello and on each change to a connection with bots.v2.
type BotList struct {
	Type string    `json:"type"`
	Bots []BotInfo `json:"bots"`
}

func NewBotList(bs []BotInfo) BotList {
	if bs == nil {
		bs = []BotInfo{}
	}
	return BotList{"bot.list", bs}
}

// GroupList is every group in order, sent whole on hello and on each change to a connection with bots.v2.
type GroupList struct {
	Type   string      `json:"type"`
	Groups []GroupInfo `json:"groups"`
}

// NewGroupList sends no null: a nil list and a group's nil members both go out as [].
func NewGroupList(gs []GroupInfo) GroupList {
	out := make([]GroupInfo, len(gs))
	for i, g := range gs {
		if g.Members == nil {
			g.Members = []string{}
		}
		out[i] = g
	}
	return GroupList{"group.list", out}
}
