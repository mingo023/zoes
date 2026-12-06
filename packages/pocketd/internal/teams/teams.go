// Package teams keeps the Software houses the user made as the Teams clients list: the groups made from the
// Software house template, read and written through the bot store, each with its folder of shared notes.
package teams

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"sync"
	"time"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/hub"
	"pocketd/internal/proto"
	"pocketd/internal/registry"
)

var (
	ErrExists  = errors.New("A team with this id already exists")
	ErrUnknown = errors.New("This team was deleted")
	// ErrProjectTaken refuses a second Software house on a project: the client talks to one PM per project.
	ErrProjectTaken = botstore.ErrProjectTaken
)

// Store is the Software houses as Teams. It tells its subscribers of each change it makes itself, and never
// subscribes to the bot store: that callback would run while mu is held. A change made elsewhere shows on Reload.
type Store struct {
	bots     *botstore.Store
	files    func() registry.File
	state    string
	template botstore.Template
	hub      *hub.Hub

	mu    sync.Mutex
	teams []proto.Team
}

// Open reads the groups in store made from template t whose project files lists. Their folders are under state.
func Open(store *botstore.Store, files func() registry.File, state string, t botstore.Template) (*Store, error) {
	s := &Store{bots: store, files: files, state: state, template: t, hub: hub.New()}
	var err error
	if s.teams, err = s.load(); err != nil {
		return nil, fmt.Errorf("teams: %w", err)
	}
	return s, nil
}

func (s *Store) load() ([]proto.Team, error) {
	gs, err := s.bots.Groups()
	if err != nil {
		return nil, err
	}
	f := s.files()
	paths := make(map[string]string, len(f.Projects))
	for _, p := range f.Projects {
		paths[f.Repos[p].ID] = p
	}
	var out []proto.Team
	for _, g := range gs {
		if path, ok := paths[g.Project]; ok && g.Project != "" && g.Template == s.template.ID {
			out = append(out, team(g, path))
		}
	}
	return out, nil
}

func team(g botstore.Group, path string) proto.Team {
	return proto.Team{ID: g.ID, Project: path, Kind: g.Template, PM: g.PM, TerminalID: g.Terminal, CreatedAt: g.CreatedAt}
}

// Dir is the folder Team id's Bots share.
func (s *Store) Dir(id string) string { return bots.TeamDir(filepath.Join(s.state, bots.TeamsDir), id) }

// Reload takes the Teams the database holds, which differ after a project's removal cascaded, and tells
// subscribers when they did. The removed Teams' folders stay.
func (s *Store) Reload() error {
	s.mu.Lock()
	defer s.mu.Unlock()
	next, err := s.load()
	if err != nil || slices.Equal(next, s.teams) {
		return err
	}
	s.publish(next)
	return nil
}

func (s *Store) Subscribe() (<-chan []byte, func()) { return s.hub.Subscribe() }

func (s *Store) List() []proto.Team {
	s.mu.Lock()
	defer s.mu.Unlock()
	return slices.Clone(s.teams)
}

func (s *Store) Get(id string) (proto.Team, bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if i := s.index(id); i >= 0 {
		return s.teams[i], true
	}
	return proto.Team{}, false
}

// Create makes Software house id for project from the template: its bots, the PM among them, and its folder with
// NOTES.md and requests/. A folder already there, as a Team deleted and made again under its id left none,
// keeps what it holds. A project has one Team: the check and the write both happen under mu, so of two creates
// for one project only one lands.
func (s *Store) Create(id, project string, now time.Time) (proto.Team, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if !bots.ValidTeamID(id) {
		return proto.Team{}, fmt.Errorf("%q can't name a team", id)
	}
	if s.index(id) >= 0 {
		return proto.Team{}, ErrExists
	}
	if _, err := s.bots.Group(id); err == nil {
		return proto.Team{}, ErrExists
	} else if !errors.Is(err, botstore.ErrUnknown) {
		return proto.Team{}, err
	}
	path, projectID, ok := s.project(project)
	if !ok {
		return proto.Team{}, registry.ErrUnknownProject
	}
	if slices.ContainsFunc(s.teams, func(t proto.Team) bool { return filepath.Clean(t.Project) == filepath.Clean(path) }) {
		return proto.Team{}, ErrProjectTaken
	}
	if err := os.MkdirAll(filepath.Join(s.Dir(id), "requests"), 0o700); err != nil {
		return proto.Team{}, err
	}
	g, _, err := s.bots.CreateTeam(s.template, id, projectID, now.UnixMilli())
	if err != nil {
		return proto.Team{}, err
	}
	t := team(g, path)
	s.publish(append(slices.Clone(s.teams), t))
	return t, nil
}

func (s *Store) project(path string) (string, string, bool) {
	f := s.files()
	for _, p := range f.Projects {
		if filepath.Clean(p) == filepath.Clean(path) {
			return p, f.Repos[p].ID, true
		}
	}
	return "", "", false
}

// PMBot is Team id's PM, the member whose template key is botstore.PMKey: the bot its PM sessions run as.
func (s *Store) PMBot(id string) (botstore.Bot, error) {
	ms, err := s.bots.Members(id)
	if err != nil {
		return botstore.Bot{}, err
	}
	if len(ms) == 0 {
		if _, err := s.bots.Group(id); errors.Is(err, botstore.ErrUnknown) {
			return botstore.Bot{}, ErrUnknown
		}
	}
	for _, m := range ms {
		if m.TemplateKey == botstore.PMKey {
			return m, nil
		}
	}
	return botstore.Bot{}, fmt.Errorf("team %s: %w", id, errNoPM)
}

// errNoPM is PMBot's error for a Team none of whose members is a PM.
var errNoPM = errors.New("no PM")

// SetPM records the session now the PM of Team id, its agent and its terminal; the terminal becomes the
// PM bot's home chat.
func (s *Store) SetPM(id, agentID, terminalID string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	i := s.index(id)
	if i < 0 {
		return ErrUnknown
	}
	switch pm, err := s.PMBot(id); {
	case err == nil:
		if err := s.bots.SetBotTerminal(pm.ID, terminalID); err != nil {
			return err
		}
	case !errors.Is(err, errNoPM):
		return err
	}
	if err := s.bots.SetGroupSession(id, agentID, terminalID); err != nil {
		return err
	}
	next := slices.Clone(s.teams)
	next[i].PM, next[i].TerminalID = agentID, terminalID
	s.publish(next)
	return nil
}

// Delete removes Team id with the bots made for it, and moves their folders to the trash. Its sessions stay,
// as ordinary sessions. A folder that can't be trashed keeps the Team.
func (s *Store) Delete(id string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	i := s.index(id)
	if i < 0 {
		return ErrUnknown
	}
	if err := s.bots.DeleteTeam(id); err != nil && !errors.Is(err, botstore.ErrUnknown) {
		return err
	}
	s.publish(slices.Delete(slices.Clone(s.teams), i, i+1))
	return nil
}

func (s *Store) index(id string) int {
	return slices.IndexFunc(s.teams, func(t proto.Team) bool { return t.ID == id })
}

// publish takes next and tells subscribers.
func (s *Store) publish(next []proto.Team) {
	s.teams = next
	s.hub.Publish(proto.NewTeamList(next))
}
