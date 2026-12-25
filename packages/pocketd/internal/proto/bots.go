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
	// CodeBotUnsent is a message its session didn't take.
	CodeBotUnsent = "bot_unsent"
)

func AboutBots(code string) bool {
	return slices.Contains([]string{CodeUnknownBot, CodeUnknownBotThread, CodeBotInvalid, CodeBotPaused, CodeBotChat, CodeBotMemory, CodeBotUnsent}, code)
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
	// ThreadID is the thread a message is about; "" is the main chat.
	ThreadID, Title string
	Done            bool
	// MessageID is chosen by the client in bots.send, so that a retry says nothing twice.
	MessageID string
	Before    int64
	Limit     int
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
		return f.text("threadId", &b.ThreadID) && f.get("done", &b.Done)
	}),
	"bots.thread.rename": botVerb(func(f fields, b *BotVerb) bool {
		return f.text("threadId", &b.ThreadID) && f.text("title", &b.Title)
	}),
	"bots.thread.delete": botVerb(func(f fields, b *BotVerb) bool { return f.text("threadId", &b.ThreadID) }),
	"bots.chat.get": botVerb(func(f fields, b *BotVerb) bool {
		return f.optionalString("threadId", &b.ThreadID) && (!f.has("before") || f.get("before", &b.Before)) && f.optionalInt("limit", &b.Limit, 1, 200)
	}),
	"bots.send": botVerb(func(f fields, b *BotVerb) bool {
		return f.optionalString("threadId", &b.ThreadID) && f.get("messageId", &b.MessageID) && ValidLocalID(b.MessageID) && f.text("text", &b.Text)
	}),
	"bots.stop":      botVerb(func(f fields, b *BotVerb) bool { return f.optionalString("threadId", &b.ThreadID) }),
	"bots.steps.get": botVerb(func(f fields, b *BotVerb) bool { return f.text("messageId", &b.MessageID) }),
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

// BotThread is one piece of a bot's work, with its own chat, session and worktree.
type BotThread struct {
	ID    string `json:"id"`
	BotID string `json:"botId"`
	// AgentID is the session that runs it; "" until that has started.
	AgentID string `json:"agentId,omitempty"`
	// Error is why it never started; it has no session then.
	Error     string `json:"error,omitempty"`
	Title     string `json:"title"`
	Done      bool   `json:"done,omitempty"`
	CreatedAt int64  `json:"createdAt"` // unix ms
}

// BotList is every bot and thread, sent whole on hello and on each change.
type BotList struct {
	Type    string      `json:"type"`
	Bots    []Bot       `json:"bots"`
	Threads []BotThread `json:"threads"`
}

func NewBotList(bots []Bot, threads []BotThread) BotList {
	if bots == nil {
		bots = []Bot{}
	}
	if threads == nil {
		threads = []BotThread{}
	}
	return BotList{"bots.list", bots, threads}
}

// Who wrote a BotMessage.
const (
	FromUser = "user"
	// FromBot is the agent of the chat the message is in.
	FromBot = "bot"
	// FromMain is the main chat, writing in a thread; FromThread another thread.
	FromMain       = "main"
	FromThread     = "thread"
	FromAutomation = "automation"
)

// What a BotMessage is.
const (
	SaysText = "text"
	// SaysThreads shows the threads ThreadIDs that the bot started in one turn.
	SaysThreads = "threads"
	// SaysPassed says the bot passed Text on to the thread in ThreadIDs.
	SaysPassed = "passed"
	SaysAsk    = "ask"
	// SaysEnded says a thread's work ended without an answer, for the reason in Error.
	SaysEnded = "ended"
)

// BotMessage is one message of a bot's main chat or of a thread. One added again with the same id changed.
type BotMessage struct {
	ID  string `json:"id"`
	Seq int64  `json:"seq"`
	// ThreadID is the thread it was said in; "" is the main chat.
	ThreadID string `json:"threadId,omitempty"`
	// Main is a thread's message that the main chat shows too: its brief, on its card, its answers, asks and end.
	Main bool   `json:"main,omitempty"`
	From string `json:"from"`
	Kind string `json:"kind"`
	// Title names the automation a message is from.
	Title string `json:"title,omitempty"`
	Text  string `json:"text,omitempty"`
	At    int64  `json:"at"` // unix ms
	// ThreadIDs are the threads it is about.
	ThreadIDs []string `json:"threadIds,omitempty"`
	// Steps is how many tool calls came before it, which bots.steps.get returns.
	Steps int `json:"steps,omitempty"`
	// Told is a thread's answer that the main chat was told of.
	Told bool `json:"told,omitempty"`
	// Unsent is a user's message the bot didn't get, for the reason in Error.
	Unsent bool   `json:"unsent,omitempty"`
	Error  string `json:"error,omitempty"`
	// Ask is an ask's question or permission, open until Closed.
	Ask    *PermissionRequest `json:"ask,omitempty"`
	Closed bool               `json:"closed,omitempty"`
	Answer *BotAnswer         `json:"answer,omitempty"`
}

// BotAnswer is how the user answered an ask; none on a closed one is an ask that went away.
type BotAnswer struct {
	Decision string            `json:"decision"`
	Option   string            `json:"option,omitempty"`
	Message  string            `json:"message,omitempty"`
	Answers  map[string]string `json:"answers,omitempty"`
}

// BotChat answers bots.chat.get, oldest message first.
type BotChat struct {
	Type     string       `json:"type"`
	ID       string       `json:"id"`
	BotID    string       `json:"botId"`
	ThreadID string       `json:"threadId,omitempty"`
	Messages []BotMessage `json:"messages"`
	// Older is whether there are messages before these.
	Older bool `json:"older"`
}

func NewBotChat(id, bot, thread string, messages []BotMessage, older bool) BotChat {
	if messages == nil {
		messages = []BotMessage{}
	}
	return BotChat{"bots.chat", id, bot, thread, messages, older}
}

// BotSaid is a message added or changed.
type BotSaid struct {
	Type    string     `json:"type"`
	BotID   string     `json:"botId"`
	Message BotMessage `json:"message"`
}

func NewBotSaid(bot string, m BotMessage) BotSaid { return BotSaid{"bots.message", bot, m} }

// BotDoing is what the bot's thread, or its main chat for "", does now: its latest thought, or the tool call it runs
// without what that writes and prints. No item is nothing that has a name.
type BotDoing struct {
	Type     string `json:"type"`
	BotID    string `json:"botId"`
	ThreadID string `json:"threadId,omitempty"`
	Item     *Item  `json:"item,omitempty"`
}

func NewBotDoing(bot, thread string, it *Item) BotDoing {
	return BotDoing{"bots.doing", bot, thread, it}
}

// BotSteps answers bots.steps.get.
type BotSteps struct {
	Type      string `json:"type"`
	ID        string `json:"id"`
	BotID     string `json:"botId"`
	MessageID string `json:"messageId"`
	Items     []Item `json:"items"`
}

func NewBotSteps(id, bot, message string, items []Item) BotSteps {
	if items == nil {
		items = []Item{}
	}
	return BotSteps{"bots.steps", id, bot, message, items}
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
