package botstore

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path"
	"path/filepath"
	"strings"
	"unicode/utf8"
)

// MaxBotFile is the largest file a client may read or write in a bot's folder.
const MaxBotFile = 1 << 20

var (
	// ErrStaleFile refuses a write whose base is not the file's revision now: it changed since the client read it.
	ErrStaleFile = errors.New("This file changed since you opened it")
	// ErrBadPath refuses a path that isn't a file of a bot's folder a client may open, or, writing, change.
	ErrBadPath = errors.New("That isn't a file of this bot you can open here")
)

// BotFile is a file of a bot's folder as a client sees it. Path uses slashes; Revision is Content's sha256 in hex,
// "" for a file not there yet.
type BotFile struct{ Path, Content, Revision string }

// Revision is the revision of a file holding body.
func Revision(body []byte) string {
	sum := sha256.Sum256(body)
	return hex.EncodeToString(sum[:])
}

// clientPath is p cleaned when it names a file a client may read: SOUL.md, MEMORY.md, one under memory/ or, read
// only, one under skills/ (a skill changes only through a draft and its approval). A write takes .md files only.
func clientPath(p string, write bool) (string, error) {
	p = path.Clean(strings.ReplaceAll(p, `\`, "/"))
	if p == "." || !fs.ValidPath(p) {
		return "", ErrBadPath
	}
	switch {
	case p == "SOUL.md", p == "MEMORY.md":
	case strings.HasPrefix(p, "memory/") && (!write || strings.HasSuffix(p, ".md")):
	case strings.HasPrefix(p, "skills/") && !write:
	default:
		return "", ErrBadPath
	}
	return p, nil
}

// ReadBotFile is file p of bot id's folder; one not there yet reads as empty with no revision.
func (s *Store) ReadBotFile(id, p string) (BotFile, error) {
	p, err := clientPath(p, false)
	if err != nil {
		return BotFile{}, err
	}
	if _, err := s.Bot(id); err != nil {
		return BotFile{}, err
	}
	return readBotFile(BotDir(s.state, id), p)
}

// readBotFile reads p inside dir through os.Root, so no symlink leads it out of dir.
func readBotFile(dir, p string) (BotFile, error) {
	root, err := os.OpenRoot(dir)
	if err != nil {
		return BotFile{}, err
	}
	defer root.Close()
	name := filepath.FromSlash(p)
	info, err := root.Stat(name)
	if errors.Is(err, fs.ErrNotExist) {
		return BotFile{Path: p}, nil
	}
	if err != nil {
		return BotFile{}, err
	}
	if !info.Mode().IsRegular() || info.Size() > MaxBotFile {
		return BotFile{}, fmt.Errorf("%s isn't a text file of at most 1 MiB", p)
	}
	body, err := root.ReadFile(name)
	if err != nil {
		return BotFile{}, err
	}
	if !utf8.Valid(body) {
		return BotFile{}, fmt.Errorf("%s isn't text", p)
	}
	return BotFile{Path: p, Content: string(body), Revision: Revision(body)}, nil
}

// WriteBotFile replaces file p of bot id's folder with content when base is the revision it has now ("" for a file
// not there yet) and gives it as written. Otherwise it gives the file as it is now with ErrStaleFile, for the
// client's "Keep mine / Use theirs". A bot's run may still change the file between the check and the rename.
func (s *Store) WriteBotFile(id, p, content, base string) (BotFile, error) {
	if s.ro {
		return BotFile{}, errReadOnly
	}
	p, err := clientPath(p, true)
	if err != nil {
		return BotFile{}, err
	}
	if len(content) > MaxBotFile || !utf8.ValidString(content) {
		return BotFile{}, fmt.Errorf("%s must be text of at most 1 MiB", p)
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if _, err := s.Bot(id); err != nil {
		return BotFile{}, err
	}
	dir := BotDir(s.state, id)
	now, err := readBotFile(dir, p)
	if err != nil {
		return BotFile{}, err
	}
	if now.Revision != base {
		return now, ErrStaleFile
	}
	root, err := os.OpenRoot(dir)
	if err != nil {
		return BotFile{}, err
	}
	defer root.Close()
	name := filepath.FromSlash(p)
	if err := root.MkdirAll(filepath.Dir(name), 0o700); err != nil {
		return BotFile{}, err
	}
	tmp := name + ".tmp-" + NewID("", 5)
	if err := root.WriteFile(tmp, []byte(content), 0o600); err != nil {
		return BotFile{}, err
	}
	if err := root.Rename(tmp, name); err != nil {
		root.Remove(tmp)
		return BotFile{}, err
	}
	return BotFile{Path: p, Content: content, Revision: Revision([]byte(content))}, nil
}
