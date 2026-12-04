package botstore

import (
	"database/sql"
	"errors"
	"fmt"
	"strconv"
)

// MigrateTeams gives every group made from t that has no members yet (a Team 009 copied from 0.1.81) t's
// bots, its lead (whose home chat is the Team's PM session) and their folders, keeping the group's own
// folder and NOTES.md. It sets MetaMigrated once every such group is done, and a run after that does
// nothing; a run cut short makes the remaining groups' bots on the next start. Each group is one
// transaction, so running it again leaves the same rows and folders.
func MigrateTeams(s *Store, t Template, now int64) error {
	var at string
	switch err := s.db.QueryRow(`SELECT value FROM meta WHERE key = ?`, MetaMigrated).Scan(&at); {
	case err == nil:
		return nil
	case !errors.Is(err, sql.ErrNoRows):
		return err
	}
	if err := checkTemplate(t); err != nil {
		return err
	}
	return s.change(func() error {
		gs, err := s.Groups()
		if err != nil {
			return err
		}
		for _, g := range gs {
			if g.Template != t.ID {
				continue
			}
			if ms, err := s.Members(g.ID); err != nil || len(ms) > 0 {
				if err != nil {
					return err
				}
				continue
			}
			if err := seedGroup(s.state, g, t.Notes); err != nil {
				return err
			}
			if _, err := s.populate(&g, t, now, false); err != nil {
				return fmt.Errorf("team %s: %w", g.ID, err)
			}
		}
		_, err = s.db.Exec(`INSERT INTO meta (key, value) VALUES (?, ?)`, MetaMigrated, strconv.FormatInt(now, 10))
		return err
	})
}
