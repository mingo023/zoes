package bots

import (
	"cmp"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"slices"
	"strings"
	"time"

	"pocketd/internal/names"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// MaxWorking is the most threads of a bot that work at once.
const MaxWorking = 8

// sendWait is how long the main chat waits for a thread to take what it wrote.
const sendWait = 30 * time.Second

// thread is one piece of a bot's work. A session runs it, and is told apart from it.
type thread struct {
	proto.BotThread
	// batch is the message that shows the threads started in the same turn.
	batch string
	// owed says the main chat asked for something and hasn't heard back.
	owed   bool
	untold *report
	// heard says the main chat's turn that hears untold has begun.
	heard bool
}

// report is what came of a thread's work, for the main chat.
type report struct {
	Outcome string `json:"outcome"` // done, failed or stopped
	Error   string `json:"error,omitempty"`
	// Message is the thread's answer, "" for none.
	Message string `json:"message,omitempty"`
	// Telling says the main chat is in the turn that hears it, which a restart may cut short.
	Telling bool `json:"telling,omitempty"`
	// Shown says the chat has what the user sees of it.
	Shown bool `json:"shown,omitempty"`
}

const (
	workDone    = "done"
	workFailed  = "failed"
	workStopped = "stopped"
)

func busy(status string) bool { return status == "working" || status == "needsYou" }

func newID(kind string) string {
	raw := make([]byte, 8)
	rand.Read(raw)
	return kind + hex.EncodeToString(raw)
}

func (b *Bots) loadThreads() error {
	rows, err := b.db.Query(`SELECT id, bot_id, session, title, batch, owed, untold, error, done, created_at FROM zoes_bot_threads`)
	if err != nil {
		return err
	}
	defer rows.Close()
	for rows.Next() {
		var t thread
		var untold string
		if err := rows.Scan(&t.ID, &t.BotID, &t.AgentID, &t.Title, &t.batch, &t.owed, &untold, &t.Error, &t.Done, &t.CreatedAt); err != nil {
			return err
		}
		if untold != "" {
			t.untold = &report{}
			if err := json.Unmarshal([]byte(untold), t.untold); err != nil {
				return err
			}
			t.heard = t.untold.Telling
		}
		b.threads[t.ID] = &t
	}
	return rows.Err()
}

// save writes t; mu is held.
func (b *Bots) save(t *thread) error {
	untold := ""
	if t.untold != nil {
		raw, _ := json.Marshal(t.untold)
		untold = string(raw)
	}
	_, err := b.db.Exec(`INSERT INTO zoes_bot_threads (id, bot_id, session, title, batch, owed, untold, error, done, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
		ON CONFLICT (id) DO UPDATE SET session = excluded.session, title = excluded.title, batch = excluded.batch, owed = excluded.owed, untold = excluded.untold, error = excluded.error, done = excluded.done`,
		t.ID, t.BotID, t.AgentID, t.Title, t.batch, t.owed, untold, t.Error, t.Done, t.CreatedAt)
	return err
}

// listed is every thread, oldest first; mu is held.
func (b *Bots) listed() []proto.BotThread {
	out := []proto.BotThread{}
	for _, t := range b.threads {
		out = append(out, t.BotThread)
	}
	slices.SortFunc(out, func(x, y proto.BotThread) int {
		return cmp.Or(cmp.Compare(x.CreatedAt, y.CreatedAt), cmp.Compare(x.ID, y.ID))
	})
	return out
}

// Threads are the bot's, oldest first.
func (b *Bots) Threads(bot string) []proto.BotThread {
	b.mu.Lock()
	defer b.mu.Unlock()
	return slices.DeleteFunc(b.listed(), func(t proto.BotThread) bool { return t.BotID != bot })
}

// Thread is the bot's thread id.
func (b *Bots) Thread(bot, id string) (proto.BotThread, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	t := b.threads[id]
	if t == nil || t.BotID != bot {
		return proto.BotThread{}, ErrThread
	}
	return t.BotThread, nil
}

// ThreadsBot is the bot whose thread id is.
func (b *Bots) ThreadsBot(id string) (proto.Bot, bool) {
	b.mu.Lock()
	t := b.threads[id]
	b.mu.Unlock()
	if t == nil {
		return proto.Bot{}, false
	}
	return b.Get(t.BotID)
}

// Seen is one of a bot's threads as its agent is told of it.
type Seen struct {
	ID    string `json:"thread"`
	Title string `json:"title"`
	State string `json:"state"`
}

// Overview is the bot's threads with what each is doing, those marked done only for all.
func (b *Bots) Overview(bot string, all bool) []Seen {
	out := []Seen{}
	for _, t := range b.Threads(bot) {
		if t.Done && !all {
			continue
		}
		state := b.Sessions.Status(t.AgentID)
		switch {
		case t.Done:
			state = "done"
		case t.Error != "":
			state = "couldn't start"
		case t.AgentID == "":
			state = "starting"
		case state == "":
			state = "not running"
		case state == "needsYou":
			state = "waiting for the user"
		case state != "working":
			state = "idle"
		}
		out = append(out, Seen{t.ID, t.Title, state})
	}
	return out
}

func (b *Bots) edit(bot, id string, change func(*thread)) error {
	b.mu.Lock()
	defer b.mu.Unlock()
	t := b.threads[id]
	if t == nil || t.BotID != bot {
		return ErrThread
	}
	was := t.BotThread
	change(t)
	if err := b.save(t); err != nil {
		return err
	}
	if t.BotThread != was {
		b.publish()
	}
	return nil
}

// SetDone marks one of the bot's threads done, or open again.
func (b *Bots) SetDone(bot, id string, done bool) error {
	return b.edit(bot, id, func(t *thread) { t.Done = done })
}

func (b *Bots) RenameThread(bot, id, title string) error {
	if title = names.Clip(title); title == "" {
		return &orch.Failure{Code: proto.CodeBotInvalid, Message: "A thread needs a name"}
	}
	return b.edit(bot, id, func(t *thread) { t.Title = title })
}

// DropThread removes the thread and what was said in it. Its session has closed by then.
func (b *Bots) DropThread(bot, id string) error {
	b.mu.Lock()
	defer b.mu.Unlock()
	if t := b.threads[id]; t == nil || t.BotID != bot {
		return ErrThread
	}
	if _, err := b.db.Exec(`DELETE FROM zoes_bot_messages WHERE bot_id = ? AND thread_id = ?`, bot, id); err != nil {
		return err
	}
	if _, err := b.db.Exec(`DELETE FROM zoes_bot_threads WHERE id = ?`, id); err != nil {
		return err
	}
	delete(b.threads, id)
	b.publish()
	return nil
}

// Work is a thread the main chat asks for.
type Work struct {
	Title, Brief string
	// Project is the path of the one it works on; "" for the bot's.
	Project string
}

// StartThread hands w to a new thread, which starts on its own time: what goes wrong then is its report.
func (b *Bots) StartThread(bot string, w Work) (proto.BotThread, error) {
	invalid := func(why string) (proto.BotThread, error) {
		return proto.BotThread{}, &orch.Failure{Code: orch.CodeInvalid, Message: why}
	}
	x, ok := b.Get(bot)
	if !ok {
		return proto.BotThread{}, ErrUnknown
	}
	if x.Paused {
		return proto.BotThread{}, ErrPaused
	}
	title, brief := names.Clip(w.Title), strings.TrimSpace(w.Brief)
	project := cmp.Or(w.Project, x.Project)
	switch {
	case title == "":
		return invalid("title is a short name for the thread and can't be empty")
	case brief == "":
		return invalid("brief is all the thread knows of the work and can't be empty")
	case project == "":
		return invalid("You have no project of your own; name the one this thread works on by its absolute path in project")
	case !slices.Contains(b.files().Projects, project):
		return invalid(fmt.Sprintf("%s isn't a project in Zoes; project is the absolute path of one", project))
	}
	t := &thread{BotThread: proto.BotThread{ID: newID("bt_"), BotID: bot, Title: title, CreatedAt: time.Now().UnixMilli()}, owed: true}
	b.mu.Lock()
	if b.full(bot) {
		b.mu.Unlock()
		return invalid(fmt.Sprintf("%d of your threads work already, which is the most. Send this to one of them, or start it once one is done", MaxWorking))
	}
	b.threads[t.ID] = t
	b.mu.Unlock()
	if err := b.showStarted(t); err != nil {
		b.mu.Lock()
		delete(b.threads, t.ID)
		b.mu.Unlock()
		return proto.BotThread{}, err
	}
	if err := b.put(bot, proto.BotMessage{ID: newID("bm_"), ThreadID: t.ID, Main: true, From: proto.FromMain, Kind: proto.SaysText, Text: brief}); err != nil {
		return proto.BotThread{}, err
	}
	started := t.BotThread
	go func() {
		err := b.Sessions.Launch(t.ID, proto.LaunchSpec{BotThread: t.ID, Title: title, Prompt: brief, Project: project, Provider: x.Provider, Model: x.Model, Effort: x.Effort, Access: x.Access, Chat: true})
		if err != nil {
			b.settle(bot, t.ID, report{Outcome: workFailed, Error: err.Error()})
		}
	}()
	return started, nil
}

// full is whether as many of the bot's threads work as may; mu is held.
func (b *Bots) full(bot string) bool {
	working := 0
	for _, t := range b.threads {
		if t.BotID == bot && t.owed {
			working++
		}
	}
	return working >= MaxWorking
}

// batch names what the turn under way of the bot's main chat asks of threads; the chats' mu is held.
func (b *Bots) batch(bot string) string {
	if b.chats.cards[bot] == "" {
		b.chats.cards[bot] = newID("bm_")
	}
	return b.chats.cards[bot]
}

// showStarted adds t to the message that shows what the bot's turn started.
func (b *Bots) showStarted(t *thread) error {
	b.chats.mu.Lock()
	defer b.chats.mu.Unlock()
	at := b.batch(t.BotID)
	card, ok := b.message(t.BotID, at)
	if !ok {
		card = proto.BotMessage{ID: at, From: proto.FromBot, Kind: proto.SaysThreads}
	}
	card.ThreadIDs = append(card.ThreadIDs, t.ID)
	b.mu.Lock()
	t.batch = card.ID
	err := b.save(t)
	if err == nil {
		b.publish()
	}
	b.mu.Unlock()
	if err != nil {
		return err
	}
	return b.keep(t.BotID, card)
}

// SendThread has the session from, the bot's main chat or another of its threads, write text to the thread id. Only
// the main chat hears back.
func (b *Bots) SendThread(from, id, text string) error {
	b.mu.Lock()
	m, _ := b.member(from)
	b.mu.Unlock()
	t, err := b.Thread(m.bot, id)
	if err != nil {
		return err
	}
	if m.thread == id {
		return &orch.Failure{Code: orch.CodeInvalid, Message: "That is this thread"}
	}
	if t.Error != "" {
		return &orch.Failure{Code: orch.CodeUnavailable, Message: "That thread never started. Start another"}
	}
	if t.AgentID == "" {
		return &orch.Failure{Code: orch.CodeUnavailable, Message: "That thread is still starting; try again in a moment"}
	}
	said := proto.BotMessage{ID: newID("bm_"), ThreadID: id, From: proto.FromMain, Kind: proto.SaysText, Text: text}
	if m.thread != "" {
		said.From, said.ThreadIDs = proto.FromThread, []string{m.thread}
	}
	var was thread
	if m.thread == "" {
		b.chats.mu.Lock()
		batch := b.batch(m.bot)
		b.chats.mu.Unlock()
		full := false
		if err := b.edit(m.bot, id, func(t *thread) {
			if full = !t.owed && b.full(m.bot); full {
				return
			}
			was = *t
			// It stays with the threads it was started with while those work, so that they are reported together.
			with := false
			for _, o := range b.threads {
				with = with || o != t && o.owed && o.batch == t.batch
			}
			if !with {
				t.batch = batch
			}
			t.owed, t.untold, t.Done = true, nil, false
		}); err != nil {
			return err
		}
		if full {
			return &orch.Failure{Code: orch.CodeInvalid, Message: fmt.Sprintf("%d of your threads work already, which is the most. Send this once one is done", MaxWorking)}
		}
	}
	sent := make(chan error, 1)
	go func() { sent <- b.Sessions.Send(t.AgentID, said.ID, text) }()
	select {
	case err := <-sent:
		if err != nil {
			if m.thread == "" {
				// What it owed before still stands, unless that ended meanwhile.
				b.edit(m.bot, id, func(t *thread) {
					if t.owed {
						t.owed, t.untold, t.Done, t.batch = was.owed, was.untold, was.Done, was.batch
					}
				})
			}
			return err
		}
	case <-time.After(sendWait):
		// It still waits for the thread, so it isn't refused: sent again, it would arrive twice.
		if m.thread == "" {
			go func() {
				if err := <-sent; err != nil {
					b.settle(m.bot, id, report{Outcome: workFailed, Error: err.Error()})
				}
			}()
		}
	}
	if err := b.put(m.bot, said); err != nil || m.thread != "" {
		return err
	}
	return b.put(m.bot, proto.BotMessage{ID: newID("bm_"), From: proto.FromBot, Kind: proto.SaysPassed, Text: text, ThreadIDs: []string{id}})
}

// StopThread stops the thread's turn for the main chat, which then hears nothing of it.
func (b *Bots) StopThread(bot, id string) error {
	t, err := b.Thread(bot, id)
	if err != nil {
		return err
	}
	if err := b.edit(bot, id, func(t *thread) { t.owed, t.untold = false, nil }); err != nil {
		return err
	}
	if t.AgentID == "" {
		return nil
	}
	return b.Sessions.Stop(t.AgentID)
}

// End is how a session's turn ended.
type End struct {
	// Item is the timeline item with the reply, "" for none.
	Item string
	// Over is false when another turn has begun or waits to.
	Over bool
}

// OnTurn hears each turn that started or ended. It is called in order, and doesn't wait for a turn's last words, which
// reach the timeline after its end.
func (b *Bots) OnTurn(c orch.TurnChange) {
	b.mu.Lock()
	m, ok := b.member(c.Session)
	b.mu.Unlock()
	if ok && m.thread == "" && !busy(c.From) && busy(c.To) {
		b.hears(m.bot)
	}
	if !ok || c.Restarted || busy(c.To) {
		return
	}
	if m.thread == "" {
		b.chats.mu.Lock()
		delete(b.chats.cards, m.bot)
		b.chats.mu.Unlock()
		b.heardOut(m.bot, c.Error == orch.CutByRestart)
		go func() {
			if end := b.Sessions.Ended(c.Session, c.Turn); end.Over || c.To == "closed" {
				b.rests(c.Session, m)
			}
			b.Flush()
			b.tell(m.bot)
		}()
		return
	}
	if !busy(c.From) && c.To != "closed" {
		// It showed up, or the user looked at it: no turn ended.
		return
	}
	go func() {
		end := b.Sessions.Ended(c.Session, c.Turn)
		if !end.Over && c.To != "closed" {
			return
		}
		b.rests(c.Session, m)
		r := report{Outcome: workDone}
		switch {
		case c.To == "closed":
			r.Outcome, r.Error = workFailed, "The thread was closed"
		case c.Stopped:
			r.Outcome = workStopped
		case c.Failed:
			r.Outcome, r.Error = workFailed, c.Error
		}
		if end.Item != "" {
			r.Message = textID(c.Session, end.Item)
		}
		b.settle(m.bot, m.thread, r)
	}()
}

// settle keeps r for the main chat when that asked for the work.
func (b *Bots) settle(bot, id string, r report) {
	owed := false
	err := b.edit(bot, id, func(t *thread) {
		if owed = t.owed; owed {
			t.owed, t.untold = false, &r
		}
		if t.AgentID == "" {
			t.Error = r.Error
		}
	})
	if err != nil && !errors.Is(err, ErrThread) {
		log.Printf("bot %s: report of thread %s: %v", bot, id, err)
	}
	if owed {
		b.tell(bot)
	}
}

// Recover reports the threads that were at work when pocketd stopped and have no session that will finish it, and
// closes the asks nobody waits on. Every session that comes back is listed by then.
func (b *Bots) Recover(asking []string) {
	b.closeAsks(asking)
	b.mu.Lock()
	var owed []proto.BotThread
	bots := slices.Clone(b.bots)
	for _, t := range b.threads {
		if t.owed {
			owed = append(owed, t.BotThread)
		}
	}
	b.mu.Unlock()
	// Asked outside the lock, which a session's status takes to say whose it is.
	lost := slices.DeleteFunc(owed, func(t proto.BotThread) bool { return busy(b.Sessions.Status(t.AgentID)) })
	for _, t := range lost {
		b.settle(t.BotID, t.ID, report{Outcome: workFailed, Error: "Zoes restarted before it was done"})
	}
	for _, x := range bots {
		b.tell(x.ID)
	}
}
