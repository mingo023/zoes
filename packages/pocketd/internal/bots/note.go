package bots

import (
	"encoding/json"
	"fmt"
	"log"
	"os"
	"path/filepath"
	"slices"
	"strings"
)

const (
	// MaxPeers is the most threads a session is told of.
	MaxPeers     = 10
	maxPeerReply = 150
)

// Peer is one of a bot's open threads, as its other sessions are told of it.
type Peer struct {
	ID, Title, State, Branch string
	Files                    []string
	Reply                    string
}

func (p Peer) String() string {
	s := fmt.Sprintf("%q (threadId %s), %s", p.Title, p.ID, p.State)
	if p.Branch != "" {
		s += ", branch " + p.Branch
	}
	if len(p.Files) > 0 {
		s += ", editing " + strings.Join(p.Files, ", ")
	}
	if reply := []rune(oneLine(p.Reply)); len(reply) > maxPeerReply {
		s += fmt.Sprintf(". Last said: %q", string(reply[:maxPeerReply])+"…")
	} else if len(reply) > 0 {
		s += fmt.Sprintf(". Last said: %q", string(reply))
	}
	return s
}

// known is what a session knows of its bot.
type known struct {
	Name    string            `json:"name"`
	Project string            `json:"project"`
	Soul    string            `json:"soul"`
	Lines   []string          `json:"lines"`
	Notes   map[string]string `json:"notes"` // by file name, a hash
	Threads []string          `json:"threads"`
}

// given is what a session was told: in its instructions, and by now.
type given struct {
	Start known `json:"start"`
	Now   known `json:"now"`
}

func (b *Bots) known(bot string) (known, error) {
	x, ok := b.Get(bot)
	if !ok {
		return known{}, ErrUnknown
	}
	k := known{Name: x.Name, Project: x.Project}
	var err error
	if k.Soul, err = part(b.Dir(bot), soulFile); err != nil {
		return k, err
	}
	if k.Lines, err = b.lines(bot); err != nil {
		return k, err
	}
	k.Notes = map[string]string{}
	files, err := filepath.Glob(filepath.Join(b.Dir(bot), notesDir, "*.md"))
	for _, f := range files {
		if raw, err := os.ReadFile(f); err == nil {
			k.Notes[filepath.Base(f)] = lineID(string(raw))
		}
	}
	return k, err
}

// Told notes that agent knows the bot's soul and memory as they are now, which its instructions just gave it.
func (b *Bots) Told(agent string) {
	bot := b.ID(agent)
	if bot == "" {
		return
	}
	k, err := b.known(bot)
	if err == nil {
		err = b.give(agent, bot, given{k, k})
	}
	if err != nil {
		log.Printf("bot %s: %v", bot, err)
	}
}

// Forgot has agent told again what it heard since its start, which a compaction or a rewind took from it.
func (b *Bots) Forgot(agent string) {
	bot := b.ID(agent)
	if bot == "" {
		return
	}
	if g, ok := b.given(agent); ok {
		g.Now = g.Start
		if err := b.give(agent, bot, g); err != nil {
			log.Printf("bot %s: %v", bot, err)
		}
	}
}

func (b *Bots) given(agent string) (given, bool) {
	var g given
	var raw string
	ok := b.db.QueryRow(`SELECT given FROM zoes_bot_given WHERE session = ?`, agent).Scan(&raw) == nil && json.Unmarshal([]byte(raw), &g) == nil
	return g, ok
}

func (b *Bots) give(agent, bot string, g given) error {
	raw, _ := json.Marshal(g)
	_, err := b.db.Exec(`INSERT INTO zoes_bot_given (session, bot_id, given) VALUES (?, ?, ?) ON CONFLICT (session) DO UPDATE SET given = excluded.given`, agent, bot, string(raw))
	return err
}

// Note is what to tell agent ahead of its next turn: what changed in its bot's soul and memory and with the other
// threads since it was last told, "" for nothing. told keeps that it was, once the turn is sent.
func (b *Bots) Note(agent string) (note string, told func()) {
	none := func() {}
	bot := b.ID(agent)
	if bot == "" {
		return "", none
	}
	now, err := b.known(bot)
	if err != nil {
		log.Printf("bot %s: %v", bot, err)
		return "", none
	}
	g, _ := b.given(agent)
	if b.Peers != nil {
		for _, p := range b.Peers(b.open(bot, agent)) {
			now.Threads = append(now.Threads, p.String())
		}
	}
	note = b.changes(bot, g.Now, now)
	if note == "" {
		return "", none
	}
	return note, func() {
		if err := b.give(agent, bot, given{g.Start, now}); err != nil {
			log.Printf("bot %s: %v", bot, err)
		}
	}
}

// open are the bot's threads that aren't done, but for agent.
func (b *Bots) open(bot, agent string) []string {
	return slices.DeleteFunc(b.Threads(bot), func(id string) bool {
		b.mu.Lock()
		defer b.mu.Unlock()
		return id == agent || b.threads[id].done
	})
}

func (b *Bots) changes(bot string, was, now known) string {
	var out []string
	quoted := func(title string, lines []string) {
		if len(lines) > 0 {
			out = append(out, title+"\n"+quote(strings.Join(lines, "\n")))
		}
	}
	if was.Name != now.Name {
		out = append(out, "The user renamed you: you are "+now.Name+" now.")
	}
	switch {
	case was.Project == now.Project:
	case now.Project == "":
		out = append(out, "You have no project of your own any more.")
	default:
		out = append(out, "You now work on the project at "+now.Project+".")
	}
	if was.Soul != now.Soul {
		quoted("The user changed your soul. It now says:", []string{now.Soul})
	}
	less := func(a, b []string) []string {
		return slices.DeleteFunc(slices.Clone(a), func(l string) bool { return slices.Contains(b, l) })
	}
	quoted("Added to your memory:", less(now.Lines, was.Lines))
	quoted("No longer in your memory:", less(was.Lines, now.Lines))
	var notes []string
	for name, hash := range now.Notes {
		if was.Notes[name] != hash {
			notes = append(notes, filepath.Join(b.Dir(bot), notesDir, name))
		}
	}
	slices.Sort(notes)
	quoted("Topic notes that changed:", notes)
	switch {
	case slices.Equal(was.Threads, now.Threads):
	case len(now.Threads) == 0:
		out = append(out, "None of your other threads is open now.")
	default:
		quoted("Your other open threads:", now.Threads)
	}
	if len(out) == 0 {
		return ""
	}
	return "From Zoes, for your information. The user didn't write this.\n\n" + strings.Join(out, "\n\n")
}
