package botstore

import (
	"database/sql"
	"errors"
	"fmt"
	"strconv"
)

// MigrateTeams first adopts any Team 0.1.81 made after 009 ran (adoptTeams). It then gives every group made from t that has no members yet (a Team 009 copied from 0.1.81) t's
// bots, its lead (whose home chat is the Team's PM session) and their folders, keeping the group's own
// folder and NOTES.md. It sets MetaMigrated once every such group is done, and a run after that does
// nothing; a run cut short makes the remaining groups' bots on the next start. Each group is one
// transaction, so running it again leaves the same rows and folders.
func MigrateTeams(s *Store, t Template, now int64) error {
	if err := adoptTeams(s, t, now); err != nil {
		return err
	}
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
			// A Team that existed before bots already ran: its bots are past their first-run setup.
			if err := pastSetup(s.db, g.ID); err != nil {
				return err
			}
		}
		_, err = s.db.Exec(`INSERT INTO meta (key, value) VALUES (?, ?)`, MetaMigrated, strconv.FormatInt(now, 10))
		return err
	})
}

// adoptTeams copies into bot_groups each teams row that has none: a Team a pocketd rolled back to 0.1.81 made
// after 009 ran, which copies teams once (teams stays a frozen 0.1.81 copy that only a rolled-back pocketd writes).
// It maps the row as 009 does and, for t's kind, makes t's bots in the same transaction, the PM leading on the
// Team's session, so a row is either fully adopted or left for the next start. Running it twice changes nothing.
func adoptTeams(s *Store, t Template, now int64) error {
	rows, err := s.db.Query(`SELECT t.id, COALESCE(t.project_id, ''), t.kind, t.pm, t.terminal, t.created_at FROM teams t
WHERE NOT EXISTS (SELECT 1 FROM bot_groups g WHERE g.id = t.id) ORDER BY t.position`)
	if err != nil {
		return err
	}
	var gs []Group
	for rows.Next() {
		g := Group{Name: "Software house", GitHubIdentity: IdentityApp}
		if err := rows.Scan(&g.ID, &g.Project, &g.Template, &g.PM, &g.Terminal, &g.CreatedAt); err != nil {
			rows.Close()
			return err
		}
		g.Folder = "teams/" + g.ID
		gs = append(gs, g)
	}
	rows.Close()
	if err := rows.Err(); err != nil || len(gs) == 0 {
		return err
	}
	if err := checkTemplate(t); err != nil {
		return err
	}
	return s.change(func() error {
		for _, g := range gs {
			if g.Template != t.ID {
				if err := insertGroup(s.db, &g); err != nil {
					return fmt.Errorf("team %s: %w", g.ID, err)
				}
				continue
			}
			if err := seedGroup(s.state, g, t.Notes); err != nil {
				return err
			}
			if _, err := s.populate(&g, t, now, true); err != nil {
				return fmt.Errorf("team %s: %w", g.ID, err)
			}
			if err := pastSetup(s.db, g.ID); err != nil {
				return err
			}
		}
		return nil
	})
}
