package sandbox

import (
	"cmp"
	"context"
	"database/sql"
	"errors"
	"slices"

	"pocketd/internal/instabox"
	"pocketd/internal/proto"
)

type Account struct {
	Key string
	// Org is whose the key is.
	Org    string
	Claude string
	GitHub string
	// Size is what new sandboxes get.
	Size instabox.Size
}

type Store struct{ db *sql.DB }

func NewStore(db *sql.DB) *Store { return &Store{db} }

func (s *Store) Load() Account {
	var a Account
	s.db.QueryRow(`SELECT api_key, org, claude_token, github_token, vcpus, mem_mib FROM sandbox_account WHERE id = 1`).Scan(&a.Key, &a.Org, &a.Claude, &a.GitHub, &a.Size.VCPUs, &a.Size.MemMiB)
	return a
}

func (s *Store) set(assignment string, values ...any) error {
	_, err := s.db.Exec(`UPDATE sandbox_account SET `+assignment+` WHERE id = 1`, values...)
	return err
}

// Connect keeps key once Instabox takes it. Another account's is refused while there are sandboxes, which it can't see.
func (s *Service) Connect(ctx context.Context, key string) error {
	a, err := instabox.New(s.API, key).Account(ctx)
	if err != nil {
		return err
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	saved := s.Store.Load()
	if saved.Org != "" && saved.Org != a.Org && s.anyLeft() {
		return errors.New("This key is for another Instabox account. Delete your sandboxes first, or use a key from the account they are on.")
	}
	size := saved.Size
	if !slices.Contains(a.Sizes, size) && len(a.Sizes) > 0 {
		size = a.Sizes[0]
	}
	return s.Store.set("api_key = ?, org = ?, vcpus = ?, mem_mib = ?", key, a.Org, size.VCPUs, size.MemMiB)
}

// Disconnect forgets the key and the logins kept for new sandboxes. It is refused while there are sandboxes, which
// nothing here could pause or delete without the key.
func (s *Service) Disconnect() error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.anyLeft() {
		return errors.New("Delete your sandboxes first. Instabox bills for them until then.")
	}
	return s.Store.set("api_key = '', org = '', claude_token = '', github_token = '', vcpus = 0, mem_mib = 0")
}

// anyLeft is whether a sandbox may still have a machine; s.mu is held.
func (s *Service) anyLeft() bool {
	return slices.ContainsFunc(s.all, func(sb *Sandbox) bool {
		return sb.State != proto.SandboxDeleted && (sb.Host != "" || sb.Lost || sb.State == proto.SandboxStarting)
	})
}

func (s *Service) SetSize(size instabox.Size) error {
	return s.Store.set("vcpus = ?, mem_mib = ?", size.VCPUs, size.MemMiB)
}

// Client is nil while no key is saved.
func (s *Store) Client(api string) *instabox.Client {
	if a := s.Load(); a.Key != "" {
		return instabox.New(api, a.Key)
	}
	return nil
}

// Account is what the user sees of the account; one Instabox can't answer for still shows connected, without sizes.
func (s *Service) Account(ctx context.Context, id string) proto.SandboxAccount {
	saved := s.Store.Load()
	out := proto.NewSandboxAccount(id)
	c := s.Store.Client(s.API)
	if c == nil {
		return out
	}
	a, err := c.Account(ctx)
	if instabox.Unauthorized(err) {
		return out
	}
	out.Connected, out.Claude, out.GitHub = true, saved.Claude != "", saved.GitHub != ""
	if err != nil {
		return out
	}
	out.Name, out.Free = a.Name, a.Free
	size := saved.Size
	if !slices.Contains(a.Sizes, size) && len(a.Sizes) > 0 {
		size = a.Sizes[0]
	}
	for _, z := range a.Sizes {
		out.Sizes = append(out.Sizes, proto.SandboxSize{VCPUs: z.VCPUs, MemMiB: z.MemMiB, Hourly: z.Hourly(), Chosen: z == size})
	}
	slices.SortFunc(out.Sizes, func(a, b proto.SandboxSize) int {
		return cmp.Or(cmp.Compare(a.VCPUs, b.VCPUs), cmp.Compare(a.MemMiB, b.MemMiB))
	})
	return out
}
