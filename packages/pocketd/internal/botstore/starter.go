package botstore

import "database/sql"

// SetStarter keeps the starter whose schedule bot id has yet to be given a project; "" forgets it.
func (s *Store) SetStarter(id, key string) error {
	return s.change(func() error { return updateOne(s.db, `UPDATE bots SET starter = ? WHERE id = ?`, key, id) })
}

// Starters are the starters SetStarter keeps, by bot id.
func (s *Store) Starters() (map[string]string, error) {
	rows, err := s.db.Query(`SELECT id, starter FROM bots WHERE starter != ''`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	kept := map[string]string{}
	for rows.Next() {
		var id, key string
		if err := rows.Scan(&id, &key); err != nil {
			return nil, err
		}
		kept[id] = key
	}
	return kept, rows.Err()
}

// TakeStarter forgets bot id's starter in tx; ErrUnknown when it keeps none.
func TakeStarter(tx *sql.Tx, id string) error {
	return updateOne(tx, `UPDATE bots SET starter = '' WHERE id = ? AND starter != ''`, id)
}
