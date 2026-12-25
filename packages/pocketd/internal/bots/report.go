package bots

import (
	"fmt"
	"log"
	"slices"
	"strings"
	"unicode/utf8"

	"pocketd/internal/proto"
)

// maxReports bounds the answers one wake carries, shared among its threads.
const maxReports = 16 << 10

// update is one thread's report as the main chat hears it.
type update struct {
	id, title string
	report
	text string
}

// tell gives the bot's main chat the reports that wait, once it is idle: the end of its turn calls it again.
func (b *Bots) tell(bot string) {
	b.chats.telling.Lock()
	defer b.chats.telling.Unlock()
	x, ok := b.Get(bot)
	if !ok || x.AgentID == "" {
		return
	}
	if s := b.Sessions.Status(x.AgentID); s == "" || busy(s) {
		return
	}
	news, open, alone := b.news(bot)
	if len(news) == 0 {
		return
	}
	for i, n := range news {
		if m, ok := b.message(bot, n.Message); ok {
			news[i].text = m.Text
		}
	}
	b.mark(news, true)
	if err := b.Sessions.Wake(x.AgentID, wake(news, open, alone)); err != nil {
		b.mark(news, false)
		log.Printf("bot %s: telling it of its threads: %v", bot, err)
		return
	}
	for _, n := range news {
		if n.Shown {
			continue
		}
		if err := b.showReport(bot, n); err != nil {
			log.Printf("bot %s: report of thread %s: %v", bot, n.id, err)
		}
	}
}

// mark says whether the main chat is being told news. A report that came since stays as it is.
func (b *Bots) mark(news []update, telling bool) {
	b.mu.Lock()
	defer b.mu.Unlock()
	for _, n := range news {
		was := n.report
		if !telling {
			was.Telling, was.Shown = true, true
		}
		t := b.threads[n.id]
		if t == nil || t.untold == nil || *t.untold != was {
			continue
		}
		t.untold.Telling, t.untold.Shown, t.heard = telling, telling || n.Shown, false
		if err := b.save(t); err != nil {
			log.Printf("bot %s: thread %s: %v", t.BotID, n.id, err)
		}
	}
}

// hears notes that the main chat's turn began: it is the one that hears what it is being told.
func (b *Bots) hears(bot string) {
	b.mu.Lock()
	defer b.mu.Unlock()
	for _, t := range b.threads {
		if t.BotID == bot && t.untold != nil && t.untold.Telling {
			t.heard = true
		}
	}
}

// heardOut drops the reports the main chat's turn heard, now that it is over. One cut short hears them again. The end of
// a turn may be heard of only after the next was told of a report.
func (b *Bots) heardOut(bot string, cut bool) {
	b.mu.Lock()
	defer b.mu.Unlock()
	for _, t := range b.threads {
		if t.BotID != bot || t.untold == nil || !t.untold.Telling || !t.heard {
			continue
		}
		if t.untold.Telling = false; !cut {
			t.untold = nil
		}
		if err := b.save(t); err != nil {
			log.Printf("bot %s: thread %s: %v", bot, t.ID, err)
		}
	}
}

// news are the threads with a report waiting, the titles of those started with them that still work, and whether it
// is one that was started alone.
func (b *Bots) news(bot string) (news []update, open []string, alone bool) {
	b.mu.Lock()
	defer b.mu.Unlock()
	var batches []string
	for _, l := range b.listed() {
		if t := b.threads[l.ID]; t.BotID == bot && t.untold != nil && !t.untold.Telling {
			news = append(news, update{id: t.ID, title: t.Title, report: *t.untold})
			batches = append(batches, t.batch)
		}
	}
	with := 0
	for _, l := range b.listed() {
		t := b.threads[l.ID]
		if t.BotID != bot || t.batch == "" || !slices.Contains(batches, t.batch) {
			continue
		}
		with++
		if t.owed {
			open = append(open, t.Title)
		}
	}
	return news, open, len(news) == 1 && with <= 1
}

// showReport shows the main chat a thread's answer, and why one failed or ended without any.
func (b *Bots) showReport(bot string, n update) error {
	if n.text != "" {
		err := b.amend(bot, n.Message, func(m *proto.BotMessage) { m.Told, m.Main = true, m.Main || n.Outcome == workDone })
		if err != nil || n.Outcome != workFailed {
			return err
		}
	}
	if n.Outcome == workDone {
		return nil
	}
	return b.put(bot, proto.BotMessage{ID: newID("bm_"), ThreadID: n.id, Main: true, From: proto.FromBot, Kind: proto.SaysEnded, Error: n.Error})
}

// wake is what the main chat's agent is told of its threads.
func wake(news []update, open []string, alone bool) string {
	var s strings.Builder
	s.WriteString("From Zoes: ")
	if len(news) == 1 {
		s.WriteString("a thread you started has ended its work.\n")
	} else {
		fmt.Fprintf(&s, "%d threads you started have ended their work.\n", len(news))
	}
	for _, n := range news {
		fmt.Fprintf(&s, "\n%q (thread %s) ", n.title, n.id)
		switch n.Outcome {
		case workFailed:
			fmt.Fprintf(&s, "failed: %s", n.Error)
		case workStopped:
			s.WriteString("was stopped by the user")
		default:
			s.WriteString("is done")
		}
		if n.text == "" {
			s.WriteString(".\n")
			continue
		}
		fmt.Fprintf(&s, ". Its last words:\n%s\n", quote(clip(n.text, maxReports/len(news))))
	}
	s.WriteString("\n")
	if slices.ContainsFunc(news, func(n update) bool { return n.Outcome == workDone && n.text != "" }) {
		s.WriteString("A thread's answer is folded away in this chat, so the user knows only what you say of it: name the work and what came of it. ")
	}
	switch {
	case len(open) > 0:
		fmt.Fprintf(&s, "Tell the user what came of it in one line. Still at work: %s; you hear of those later, so end your turn.", strings.Join(quoted(open), ", "))
	case alone || news[0].Outcome != workDone && len(news) == 1:
		s.WriteString("Tell the user in a line or two, and what you suggest.")
	default:
		s.WriteString("That was the last of them. Put the results of all the threads you started together for the user in one short message.")
	}
	return s.String()
}

func quoted(list []string) []string {
	out := make([]string, len(list))
	for i, s := range list {
		out[i] = fmt.Sprintf("%q", s)
	}
	return out
}

func clip(s string, most int) string {
	if len(s) <= most {
		return s
	}
	for most > 0 && !utf8.RuneStart(s[most]) {
		most--
	}
	return s[:most] + "\n[Cut short; bot_thread_read has the rest.]"
}
