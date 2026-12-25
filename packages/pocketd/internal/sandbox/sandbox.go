// Package sandbox runs a session in a cloud machine made for it: it starts the machine, pauses it when idle, and
// deletes it once it is done with.
package sandbox

import (
	"cmp"
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"slices"
	"strings"
	"sync"
	"time"

	"pocketd/internal/hosts"
	"pocketd/internal/hub"
	"pocketd/internal/instabox"
	"pocketd/internal/move"
	"pocketd/internal/proto"
)

// Machines is what the service does with hosts; "" is this one.
type Machines interface {
	CreateSandbox(ctx context.Context, key, name string, size instabox.Size, failed func(error)) (string, error)
	List() []hosts.Entry
	Changed() <-chan struct{}
	LastUsed(id string) time.Time
	Rouse(id string) error
	Sleep(ctx context.Context, id string) error
	Remove(id string, uninstall bool) error
	Run(ctx context.Context, id, command string, stdin []byte) error
	Host(ctx context.Context, id string) (*move.Host, error)
	Projects(ctx context.Context, id string) ([]string, error)
	Open(ctx context.Context, id, key string, spec proto.LaunchSpec) (string, error)
}

// Sandbox is one session's machine, from the request that started it until it is deleted.
type Sandbox struct {
	ID    string
	State string
	// Step is where a start is, and where a failed one goes on from.
	Step         string
	Reason, Code string
	// Attempt keeps a retry of a create that made nothing, or of a launch that failed, from getting the old answer again.
	Attempt int
	// Lost is a create whose answer never came, or said nothing: the machine may be running.
	Lost bool
	Spec proto.LaunchSpec
	Size instabox.Size
	Host string
	// Tree is the project's folder on the sandbox.
	Tree  string
	Agent string
	// Since is when the current run of the sandbox began, 0 while it is paused or nobody has asked.
	Since int64
	Used  time.Time
	// Work is what isn't on a remote, as last looked at; nil when nobody has looked since it last ran.
	Work *proto.SandboxWork
	// Kept is a sandbox idle long enough to delete, but for its Work.
	Kept bool
}

type Service struct {
	Store    *Store
	Machines Machines
	// Dir is where the pocketd home is on a sandbox, under its user's.
	Dir string
	// API is Instabox's address.
	API string
	// Env is the user's login environment, for the sign-ins.
	Env func() []string

	db   *sql.DB
	feed *hub.Hub
	mu   sync.Mutex
	ctx  context.Context
	// all is in the order started.
	all []*Sandbox
	// jobs is each start under way, and roused when each sandbox was last woken for a look.
	jobs   map[string]context.CancelFunc
	roused map[string]time.Time
	// unreached counts the looks in a row that couldn't reach each sandbox; only look uses it.
	unreached map[string]int
	deleting  map[string]bool
	signin    *signin
}

func Open(db *sql.DB, machines Machines, api, dir string, env func() []string) (*Service, error) {
	s := &Service{Store: NewStore(db), Machines: machines, API: api, Dir: dir, Env: env, db: db, feed: hub.New(), jobs: map[string]context.CancelFunc{}, roused: map[string]time.Time{}, unreached: map[string]int{}, deleting: map[string]bool{}}
	rows, err := db.Query(`SELECT saved FROM sandboxes ORDER BY rowid`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	for rows.Next() {
		var raw []byte
		var sb Sandbox
		if err := rows.Scan(&raw); err != nil {
			return nil, err
		}
		if err := json.Unmarshal(raw, &sb); err != nil {
			return nil, err
		}
		s.all = append(s.all, &sb)
	}
	return s, rows.Err()
}

// Run goes on with the starts a restart cut short, then watches for idle sandboxes until ctx ends.
func (s *Service) Run(ctx context.Context) {
	s.mu.Lock()
	s.ctx = ctx
	for _, sb := range s.all {
		if sb.State == proto.SandboxStarting {
			s.goOn(sb.ID)
		}
	}
	s.mu.Unlock()
	tick := time.NewTicker(lookEvery)
	defer tick.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-tick.C:
			s.look(ctx, time.Now())
		}
	}
}

func (s *Service) Subscribe() (<-chan []byte, func()) { return s.feed.Subscribe() }

func (s *Service) Publish(msg any) { s.feed.Publish(msg) }

func (s *Service) List() proto.SandboxList {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.listLocked()
}

func (s *Service) listLocked() proto.SandboxList {
	out := make([]proto.Sandbox, len(s.all))
	for i, sb := range s.all {
		out[i] = wire(sb)
	}
	return proto.NewSandboxList(out)
}

func wire(sb *Sandbox) proto.Sandbox {
	out := proto.Sandbox{RequestID: sb.ID, State: sb.State, Step: sb.Step, Reason: sb.Reason, Code: sb.Code, HostID: sb.Host, AgentID: sb.Agent, Project: sb.Spec.Project, Provider: sb.Spec.Provider,
		Prompt: sb.Spec.Prompt, VCPUs: sb.Size.VCPUs, MemMiB: sb.Size.MemMiB, Hourly: sb.Size.Hourly(), Since: sb.Since, Work: sb.Work, Kept: sb.Kept}
	if n := sb.Spec.Checkout.New; n != nil {
		out.Branch = cmp.Or(n.Branch, n.Name)
	}
	return out
}

func (s *Service) find(id string) *Sandbox {
	if i := slices.IndexFunc(s.all, func(sb *Sandbox) bool { return sb.ID == id }); i >= 0 {
		return s.all[i]
	}
	return nil
}

func (s *Service) Get(id string) (Sandbox, bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if sb := s.find(id); sb != nil {
		return *sb, true
	}
	return Sandbox{}, false
}

// ErrUnknown is a sandbox that isn't there, or no longer.
var ErrUnknown = errors.New("That sandbox is gone")

// change saves what f does to the sandbox and tells everyone.
func (s *Service) change(id string, f func(*Sandbox)) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	sb := s.find(id)
	if sb == nil {
		return ErrUnknown
	}
	next := *sb
	f(&next)
	if err := s.save(&next); err != nil {
		return err
	}
	*sb = next
	s.feed.Publish(proto.NewSandboxUpdate("", wire(sb)))
	return nil
}

func (s *Service) save(sb *Sandbox) error {
	raw, err := json.Marshal(sb)
	if err != nil {
		return err
	}
	_, err = s.db.Exec(`INSERT INTO sandboxes (id, saved) VALUES (?, ?) ON CONFLICT (id) DO UPDATE SET saved = excluded.saved`, sb.ID, string(raw))
	return err
}

func (s *Service) forget(id string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.forgetLocked(id)
}

func (s *Service) forgetLocked(id string) error {
	if _, err := s.db.Exec(`DELETE FROM sandboxes WHERE id = ?`, id); err != nil {
		return err
	}
	s.all = slices.DeleteFunc(s.all, func(sb *Sandbox) bool { return sb.ID == id })
	s.feed.Publish(s.listLocked())
	return nil
}

// Start makes a sandbox for spec, whose project is a folder here, and starts its session there. The same id again is
// the same start.
func (s *Service) Start(id string, spec proto.LaunchSpec) error {
	a := s.Store.Load()
	switch {
	case a.Key == "":
		return hosts.ErrNoSandboxAccount
	case spec.Provider == "claude" && a.Claude == "":
		return errors.New("Sign in to Claude Code in Settings › Sandboxes first")
	case spec.Checkout.New == nil:
		return errors.New("A sandbox starts on a new worktree")
	}
	// An account names a login on this machine.
	spec.Account = ""
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.find(id) != nil {
		return nil
	}
	sb := &Sandbox{ID: id, State: proto.SandboxStarting, Step: proto.SandboxCreating, Spec: spec, Size: a.Size, Used: time.Now()}
	if err := s.save(sb); err != nil {
		return err
	}
	s.all = append(s.all, sb)
	s.feed.Publish(proto.NewSandboxUpdate("", wire(sb)))
	s.goOn(id)
	return nil
}

// Retry goes on with a failed start from the step that failed.
func (s *Service) Retry(id string) error {
	if sb, ok := s.Get(id); ok && sb.State != proto.SandboxFailed {
		return errors.New("This sandbox hasn't failed")
	}
	err := s.change(id, func(sb *Sandbox) {
		sb.State, sb.Reason, sb.Code = proto.SandboxStarting, "", ""
		if sb.Host == "" && !sb.Lost {
			sb.Attempt++
			sb.Size = s.Store.Load().Size
		}
	})
	if err == nil {
		s.mu.Lock()
		s.goOn(id)
		s.mu.Unlock()
	}
	return err
}

// Delete ends the sandbox and everything on it. One that is already deleted is forgotten.
func (s *Service) Delete(id string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.deleting[id] = true
	defer func() {
		delete(s.deleting, id)
		// One that couldn't be deleted goes on with its start.
		if sb := s.find(id); sb != nil && sb.State == proto.SandboxStarting {
			s.goOn(id)
		}
	}()
	if stop := s.jobs[id]; stop != nil {
		stop()
	}
	for {
		sb := s.find(id)
		if sb == nil {
			return ErrUnknown
		}
		gone := *sb
		s.mu.Unlock()
		err := s.remove(gone)
		s.mu.Lock()
		if err != nil {
			return err
		}
		// Its start may have got a machine meanwhile.
		if sb := s.find(id); sb == nil || sb.Host == gone.Host && sb.Lost == gone.Lost {
			return s.forgetLocked(id)
		}
	}
}

// remove deletes the sandbox's machine, asking Instabox for it first when nobody knows whether there is one.
func (s *Service) remove(sb Sandbox) error {
	if sb.State == proto.SandboxDeleted {
		return nil
	}
	if sb.Host == "" && sb.Lost {
		host, err := s.Machines.CreateSandbox(context.Background(), sb.key(), name(sb.Spec), sb.Size, func(error) {})
		if instabox.NoneMade(err) {
			return nil
		} else if err != nil {
			return err
		}
		sb.Host = host
	}
	if sb.Host == "" {
		return nil
	}
	if err := s.Machines.Remove(sb.Host, false); err != nil && !errors.Is(err, hosts.ErrUnknown) {
		return err
	}
	return nil
}

// key is the same for every ask that may be answered with the same machine.
func (sb *Sandbox) key() string { return fmt.Sprintf("%s-%d", sb.ID, sb.Attempt) }

// goOn runs the start's job unless it runs already; s.mu is held.
func (s *Service) goOn(id string) {
	if s.ctx == nil || s.jobs[id] != nil || s.deleting[id] {
		return
	}
	ctx, cancel := context.WithCancel(s.ctx)
	s.jobs[id] = cancel
	go func() {
		s.start(ctx, id)
		cancel()
		s.mu.Lock()
		delete(s.jobs, id)
		// A retry that came while this one was ending waits for it.
		if sb := s.find(id); sb != nil && sb.State == proto.SandboxStarting && s.ctx.Err() == nil {
			s.goOn(id)
		}
		s.mu.Unlock()
	}()
}

func (s *Service) entry(host string) (hosts.Entry, bool) {
	all := s.Machines.List()
	if i := slices.IndexFunc(all, func(e hosts.Entry) bool { return e.ID == host }); i >= 0 {
		return all[i], true
	}
	return hosts.Entry{}, false
}

// name is the prompt's first words, else the project.
func name(spec proto.LaunchSpec) string {
	words := strings.Fields(spec.Prompt)
	if len(words) == 0 {
		return spec.Project[strings.LastIndexAny(spec.Project, `/\`)+1:]
	}
	return strings.Join(words[:min(len(words), 5)], " ")
}

func logged(what string, err error) {
	if err != nil {
		log.Printf("sandbox: %s: %v", what, err)
	}
}
