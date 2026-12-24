package proto

import "slices"

// CapBots gates the bots.* messages, and every session and automation of a bot. An earlier bot feature had v1 and v2.
const CapBots = "bots.v3"

// What a bots.* message, or a prompt, close or move of a bot's session, can be refused with.
const (
	CodeUnknownBot       = "unknown_bot"
	CodeUnknownBotThread = "unknown_bot_thread"
	// CodeBotInvalid is a name, agent, model or access no bot can have.
	CodeBotInvalid = "bot_invalid"
	CodeBotPaused  = "bot_paused"
	// CodeBotChat is a main chat asked to close or move; it stays until bots.delete.
	CodeBotChat   = "bot_chat"
	CodeBotMemory = "bot_memory"
)

func AboutBots(code string) bool {
	return slices.Contains([]string{CodeUnknownBot, CodeUnknownBotThread, CodeBotInvalid, CodeBotPaused, CodeBotChat, CodeBotMemory}, code)
}

const (
	maxPurpose = 8 << 10
	// MaxSoul and MaxMemoryLine bound what a client or a bot writes.
	MaxSoul       = 24 << 10
	MaxMemoryLine = 1 << 10
)

// Bot is a teammate with one lasting main chat, in creation order in bots.list.
type Bot struct {
	ID   string `json:"id"`
	Name string `json:"name"`
	// Project is the path of the one it works on; "" for none.
	Project  string `json:"project,omitempty"`
	Provider string `json:"provider"`
	Model    string `json:"model,omitempty"`
	Effort   string `json:"effort,omitempty"`
	Access   string `json:"access"`
	// AgentID is its main chat; "" until that has started.
	AgentID string `json:"agentId,omitempty"`
	// Paused bots take no message and skip their automations.
	Paused bool `json:"paused,omitempty"`
	// NotifyNeeds and NotifyDone are when the user is told about its threads: one needs them, one is done.
	NotifyNeeds bool `json:"notifyNeeds,omitempty"`
	NotifyDone  bool `json:"notifyDone,omitempty"`
}

// NewBot is what bots.create asks for. Purpose becomes the bot's first soul.
type NewBot struct {
	Name, Purpose, Project, Provider, Model, Effort, Access string
}

// BotEdit is what bots.update changes; nil leaves a field as it is.
type BotEdit struct {
	Name, Project, Provider, Model, Effort, Access *string
	NotifyNeeds, NotifyDone                        *bool
}

// BotVerb is what a bots.* message carries. ID is the bot's, chosen by the client in bots.create so that a retry
// makes no second bot.
type BotVerb struct {
	ID     string
	New    NewBot
	Edit   BotEdit
	Paused bool
	// Text is the soul, or a memory line; an empty line forgets LineID.
	Text, LineID string
	// AgentID is the thread a bots.thread.* message is about.
	AgentID string
	Done    bool
}

var botVerbs = map[string]verbDecoder{
	"bots.create": botVerb(func(f fields, b *BotVerb) bool {
		n := &b.New
		return f.text("name", &n.Name) && f.optionalString("purpose", &n.Purpose) && len(n.Purpose) <= maxPurpose &&
			f.optionalString("project", &n.Project) && f.text("provider", &n.Provider) && f.optionalString("model", &n.Model) &&
			f.optionalString("effort", &n.Effort) && f.get("access", &n.Access) && slices.Contains(PhoneAccesses, n.Access)
	}),
	"bots.update": botVerb(func(f fields, b *BotVerb) bool {
		e := &b.Edit
		return f.optionalText("name", &e.Name) && (e.Name == nil || *e.Name != "") && f.optionalText("project", &e.Project) &&
			f.optionalText("provider", &e.Provider) && f.optionalText("model", &e.Model) && f.optionalText("effort", &e.Effort) &&
			f.optionalText("access", &e.Access) && (e.Access == nil || slices.Contains(PhoneAccesses, *e.Access)) &&
			f.optionalFlag("notifyNeeds", &e.NotifyNeeds) && f.optionalFlag("notifyDone", &e.NotifyDone)
	}),
	"bots.pause":      botVerb(func(f fields, b *BotVerb) bool { return f.get("paused", &b.Paused) }),
	"bots.delete":     botVerb(func(fields, *BotVerb) bool { return true }),
	"bots.memory.get": botVerb(func(fields, *BotVerb) bool { return true }),
	"bots.soul.set": botVerb(func(f fields, b *BotVerb) bool {
		return f.get("text", &b.Text) && len(b.Text) <= MaxSoul
	}),
	"bots.memory.set": botVerb(func(f fields, b *BotVerb) bool {
		return f.optionalString("lineId", &b.LineID) && f.get("text", &b.Text) && len(b.Text) <= MaxMemoryLine &&
			(b.Text != "" || b.LineID != "")
	}),
	"bots.memory.undo": botVerb(func(f fields, b *BotVerb) bool { return f.text("lineId", &b.LineID) }),
	"bots.thread.done": botVerb(func(f fields, b *BotVerb) bool {
		return f.text("agentId", &b.AgentID) && f.get("done", &b.Done)
	}),
	"bots.thread.delete": botVerb(func(f fields, b *BotVerb) bool { return f.text("agentId", &b.AgentID) }),
}

func botVerb(decode func(fields, *BotVerb) bool) verbDecoder {
	return func(f fields, m *ClientMessage) bool {
		m.Bot = &BotVerb{}
		return f.get("botId", &m.Bot.ID) && ValidLocalID(m.Bot.ID) && decode(f, m.Bot)
	}
}

// optionalText leaves dst nil when key is absent.
func (f fields) optionalText(key string, dst **string) bool {
	if !f.has(key) {
		return true
	}
	*dst = new(string)
	return f.get(key, *dst)
}

// BotList is every bot, sent whole on hello and on each change.
type BotList struct {
	Type string `json:"type"`
	Bots []Bot  `json:"bots"`
	// Done are the threads marked done, by agent id.
	Done []string `json:"done"`
}

func NewBotList(bots []Bot, done []string) BotList {
	if bots == nil {
		bots = []Bot{}
	}
	if done == nil {
		done = []string{}
	}
	return BotList{"bots.list", bots, done}
}

// BotCreated answers bots.create once the bot's main chat runs.
type BotCreated struct {
	Type    string `json:"type"`
	ID      string `json:"id"`
	BotID   string `json:"botId"`
	AgentID string `json:"agentId"`
}

func NewBotCreated(id, bot, agent string) BotCreated {
	return BotCreated{"bots.created", id, bot, agent}
}

// MemoryLine is one thing a bot remembers. Its id is its text's, so it holds when the file is edited by hand.
type MemoryLine struct {
	ID   string `json:"id"`
	Text string `json:"text"`
	// By is who wrote it, "user" or "bot"; "" when the file was edited by hand.
	By string `json:"by,omitempty"`
	// AgentID is the session it was written in.
	AgentID string `json:"agentId,omitempty"`
	At      int64  `json:"at,omitempty"` // unix ms
}

// BotMemory answers bots.memory.get.
type BotMemory struct {
	Type  string       `json:"type"`
	ID    string       `json:"id"`
	BotID string       `json:"botId"`
	Soul  string       `json:"soul"`
	Lines []MemoryLine `json:"lines"`
}

func NewBotMemory(id, bot, soul string, lines []MemoryLine) BotMemory {
	if lines == nil {
		lines = []MemoryLine{}
	}
	return BotMemory{"bots.memory", id, bot, soul, lines}
}

// BotMemoryChanged says a bot's soul or memory changed, so a client showing them asks again.
type BotMemoryChanged struct {
	Type  string `json:"type"`
	BotID string `json:"botId"`
}

func NewBotMemoryChanged(bot string) BotMemoryChanged {
	return BotMemoryChanged{"bots.memory.changed", bot}
}
