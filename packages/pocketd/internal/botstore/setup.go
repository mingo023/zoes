package botstore

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"unicode/utf8"
)

// MaxSoul is the largest SOUL.md a bot writes when it finishes its first-run setup.
const MaxSoul = 64 << 10

// ErrSetupDone refuses a second end of setup: the bot is past its first run, and edits SOUL.md as any file of
// its folder from now on.
var ErrSetupDone = errors.New("This bot's first-run setup is already done")

// CheckSoul refuses a soul a bot can't finish its setup with: blank, over MaxSoul, or not UTF-8 text.
func CheckSoul(soul string) error {
	switch {
	case strings.TrimSpace(soul) == "":
		return errors.New("The soul is empty: write who you are, your job and how you work")
	case len(soul) > MaxSoul:
		return fmt.Errorf("The soul is %d bytes; keep it under %d", len(soul), MaxSoul)
	case !utf8.ValidString(soul):
		return errors.New("The soul must be UTF-8 text")
	}
	return nil
}

// FinishSetup ends bot id's first-run setup: soul, trimmed to end in one newline, replaces its SOUL.md and
// first_run clears, so its turns stop carrying the first-run rules. It gives the bot as it now is. The soul is
// written before the flag clears: a failure in between leaves the bot in its first run, to call it again.
func (s *Store) FinishSetup(id, soul string) (Bot, error) {
	if err := CheckSoul(soul); err != nil {
		return Bot{}, err
	}
	var b Bot
	err := s.change(func() error {
		var err error
		if b, err = s.Bot(id); err != nil {
			return err
		}
		if !b.FirstRun {
			return ErrSetupDone
		}
		if err := replaceFile(BotDir(s.state, id), "SOUL.md", []byte(strings.TrimSpace(soul)+"\n")); err != nil {
			return err
		}
		if err := updateOne(s.db, `UPDATE bots SET first_run = 0 WHERE id = ?`, id); err != nil {
			return err
		}
		b.FirstRun = false
		return nil
	})
	if err != nil {
		return Bot{}, err
	}
	return b, nil
}

// pastSetup marks every member of group past its first-run setup: the bots made for a Team that already ran.
func pastSetup(q querier, group string) error {
	_, err := q.Exec(`UPDATE bots SET first_run = 0 WHERE id IN (SELECT bot_id FROM group_members WHERE group_id = ?)`, group)
	return err
}

// replaceFile writes name in dir (0600) by one rename, through os.Root so a symlink a run left in dir can't lead
// the write out of it.
func replaceFile(dir, name string, body []byte) error {
	root, err := os.OpenRoot(dir)
	if err != nil {
		return err
	}
	defer root.Close()
	tmp := "." + filepath.Base(name) + ".tmp-" + NewID("", 5)
	if err := root.WriteFile(tmp, body, 0o600); err != nil {
		return err
	}
	if err := root.Rename(tmp, name); err != nil {
		root.Remove(tmp)
		return err
	}
	return nil
}
