package botstore

import (
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
)

// groupNotes is what a new group's NOTES.md holds when no template gives it one.
const groupNotes = "# Notes\n\nWhat this group's bots keep for each other: preferences, decisions, environments. Never secrets.\n"

// BotDir is bot id's folder under state: SOUL.md, MEMORY.md, memory/ and skills/. Bot ids start "bot_", so
// they never meet the plugin folders extracted beside them (state/bots/software-house-<sha>).
func BotDir(state, id string) string { return filepath.Join(state, "bots", id) }

// Dir is bot id's own folder in this store's state, state/bots/<id>.
func (s *Store) Dir(id string) string { return BotDir(s.state, id) }

// SkillsDir is the skills a bot's runs are given, read-only to the bot.
func SkillsDir(state, id string) string { return filepath.Join(BotDir(state, id), "skills") }

// GroupDir is group g's folder, where its NOTES.md lives.
func GroupDir(state string, g Group) string { return filepath.Join(state, g.Folder) }

// seedBot makes bot id's folder: SOUL.md holding soul, an empty MEMORY.md, memory/, and skills/ holding
// skills (path under skills/ -> content). A file already there keeps what it holds.
func seedBot(state, id string, soul []byte, skills map[string][]byte) error {
	for name := range skills {
		if !filepath.IsLocal(name) {
			return fmt.Errorf("skill file %q leaves the skills folder", name)
		}
	}
	dir := BotDir(state, id)
	for _, d := range []string{filepath.Join(dir, "memory"), SkillsDir(state, id)} {
		if err := os.MkdirAll(d, 0o700); err != nil {
			return err
		}
	}
	if err := writeNew(filepath.Join(dir, "SOUL.md"), soul); err != nil {
		return err
	}
	if err := writeNew(filepath.Join(dir, "MEMORY.md"), nil); err != nil {
		return err
	}
	for name, body := range skills {
		path := filepath.Join(SkillsDir(state, id), name)
		if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
			return err
		}
		if err := writeNew(path, body); err != nil {
			return err
		}
	}
	return nil
}

// seedGroup makes group g's folder with NOTES.md holding notes. A folder or NOTES.md already there, as a
// Team deleted and made again under its id leaves none, keeps what it holds.
func seedGroup(state string, g Group, notes []byte) error {
	dir := GroupDir(state, g)
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return err
	}
	return writeNew(filepath.Join(dir, "NOTES.md"), notes)
}

// writeNew writes body to a new file at path (0600). A file already there keeps what it holds.
func writeNew(path string, body []byte) error {
	f, err := os.OpenFile(path, os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0o600)
	if errors.Is(err, fs.ErrExist) {
		return nil
	}
	if err != nil {
		return err
	}
	_, err = f.Write(body)
	return errors.Join(err, f.Close())
}
