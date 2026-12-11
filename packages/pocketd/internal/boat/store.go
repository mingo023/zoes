package boat

import "database/sql"

// Store keeps the account's API key in the state db.
type Store struct{ db *sql.DB }

func NewStore(db *sql.DB) *Store { return &Store{db} }

// Key is the saved key, or empty when none is.
func (s *Store) Key() string {
	var key string
	s.db.QueryRow(`SELECT api_key FROM boat WHERE id = 1`).Scan(&key)
	return key
}

func (s *Store) SetKey(key string) error {
	_, err := s.db.Exec(`UPDATE boat SET api_key = ? WHERE id = 1`, key)
	return err
}
