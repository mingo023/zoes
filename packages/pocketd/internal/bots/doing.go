package bots

import (
	"regexp"
	"slices"
	"strings"
	"unicode/utf8"

	"pocketd/internal/proto"
)

const (
	// maxThought is about what two lines of a chat hold, in runes.
	maxThought = 240
	// maxShown bounds what is sent of a tool call, in bytes.
	maxShown = 1 << 10
)

// work is what a session does now: the tool calls that run and its latest thought, newest last.
type work struct {
	member
	items []proto.Item
}

// does takes an item of w's session.
func (w *work) does(it proto.Item) {
	aged := func(x proto.Item) bool { return x.ID == it.ID || x.Kind == "thinking" }
	switch {
	case it.Kind == "thinking":
		if it.Text = thought(it.Text); it.Text != "" {
			w.items = append(slices.DeleteFunc(w.items, aged), it)
		}
	case it.Kind == "assistant":
		w.items = slices.DeleteFunc(w.items, aged)
	case it.Call == nil:
	case it.Call.Status != "running":
		w.items = slices.DeleteFunc(w.items, func(x proto.Item) bool { return x.ID == it.ID })
	default:
		it.Call = brief(*it.Call)
		if i := slices.IndexFunc(w.items, func(x proto.Item) bool { return x.ID == it.ID }); i >= 0 {
			w.items[i] = it
			return
		}
		w.items = append(slices.DeleteFunc(w.items, aged), it)
	}
}

// now is nil while the session does nothing that has a name.
func (w *work) now() *proto.Item {
	if len(w.items) == 0 {
		return nil
	}
	it := w.items[len(w.items)-1]
	return &it
}

// brief is c without what it writes and prints.
func brief(c proto.ToolCall) *proto.ToolCall {
	d := c.Detail
	d.Diff, d.Command = nil, strings.ToValidUTF8(d.Command[:min(len(d.Command), maxShown)], "")
	if len(d.Input) > maxShown {
		d.Input = nil
	}
	return &proto.ToolCall{ToolUseID: c.ToolUseID, Name: c.Name, Detail: d, Status: c.Status}
}

var (
	links    = regexp.MustCompile(`!?\[([^\]]*)\]\([^)]*\)`)
	sentence = regexp.MustCompile(`[.!?] `)
	marks    = regexp.MustCompile("^(?:#+|>|[-*+]|\\d+\\.)\\s+|\\*\\*|__|`")
)

// thought is the end of what an agent thinks, as plain text of whole sentences: its last paragraph.
func thought(text string) string {
	lines := strings.Split(text, "\n")
	for _, line := range slices.Backward(lines) {
		line = marks.ReplaceAllString(links.ReplaceAllString(strings.TrimSpace(line), "$1"), "")
		if line = strings.Join(strings.Fields(line), " "); line != "" {
			return lastSentences(line)
		}
	}
	return ""
}

// lastSentences drops sentences from the start of s until the rest fits, and cuts one too long to fit.
func lastSentences(s string) string {
	for utf8.RuneCountInString(s) > maxThought {
		end := sentence.FindStringIndex(s)
		if end == nil {
			r := []rune(s)
			_, tail, _ := strings.Cut(string(r[len(r)-maxThought:]), " ")
			return "…" + tail
		}
		s = s[end[1]:]
	}
	return s
}

// works keeps what the session of m does now, with the feed's mu held, and says whether there is news for Flush to send.
func (f *feed) works(session string, m member, it proto.Item) bool {
	w := f.work[session]
	if w == nil {
		w = &work{member: m}
		f.work[session] = w
	}
	was := w.now()
	w.does(it)
	now := w.now()
	if was == nil && now == nil || was != nil && now != nil && was.ID == now.ID && was.Text == now.Text {
		return false
	}
	f.moved[session] = m
	return true
}

// rests forgets what session did, as its turn is over.
func (b *Bots) rests(session string, m member) {
	f := &b.chats.feed
	f.mu.Lock()
	if f.work[session] != nil {
		delete(f.work, session)
		f.moved[session] = m
	}
	f.mu.Unlock()
	b.Flush()
}

// Doing is what each session at work does now.
func (b *Bots) Doing() []proto.BotDoing {
	f := &b.chats.feed
	f.mu.Lock()
	defer f.mu.Unlock()
	var out []proto.BotDoing
	for _, w := range f.work {
		if it := w.now(); it != nil {
			out = append(out, proto.NewBotDoing(w.bot, w.thread, it))
		}
	}
	return out
}
