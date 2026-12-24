package bots

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"time"

	"pocketd/internal/atomicfile"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

var (
	ErrLine   = &orch.Failure{Code: proto.CodeBotMemory, Message: "The bot no longer remembers this line"}
	ErrNoUndo = &orch.Failure{Code: proto.CodeBotMemory, Message: "This line can't be undone"}
	ErrFull   = &orch.Failure{Code: proto.CodeBotMemory, Message: "The memory is full. Replace or remove lines first"}
	ErrTopic  = &orch.Failure{Code: proto.CodeBotMemory, Message: "A topic is a short name of letters, digits and dashes"}
	ErrLong   = &orch.Failure{Code: proto.CodeBotMemory, Message: "This is too long to remember"}
)

// Who writes a memory line.
const (
	byUser = "user"
	byBot  = "bot"
)

func lineID(text string) string {
	sum := sha256.Sum256([]byte(text))
	return hex.EncodeToString(sum[:8])
}

// lineOf is the memory a line of the file holds, "" for none.
func lineOf(raw string) string {
	return strings.TrimSpace(strings.TrimPrefix(strings.TrimSpace(raw), "- "))
}

func oneLine(text string) string { return strings.Join(strings.Fields(text), " ") }

func readFile(path string) (string, error) {
	raw, err := os.ReadFile(path)
	if err != nil && !os.IsNotExist(err) {
		return "", err
	}
	return string(raw), nil
}

func (b *Bots) lines(bot string) ([]string, error) {
	text, err := readFile(filepath.Join(b.Dir(bot), memoryFile))
	if err != nil {
		return nil, err
	}
	var out []string
	for raw := range strings.Lines(text) {
		if l := lineOf(raw); l != "" {
			out = append(out, l)
		}
	}
	return out, nil
}

// Memory is the bot's soul and the lines it remembers, each with where it came from when that is known.
func (b *Bots) Memory(bot string) (string, []proto.MemoryLine, error) {
	if _, ok := b.Get(bot); !ok {
		return "", nil, ErrUnknown
	}
	soul, err := readFile(filepath.Join(b.Dir(bot), soulFile))
	if err != nil {
		return "", nil, err
	}
	texts, err := b.lines(bot)
	if err != nil {
		return "", nil, err
	}
	from, err := b.sources(bot)
	if err != nil {
		return "", nil, err
	}
	out := make([]proto.MemoryLine, len(texts))
	for i, text := range texts {
		out[i] = proto.MemoryLine{ID: lineID(text), Text: text}
		if s, ok := from[text]; ok {
			out[i].By, out[i].AgentID, out[i].At = s.By, s.AgentID, s.At
		}
	}
	return soul, out, nil
}

func (b *Bots) sources(bot string) (map[string]proto.MemoryLine, error) {
	rows, err := b.db.Query(`SELECT line, author, session, created_at FROM zoes_bot_memory WHERE bot_id = ? AND line != '' ORDER BY id`, bot)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	out := map[string]proto.MemoryLine{}
	for rows.Next() {
		var l proto.MemoryLine
		if err := rows.Scan(&l.Text, &l.By, &l.AgentID, &l.At); err != nil {
			return nil, err
		}
		out[l.Text] = l
	}
	return out, rows.Err()
}

// write changes a file of the bot's folder from what it holds now, and tells who shows the memory.
func (b *Bots) write(bot, name string, change func(text string) (string, error)) error {
	b.writing.Lock()
	defer b.writing.Unlock()
	if _, ok := b.Get(bot); !ok {
		return ErrUnknown
	}
	path := filepath.Join(b.Dir(bot), name)
	text, err := readFile(path)
	if err != nil {
		return err
	}
	next, err := change(text)
	if err != nil || next == text {
		return err
	}
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		return err
	}
	if err := atomicfile.Write(path, []byte(next), 0o600); err != nil {
		return err
	}
	b.hub.Publish(proto.NewBotMemoryChanged(bot))
	return nil
}

func (b *Bots) SetSoul(bot, text string) error {
	if len(text) > proto.MaxSoul {
		return ErrLong
	}
	return b.write(bot, soulFile, func(string) (string, error) { return text, nil })
}

// SetLine adds text to the bot's memory, or puts it in the place of line id. An empty text forgets the line.
func (b *Bots) SetLine(bot, id, text string) error {
	return b.setLine(bot, func(l string) bool { return id != "" && lineID(l) == id }, id == "", text, byUser, "")
}

func (b *Bots) setLine(bot string, is func(string) bool, add bool, text, by, session string) error {
	text = lineOf(oneLine(text))
	if len(text) > proto.MaxMemoryLine {
		return ErrLong
	}
	return b.write(bot, memoryFile, func(file string) (string, error) {
		raw, i := find(file, is)
		was := ""
		switch {
		case !add && i < 0:
			return "", ErrLine
		case !add:
			was = lineOf(raw[i])
		}
		if text == was {
			return file, nil
		}
		if _, same := find(file, func(l string) bool { return l == text }); text != "" && same >= 0 {
			if add {
				return file, nil
			}
			// It says what another line already does.
			text = ""
		}
		next := put(raw, i, text)
		if len(next) > maxPart && len(next) > len(file) {
			return "", ErrFull
		}
		_, err := b.db.Exec(`INSERT INTO zoes_bot_memory (bot_id, line, was, author, session, created_at) VALUES (?, ?, ?, ?, ?, ?)`,
			bot, text, was, by, session, time.Now().UnixMilli())
		return next, err
	})
}

// find splits file in lines, and finds the first that holds a memory is says yes to; -1 for none.
func find(file string, is func(string) bool) ([]string, int) {
	raw := strings.Split(strings.TrimRight(file, "\n"), "\n")
	return raw, slices.IndexFunc(raw, func(r string) bool { l := lineOf(r); return l != "" && is(l) })
}

// put is raw with text in place of line i, or at the end for -1; an empty text drops the line.
func put(raw []string, i int, text string) string {
	switch {
	case i < 0:
		raw = append(raw, "- "+text)
	case text == "":
		raw = slices.Delete(raw, i, i+1)
	default:
		raw[i] = "- " + text
	}
	file := strings.TrimLeft(strings.Join(raw, "\n"), "\n")
	if file == "" {
		return ""
	}
	return file + "\n"
}

// Undo takes back what was last done to line id: an added one goes, a replaced one reads as before, a forgotten one
// returns.
func (b *Bots) Undo(bot, id string) error {
	return b.write(bot, memoryFile, func(file string) (string, error) {
		type change struct {
			row       int64
			line, was string
		}
		var last *change
		rows, err := b.db.Query(`SELECT id, line, was FROM zoes_bot_memory WHERE bot_id = ? ORDER BY id DESC`, bot)
		if err != nil {
			return "", err
		}
		for rows.Next() && last == nil {
			var c change
			if err = rows.Scan(&c.row, &c.line, &c.was); err != nil {
				break
			}
			if lineID(c.line) == id || c.line == "" && lineID(c.was) == id {
				last = &c
			}
		}
		rows.Close()
		if err = errors.Join(err, rows.Err()); err != nil {
			return "", err
		}
		raw, i := find(file, func(l string) bool { return lineID(l) == id })
		if last == nil || (last.line == "") != (i < 0) {
			return "", ErrNoUndo
		}
		_, err = b.db.Exec(`DELETE FROM zoes_bot_memory WHERE id = ?`, last.row)
		return put(raw, i, last.was), err
	})
}

// Remember is what a session of the bot asks its memory to change.
type Remember struct {
	Action string // add, replace, remove or note
	Text   string
	// Old is the line replaced or removed, or words only it has.
	Old string
	// Topic names the note.
	Topic string
}

// Remember changes the memory of the bot session works for.
func (b *Bots) Remember(session string, r Remember) error {
	bot := b.ID(session)
	if bot == "" {
		return ErrUnknown
	}
	if r.Action == "note" {
		return b.note(bot, r.Topic, r.Text)
	}
	if r.Action != "remove" && oneLine(r.Text) == "" {
		return &orch.Failure{Code: orch.CodeInvalid, Message: "text is the line to remember"}
	}
	switch r.Action {
	case "add":
		return b.setLine(bot, func(string) bool { return false }, true, r.Text, byBot, session)
	case "remove":
		r.Text = ""
	case "replace":
	default:
		return &orch.Failure{Code: orch.CodeInvalid, Message: "action is add, replace, remove or note"}
	}
	texts, err := b.lines(bot)
	if err != nil {
		return err
	}
	old := lineOf(oneLine(r.Old))
	var hits []string
	for _, l := range texts {
		if l == old {
			hits = []string{l}
			break
		}
		if old != "" && strings.Contains(l, old) {
			hits = append(hits, l)
		}
	}
	if len(hits) != 1 {
		return &orch.Failure{Code: orch.CodeInvalid, Message: "old must match exactly one line. The memory is:\n" + strings.Join(texts, "\n")}
	}
	return b.setLine(bot, func(l string) bool { return l == hits[0] }, false, r.Text, byBot, session)
}

var topicName = regexp.MustCompile(`^[a-z0-9][a-z0-9-]{0,63}$`)

func (b *Bots) note(bot, topic, text string) error {
	topic = strings.TrimSuffix(strings.ToLower(strings.TrimSpace(topic)), ".md")
	if !topicName.MatchString(topic) {
		return ErrTopic
	}
	if len(text) > proto.MaxSoul {
		return ErrLong
	}
	return b.write(bot, filepath.Join(notesDir, topic+".md"), func(string) (string, error) {
		return strings.TrimSpace(text) + "\n", nil
	})
}
