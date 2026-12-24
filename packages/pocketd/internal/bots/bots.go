// Package bots keeps the bots: a record of each in pocketd.db, and a folder with its soul and memory that its main
// chat runs in. It knows which sessions are a bot's.
package bots

import (
	"cmp"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"os"
	"path/filepath"
	"slices"
	"sync"
	"time"

	"pocketd/internal/hub"
	"pocketd/internal/names"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/registry"
)

var (
	ErrNoName   = &orch.Failure{Code: proto.CodeBotInvalid, Message: "A bot needs a name"}
	ErrProvider = &orch.Failure{Code: proto.CodeBotInvalid, Message: "This agent can't run a bot yet"}
	ErrUnknown  = &orch.Failure{Code: proto.CodeUnknownBot, Message: "This bot was deleted"}
	ErrPaused   = &orch.Failure{Code: proto.CodeBotPaused, Message: "This bot is paused"}
	ErrChat     = &orch.Failure{Code: proto.CodeBotChat, Message: "A bot's main chat stays open until the bot is deleted"}
	ErrMove     = &orch.Failure{Code: proto.CodeBotChat, Message: "A bot's sessions stay on the computer the bot is on"}
	ErrThread   = &orch.Failure{Code: proto.CodeUnknownBotThread, Message: "This isn't one of the bot's threads"}
)

type Bots struct {
	db    *sql.DB
	home  string
	files func() registry.File
	hub   *hub.Hub
	// Peers describes the threads that are running of agents, at most MaxPeers. Set it before a session starts.
	Peers func(agents []string) []Peer

	mu       sync.Mutex
	bots     []proto.Bot
	threads  map[string]thread // by agent id
	starting map[string]member // by the terminal its agent is about to show up in
	ending   map[string]bool   // bots being deleted: their main chats may close

	// writing serialises what changes a bot's folder.
	writing sync.Mutex
}

type thread struct {
	bot  string
	done bool
}

type member struct {
	bot    string
	thread bool
}

// Open reads the bots from db. Their folders are under home, pocketd's own.
func Open(db *sql.DB, home string, files func() registry.File) (*Bots, error) {
	b := &Bots{db: db, home: home, files: files, hub: hub.New(), threads: map[string]thread{}, starting: map[string]member{}, ending: map[string]bool{}}
	var err error
	if b.bots, err = load(db); err == nil {
		err = b.loadThreads()
	}
	if err != nil {
		return nil, fmt.Errorf("bots: %w", err)
	}
	return b, nil
}

func load(db *sql.DB) ([]proto.Bot, error) {
	rows, err := db.Query(`SELECT b.id, b.name, COALESCE(p.path, ''), b.provider, b.model, b.effort, b.access, b.session, b.paused, b.notify_needs, b.notify_done
		FROM zoes_bots b LEFT JOIN projects p ON p.id = b.project_id ORDER BY b.created_at, b.rowid`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []proto.Bot
	for rows.Next() {
		var x proto.Bot
		if err := rows.Scan(&x.ID, &x.Name, &x.Project, &x.Provider, &x.Model, &x.Effort, &x.Access, &x.AgentID, &x.Paused, &x.NotifyNeeds, &x.NotifyDone); err != nil {
			return nil, err
		}
		out = append(out, x)
	}
	return out, rows.Err()
}

func (b *Bots) loadThreads() error {
	rows, err := b.db.Query(`SELECT session, bot_id, done FROM zoes_bot_threads`)
	if err != nil {
		return err
	}
	defer rows.Close()
	for rows.Next() {
		var id string
		var t thread
		if err := rows.Scan(&id, &t.bot, &t.done); err != nil {
			return err
		}
		b.threads[id] = t
	}
	return rows.Err()
}

// Reload takes the bots the database holds, which differ after a project's removal, and tells subscribers when they did.
func (b *Bots) Reload() error {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.reload()
}

func (b *Bots) reload() error {
	next, err := load(b.db)
	if err != nil || slices.Equal(next, b.bots) {
		return err
	}
	b.bots = next
	b.publish()
	return nil
}

func (b *Bots) publish() { b.hub.Publish(proto.NewBotList(b.bots, b.done())) }

func (b *Bots) done() []string {
	var out []string
	for id, t := range b.threads {
		if t.done {
			out = append(out, id)
		}
	}
	slices.Sort(out)
	return out
}

func (b *Bots) Subscribe() (<-chan []byte, func()) { return b.hub.Subscribe() }

// List is every bot, and the threads marked done.
func (b *Bots) List() ([]proto.Bot, []string) {
	b.mu.Lock()
	defer b.mu.Unlock()
	return slices.Clone(b.bots), b.done()
}

func (b *Bots) Get(id string) (proto.Bot, bool) {
	return b.find(func(x proto.Bot) bool { return x.ID == id })
}

// OfSession is the bot whose main chat agent is.
func (b *Bots) OfSession(agent string) (proto.Bot, bool) {
	return b.find(func(x proto.Bot) bool { return agent != "" && x.AgentID == agent })
}

// Of is the bot agent works for, as its main chat or as a thread.
func (b *Bots) Of(agent string) (proto.Bot, bool) {
	id := b.ID(agent)
	return b.find(func(x proto.Bot) bool { return id != "" && x.ID == id })
}

// ID is Of's id, or "".
func (b *Bots) ID(agent string) string {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.id(agent)
}

func (b *Bots) id(agent string) string {
	if t, ok := b.threads[agent]; ok {
		return t.bot
	}
	if i := slices.IndexFunc(b.bots, func(x proto.Bot) bool { return agent != "" && x.AgentID == agent }); i >= 0 {
		return b.bots[i].ID
	}
	return ""
}

// Lasts is whether agent is a main chat that must not end: its bot isn't being deleted.
func (b *Bots) Lasts(agent string) bool {
	x, ok := b.OfSession(agent)
	b.mu.Lock()
	defer b.mu.Unlock()
	return ok && !b.ending[x.ID]
}

// Threads are the agent ids of the bot's threads.
func (b *Bots) Threads(bot string) []string {
	b.mu.Lock()
	defer b.mu.Unlock()
	var out []string
	for id, t := range b.threads {
		if t.bot == bot {
			out = append(out, id)
		}
	}
	slices.Sort(out)
	return out
}

func (b *Bots) find(is func(proto.Bot) bool) (proto.Bot, bool) {
	b.mu.Lock()
	defer b.mu.Unlock()
	if i := slices.IndexFunc(b.bots, is); i >= 0 {
		return b.bots[i], true
	}
	return proto.Bot{}, false
}

// Dir is the bot's folder. An earlier bot feature left folders under state/bots.
func (b *Bots) Dir(id string) string { return filepath.Join(b.home, "bots", id) }

// Create makes bot id and its folder. Its main chat isn't started: Arrived says it has.
func (b *Bots) Create(id string, n proto.NewBot) (proto.Bot, error) {
	x := proto.Bot{ID: id, Name: names.Clip(n.Name), Provider: n.Provider, Model: n.Model, Effort: n.Effort, Access: n.Access}
	if x.Name == "" {
		return x, ErrNoName
	}
	if !Runs(x.Provider) {
		return x, ErrProvider
	}
	project, err := b.project(n.Project)
	if err != nil {
		return x, err
	}
	x.Project = n.Project
	if err := makeHome(b.Dir(x.ID), x.Name, n.Purpose); err != nil {
		return x, err
	}
	b.mu.Lock()
	defer b.mu.Unlock()
	if _, err := b.db.Exec(`INSERT INTO zoes_bots (id, name, project_id, provider, model, effort, access, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)`,
		x.ID, x.Name, project, x.Provider, x.Model, x.Effort, x.Access, time.Now().UnixMilli()); err != nil {
		os.RemoveAll(b.Dir(x.ID))
		return x, err
	}
	return x, b.reload()
}

// project is the id of the project at path, null for none.
func (b *Bots) project(path string) (any, error) {
	if path == "" {
		return nil, nil
	}
	f := b.files()
	if !slices.Contains(f.Projects, path) {
		return nil, registry.ErrUnknownProject
	}
	return f.Repos[path].ID, nil
}

// Starting says the agent about to show up in terminal is bot's, so its first summary already says so.
func (b *Bots) Starting(terminal, bot string, thread bool) {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.starting[terminal] = member{bot, thread}
}

// StartingIn is the bot whose agent is about to show up in terminal, or "".
func (b *Bots) StartingIn(terminal string) string {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.starting[terminal].bot
}

// HasTerminal is whether terminal, in cwd, is a bot's whose agent hasn't shown up yet or has just left.
func (b *Bots) HasTerminal(terminal, cwd string) bool {
	in, err := filepath.Rel(filepath.Join(b.home, "bots"), cwd)
	return err == nil && filepath.IsLocal(in) || b.StartingIn(terminal) != ""
}

// Arrived takes agent, new in terminal, as the bot's it was started for.
func (b *Bots) Arrived(agent, terminal string) {
	b.arrived(agent, terminal)
	b.Told(agent)
}

func (b *Bots) arrived(agent, terminal string) {
	b.mu.Lock()
	defer b.mu.Unlock()
	m, ok := b.starting[terminal]
	if !ok {
		return
	}
	delete(b.starting, terminal)
	var err error
	if m.thread {
		if _, err = b.db.Exec(`INSERT INTO zoes_bot_threads (session, bot_id) VALUES (?, ?)`, agent, m.bot); err == nil {
			b.threads[agent] = thread{bot: m.bot}
		}
	} else if _, err = b.db.Exec(`UPDATE zoes_bots SET session = ? WHERE id = ?`, agent, m.bot); err == nil {
		err = b.reload()
	}
	if err != nil {
		log.Printf("bot %s: taking in session %s: %v", m.bot, agent, err)
	}
}

// Update changes what e sets.
func (b *Bots) Update(id string, e proto.BotEdit) error {
	x, ok := b.Get(id)
	if !ok {
		return ErrUnknown
	}
	set := func(to *string, from *string) {
		if from != nil {
			*to = *from
		}
	}
	set(&x.Name, e.Name)
	set(&x.Project, e.Project)
	set(&x.Provider, e.Provider)
	set(&x.Model, e.Model)
	set(&x.Effort, e.Effort)
	set(&x.Access, e.Access)
	if e.NotifyNeeds != nil {
		x.NotifyNeeds = *e.NotifyNeeds
	}
	if e.NotifyDone != nil {
		x.NotifyDone = *e.NotifyDone
	}
	if x.Name = names.Clip(x.Name); x.Name == "" {
		return ErrNoName
	}
	if !Runs(x.Provider) {
		return ErrProvider
	}
	project, err := b.project(x.Project)
	if err != nil {
		return err
	}
	return b.change(`UPDATE zoes_bots SET name = ?, project_id = ?, provider = ?, model = ?, effort = ?, access = ?, notify_needs = ?, notify_done = ? WHERE id = ?`,
		x.Name, project, x.Provider, x.Model, x.Effort, x.Access, x.NotifyNeeds, x.NotifyDone, id)
}

// Switched keeps what the main chat agent was switched to in its own settings; "" is unchanged.
func (b *Bots) Switched(agent, provider, model, effort, access string) error {
	x, ok := b.OfSession(agent)
	if provider != x.Provider {
		// Another agent takes over with the next message, and these are its record.
		model, effort = "", ""
	}
	if !ok || cmp.Or(model, effort, access) == "" {
		return nil
	}
	return b.change(`UPDATE zoes_bots SET model = ?, effort = ?, access = ? WHERE id = ?`,
		cmp.Or(model, x.Model), cmp.Or(effort, x.Effort), cmp.Or(access, x.Access), x.ID)
}

// HandedOff keeps the agent its main chat went on with.
func (b *Bots) HandedOff(agent, provider, model string) error {
	return b.change(`UPDATE zoes_bots SET provider = ?, model = ? WHERE session = ?`, provider, model, agent)
}

func (b *Bots) Pause(id string, paused bool) error {
	return b.change(`UPDATE zoes_bots SET paused = ? WHERE id = ?`, paused, id)
}

func (b *Bots) change(query string, args ...any) error {
	b.mu.Lock()
	defer b.mu.Unlock()
	if _, err := b.db.Exec(query, args...); err != nil {
		return err
	}
	return b.reload()
}

// SetDone marks one of the bot's threads done, or open again.
func (b *Bots) SetDone(bot, agent string, done bool) error {
	b.mu.Lock()
	defer b.mu.Unlock()
	t, ok := b.threads[agent]
	if !ok || t.bot != bot {
		return ErrThread
	}
	if t.done == done {
		return nil
	}
	if _, err := b.db.Exec(`UPDATE zoes_bot_threads SET done = ? WHERE session = ?`, done, agent); err != nil {
		return err
	}
	t.done = done
	b.threads[agent] = t
	b.publish()
	return nil
}

// Reopen takes the done mark off a thread that got a new message.
func (b *Bots) Reopen(agent string) {
	if err := b.SetDone(b.ID(agent), agent, false); err != nil && !errors.Is(err, ErrThread) {
		log.Printf("bots: reopening thread %s: %v", agent, err)
	}
}

// Refuse is why cmd can't run on a bot's session; nil lets it, and opens a thread it messages again.
func (b *Bots) Refuse(cmd orch.Command) error {
	x, ok := b.Of(cmd.Session)
	if !ok {
		return nil
	}
	switch cmd.Kind {
	case orch.CmdSessionClose:
		if b.Lasts(cmd.Session) {
			return ErrChat
		}
	case orch.CmdDelegate:
		if x.Paused {
			return ErrPaused
		}
	case orch.CmdMessageSend:
		var p orch.SendPayload
		json.Unmarshal(cmd.Payload, &p)
		// A report of work under way still arrives, or it would be lost.
		if x.Paused && (p.Origin == "" || p.Origin == orch.OriginUser) {
			return ErrPaused
		}
		if p.Handoff != nil && !Runs(p.Handoff.Provider) {
			return ErrProvider
		}
		b.Reopen(cmd.Session)
	}
	return nil
}

// End lets the bot's main chat close, for Delete.
func (b *Bots) End(id string) {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.ending[id] = true
}

// Delete removes the bot, its folder and what the database keeps of it. Its sessions have closed by then.
func (b *Bots) Delete(id string) error {
	b.writing.Lock()
	defer b.writing.Unlock()
	b.mu.Lock()
	defer b.mu.Unlock()
	r, err := b.db.Exec(`DELETE FROM zoes_bots WHERE id = ?`, id)
	if err != nil {
		return err
	}
	delete(b.ending, id)
	if n, _ := r.RowsAffected(); n == 0 {
		return nil
	}
	for agent, t := range b.threads {
		if t.bot == id {
			delete(b.threads, agent)
		}
	}
	return errors.Join(b.reload(), os.RemoveAll(b.Dir(id)), remove(b.instructions(id, false)), remove(b.instructions(id, true)))
}

func remove(path string) error {
	if err := os.Remove(path); !os.IsNotExist(err) {
		return err
	}
	return nil
}
