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
	Key    string
	Claude string
	GitHub string
	// Size is what new sandboxes get.
	Size instabox.Size
}

type Store struct{ db *sql.DB }

func NewStore(db *sql.DB) *Store { return &Store{db} }

func (s *Store) Load() Account {
	var a Account
	s.db.QueryRow(`SELECT api_key, claude_token, github_token, vcpus, mem_mib FROM sandbox_account WHERE id = 1`).Scan(&a.Key, &a.Claude, &a.GitHub, &a.Size.VCPUs, &a.Size.MemMiB)
	return a
}

func (s *Store) set(assignment string, values ...any) error {
	_, err := s.db.Exec(`UPDATE sandbox_account SET `+assignment+` WHERE id = 1`, values...)
	return err
}

// Connect keeps key once Instabox takes it.
func (s *Service) Connect(ctx context.Context, key string) error {
	a, err := instabox.New(s.API, key).Account(ctx)
	if err != nil {
		return err
	}
	size := s.Store.Load().Size
	if !slices.Contains(a.Sizes, size) && len(a.Sizes) > 0 {
		size = a.Sizes[0]
	}
	return s.Store.set("api_key = ?, vcpus = ?, mem_mib = ?", key, size.VCPUs, size.MemMiB)
}

// Disconnect forgets the key and the logins kept for new sandboxes. It is refused while there are sandboxes, which
// nothing here could pause or delete without the key.
func (s *Service) Disconnect() error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if slices.ContainsFunc(s.all, func(sb *Sandbox) bool {
		return sb.State != proto.SandboxDeleted && (sb.Host != "" || sb.Lost || sb.State == proto.SandboxStarting)
	}) {
		return errors.New("Delete your sandboxes first. Instabox bills for them until then.")
	}
	return s.Store.set("api_key = '', claude_token = '', github_token = '', vcpus = 0, mem_mib = 0")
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
