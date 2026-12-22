package automation

import (
	"crypto/rand"
	"database/sql"

	"pocketd/internal/proto"
)

// Add saves a under the id it names, unless an automation has it already. also runs in the same transaction.
func (s *Store) Add(a proto.Automation, also func(*sql.Tx) error) error {
	if !a.Valid() {
		return ErrInvalid
	}
	if a.Webhook && a.WebhookToken == "" {
		a.WebhookToken = rand.Text()
	}
	return s.commit(func(f *File) error {
		if f.find(a.ID) >= 0 {
			return errNoChange
		}
		f.Automations = append(f.Automations, a)
		return nil
	}, also)
}

// Touch says the list clients see changed though nothing in the store did.
func (s *Store) Touch() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.wake()
}
