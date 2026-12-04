package daemon

import (
	"log"
	"strings"

	"pocketd/internal/timeline"
)

// NeedsYou tells the person something a bot run cannot settle on its own: a run whose process does not match its
// record, a hand-off the chain check refused, an approval re-published from a member. text goes into agentID's chat
// as a notice, and the session waits at Needs you, its first line as the activity, until the person's next turn.
// A session that is gone is logged and skipped.
func (d *Daemon) NeedsYou(agentID, text string) {
	a, err := d.Agents.Get(agentID)
	if err != nil {
		log.Printf("needs you: %s: %v: %s", agentID, err, headline(text))
		return
	}
	a.Record(timeline.Event{Kind: "notice", Text: text})
	a.NeedsYou()
	// NeedsYou clears the activity of the phase it left, so the line is set after it.
	a.SetActivity(headline(text))
}

// headline is text's first line, cut to 80 characters, for a session's activity.
func headline(text string) string {
	line, _, _ := strings.Cut(strings.TrimSpace(text), "\n")
	if r := []rune(line); len(r) > 80 {
		return string(r[:80])
	}
	return line
}
