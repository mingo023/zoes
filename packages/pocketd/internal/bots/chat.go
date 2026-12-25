package bots

import (
	"encoding/json"
	"log"
	"slices"
	"strings"
	"sync"
	"time"

	"pocketd/internal/broker"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// Sessions run the agents behind the bots' chats.
type Sessions interface {
	// Launch starts the session of a thread with its first prompt.
	Launch(thread string, spec proto.LaunchSpec) error
	// Send gives session a message of its bot's chat, named id, which joins the turn under way, and waits until it has it.
	Send(session, id, text string) error
	// Wake starts a turn with a word from Zoes, once session has no other.
	Wake(session, text string) error
	Stop(session string) error
	// Status is "" for a session that isn't running.
	Status(session string) string
	// Ended waits for what session said in turn to reach its timeline.
	Ended(session string, turn int64) End
	// Steps are the tool calls and thoughts between the timeline item and the message before it.
	Steps(session, item string) []proto.Item
}

// feedEvery is how often text an agent is writing is stored and sent.
const feedEvery = 100 * time.Millisecond

// chats is what the bots' chats hold beside the database.
type chats struct {
	// mu serialises the messages' writes.
	mu sync.Mutex
	// cards are, by bot, the id of the message that shows what the turn under way starts, which may have yet to.
	cards map[string]string

	// telling serialises what the main chats are told.
	telling sync.Mutex

	feed feed
}

func newChats() chats {
	return chats{cards: map[string]string{}, feed: feed{latest: map[string]heard{}, steps: map[string]map[string]bool{}, work: map[string]*work{}, moved: map[string]member{}}}
}

// feed gathers what the sessions say until it is flushed.
type feed struct {
	mu     sync.Mutex
	order  []string
	latest map[string]heard // by message id
	due    bool
	// steps are, by session, the tool calls since it last said something.
	steps map[string]map[string]bool
	// work is what each session does now, and moved the sessions whose work changed since the last flush.
	work  map[string]*work
	moved map[string]member
	// flushing keeps two flushes from writing an older text over a newer one.
	flushing sync.Mutex
}

type heard struct {
	member
	message proto.BotMessage
}

// textID is the message that shows item of session.
func textID(session, item string) string { return session + "/" + item }

// Heard takes an item of session's timeline, new or changed: what a bot's agent says is a message of its chat.
func (b *Bots) Heard(session string, it proto.Item) {
	if it.ParentToolUseID != "" || !slices.Contains([]string{"assistant", "tool", "thinking"}, it.Kind) {
		return
	}
	b.mu.Lock()
	m, ok := b.member(session)
	b.mu.Unlock()
	if !ok {
		return
	}
	f := &b.chats.feed
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.works(session, m, it) {
		f.flushSoon(b)
	}
	if it.Kind == "tool" {
		if f.steps[session] == nil {
			f.steps[session] = map[string]bool{}
		}
		f.steps[session][it.ID] = true
		return
	}
	text := strings.TrimSpace(it.Text)
	if it.Kind == "thinking" || text == "" {
		return
	}
	id := textID(session, it.ID)
	h, held := f.latest[id]
	if !held {
		h = heard{m, proto.BotMessage{ID: id, ThreadID: m.thread, From: proto.FromBot, Kind: proto.SaysText, At: it.Ts, Steps: len(f.steps[session])}}
		delete(f.steps, session)
		f.order = append(f.order, id)
	}
	h.message.Text = text
	f.latest[id] = h
	f.flushSoon(b)
}

func (f *feed) flushSoon(b *Bots) {
	if !f.due {
		f.due = true
		time.AfterFunc(feedEvery, b.Flush)
	}
}

// Flush stores and sends what was heard.
func (b *Bots) Flush() {
	f := &b.chats.feed
	f.flushing.Lock()
	defer f.flushing.Unlock()
	f.mu.Lock()
	order, latest := f.order, f.latest
	f.order, f.latest, f.due = nil, map[string]heard{}, false
	var doing []proto.BotDoing
	for session, m := range f.moved {
		var now *proto.Item
		if w := f.work[session]; w != nil {
			now = w.now()
		}
		doing = append(doing, proto.NewBotDoing(m.bot, m.thread, now))
	}
	clear(f.moved)
	f.mu.Unlock()
	defer func() {
		for _, d := range doing {
			b.hub.Publish(d)
		}
	}()
	b.chats.mu.Lock()
	defer b.chats.mu.Unlock()
	for _, id := range order {
		h := latest[id]
		m, had := b.message(h.bot, id)
		switch {
		case !had:
			m = h.message
		case m.Text == h.message.Text:
			continue
		default:
			m.Text = h.message.Text
		}
		if err := b.keep(h.bot, m); err != nil {
			log.Printf("bot %s: message %s: %v", h.bot, id, err)
		}
	}
}

// put stores m, new or changed, and sends it.
func (b *Bots) put(bot string, m proto.BotMessage) error {
	b.chats.mu.Lock()
	defer b.chats.mu.Unlock()
	return b.keep(bot, m)
}

// amend edits message id, when there is one.
func (b *Bots) amend(bot, id string, edit func(*proto.BotMessage)) error {
	b.chats.mu.Lock()
	defer b.chats.mu.Unlock()
	m, ok := b.message(bot, id)
	if !ok {
		return nil
	}
	edit(&m)
	return b.keep(bot, m)
}

// keep is put with the chats' mu held.
func (b *Bots) keep(bot string, m proto.BotMessage) error {
	if m.At == 0 {
		m.At = time.Now().UnixMilli()
	}
	seq := m.Seq
	m.Seq = 0
	raw, err := json.Marshal(m)
	m.Seq = seq
	if err != nil {
		return err
	}
	err = b.db.QueryRow(`INSERT INTO zoes_bot_messages (id, bot_id, thread_id, main, message) VALUES (?, ?, ?, ?, ?)
		ON CONFLICT (id) DO UPDATE SET main = excluded.main, message = excluded.message RETURNING seq`, m.ID, bot, m.ThreadID, m.Main, string(raw)).Scan(&m.Seq)
	if err != nil {
		return err
	}
	b.hub.Publish(proto.NewBotSaid(bot, m))
	return nil
}

func (b *Bots) message(bot, id string) (proto.BotMessage, bool) {
	list, err := b.messages(`bot_id = ? AND id = ?`, bot, id)
	return first(list), err == nil && len(list) == 1
}

func first(list []proto.BotMessage) proto.BotMessage {
	if len(list) == 0 {
		return proto.BotMessage{}
	}
	return list[0]
}

func (b *Bots) messages(where string, args ...any) ([]proto.BotMessage, error) {
	rows, err := b.db.Query(`SELECT seq, message FROM zoes_bot_messages WHERE `+where, args...)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []proto.BotMessage
	for rows.Next() {
		var m proto.BotMessage
		var seq int64
		var raw string
		if err := rows.Scan(&seq, &raw); err != nil {
			return nil, err
		}
		if err := json.Unmarshal([]byte(raw), &m); err != nil {
			return nil, err
		}
		m.Seq = seq
		out = append(out, m)
	}
	return out, rows.Err()
}

const defaultPage = 60

// Chat is the last limit messages of the bot's thread, or of its main chat for "", before the message before, 0 for
// the newest. They are oldest first; older says there are more.
func (b *Bots) Chat(bot, thread string, before int64, limit int) (page []proto.BotMessage, older bool, err error) {
	if _, ok := b.Get(bot); !ok {
		return nil, false, ErrUnknown
	}
	if thread != "" {
		if _, err := b.Thread(bot, thread); err != nil {
			return nil, false, err
		}
	}
	if limit == 0 {
		limit = defaultPage
	}
	page, err = b.messages(`bot_id = ?1 AND (thread_id = ?2 OR ?2 = '' AND main) AND (?3 = 0 OR seq < ?3) ORDER BY seq DESC LIMIT ?4`, bot, thread, before, limit+1)
	if older = len(page) > limit; older {
		page = page[:limit]
	}
	slices.Reverse(page)
	return page, older, err
}

// Say has the user write text in the bot's thread, or in its main chat for "". id names the message: one said before
// is sent again only when the bot didn't get it.
func (b *Bots) Say(bot, thread, id, text string) error {
	x, ok := b.Get(bot)
	if !ok {
		return ErrUnknown
	}
	if x.Paused {
		return ErrPaused
	}
	session, why := x.AgentID, "It is still starting"
	if thread != "" {
		t, err := b.Thread(bot, thread)
		if err != nil {
			return err
		}
		session = t.AgentID
		if t.Error != "" {
			why = "This thread never started"
		}
	}
	// What was said before comes before.
	b.Flush()
	b.chats.mu.Lock()
	m, had := b.message(bot, id)
	if had && !m.Unsent {
		b.chats.mu.Unlock()
		return nil
	}
	if !had {
		m = proto.BotMessage{ID: id, ThreadID: thread, From: proto.FromUser, Kind: proto.SaysText, Text: text}
	}
	m.Unsent, m.Error = false, ""
	err := b.keep(bot, m)
	b.chats.mu.Unlock()
	if err != nil {
		return err
	}
	if thread != "" {
		if err := b.SetDone(bot, thread, false); err != nil {
			return err
		}
	}
	if session == "" {
		err = &orch.Failure{Code: proto.CodeBotUnsent, Message: why}
	} else {
		err = b.Sessions.Send(session, id+"-"+newID(""), m.Text)
	}
	if err != nil {
		b.amend(bot, id, func(m *proto.BotMessage) { m.Unsent, m.Error = true, err.Error() })
	}
	return err
}

// Posted shows a prompt an automation sent to the bot's main chat.
func (b *Bots) Posted(bot, name, text string) error {
	return b.put(bot, proto.BotMessage{ID: newID("bm_"), From: proto.FromAutomation, Kind: proto.SaysText, Title: name, Text: text})
}

// PostID is a command id that Refuse lets through, for a prompt Posted shows.
func PostID() string { return said + newID("post_") }

// SendID is PostID for the message id.
func SendID(message string) string { return said + message }

// StopTurn stops the turn of the bot's thread, or of its main chat for "".
func (b *Bots) StopTurn(bot, thread string) error {
	x, ok := b.Get(bot)
	if !ok {
		return ErrUnknown
	}
	session := x.AgentID
	if thread != "" {
		t, err := b.Thread(bot, thread)
		if err != nil {
			return err
		}
		session = t.AgentID
	}
	if session == "" {
		return nil
	}
	return b.Sessions.Stop(session)
}

// Steps are what the agent did before it said message id.
func (b *Bots) Steps(bot, id string) ([]proto.Item, error) {
	if _, ok := b.message(bot, id); !ok {
		return nil, &orch.Failure{Code: orch.CodeNotFound, Message: "That message is gone"}
	}
	session, item, ok := strings.Cut(id, "/")
	if !ok {
		return nil, nil
	}
	return b.Sessions.Steps(session, item), nil
}

func askID(request string) string { return "ask_" + request }

// Asked shows what a bot's session asks the user, a thread's in the main chat too.
func (b *Bots) Asked(req proto.PermissionRequest) {
	b.mu.Lock()
	m, ok := b.member(req.AgentID)
	b.mu.Unlock()
	if !ok {
		return
	}
	b.Flush()
	if err := b.put(m.bot, proto.BotMessage{ID: askID(req.RequestID), ThreadID: m.thread, Main: m.thread != "", From: proto.FromBot, Kind: proto.SaysAsk, Ask: &req}); err != nil {
		log.Printf("bot %s: ask %s: %v", m.bot, req.RequestID, err)
	}
}

// Answered closes the ask req with what the user said, or as gone.
func (b *Bots) Answered(req proto.PermissionRequest, a broker.Answer) {
	bot := b.ID(req.AgentID)
	if bot == "" {
		return
	}
	err := b.amend(bot, askID(req.RequestID), func(m *proto.BotMessage) {
		m.Closed = true
		if !a.Gone && a.Decision != "" {
			m.Answer = &proto.BotAnswer{Decision: a.Decision, Option: a.Option, Message: a.Message, Answers: a.Answers}
		}
	})
	if err != nil {
		log.Printf("bot %s: ask %s: %v", bot, req.RequestID, err)
	}
}

// closeAsks closes every ask but those open now.
func (b *Bots) closeAsks(open []string) {
	rows, err := b.db.Query(`SELECT bot_id, id FROM zoes_bot_messages WHERE id LIKE 'ask\_%' ESCAPE '\' AND json_extract(message, '$.closed') IS NULL`)
	if err != nil {
		log.Printf("bots: open asks: %v", err)
		return
	}
	var stale [][2]string
	for rows.Next() {
		var at [2]string
		if rows.Scan(&at[0], &at[1]) == nil && !slices.ContainsFunc(open, func(id string) bool { return askID(id) == at[1] }) {
			stale = append(stale, at)
		}
	}
	rows.Close()
	for _, at := range stale {
		if err := b.amend(at[0], at[1], func(m *proto.BotMessage) { m.Closed = true }); err != nil {
			log.Printf("bot %s: %s: %v", at[0], at[1], err)
		}
	}
}
