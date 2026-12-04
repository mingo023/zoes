//go:build unix

package daemon

import (
	"strings"
	"testing"
)

// The person sees the text in the session's chat and the session waits at Needs you with its first line as activity.
func TestNeedsYouShowsTheTextInTheChatAndHoldsTheSession(t *testing.T) {
	d := newDaemon(t)
	a := d.Agents.Add("pm", "/w", "claude", nil)
	text := "Tech Lead's hand-off to PM was refused (chain_loop).\nChain: PM -> Tech Lead -> PM"
	d.NeedsYou("pm", text)

	s := a.Summary()
	if s.Status != "needsYou" {
		t.Fatalf("status %q, want needsYou", s.Status)
	}
	if s.Activity != "Tech Lead's hand-off to PM was refused (chain_loop)." {
		t.Fatalf("activity %q", s.Activity)
	}
	items, _ := a.Timeline.Page(0, 10)
	if len(items) != 1 || items[0].Kind != "notice" || items[0].Text != text {
		t.Fatalf("timeline %+v, want one notice with the whole text", items)
	}
}

// The person's next turn ends the Needs you; nothing else is needed to clear it.
func TestTheNextTurnEndsANeedsYou(t *testing.T) {
	d := newDaemon(t)
	a := d.Agents.Add("pm", "/w", "claude", nil)
	d.NeedsYou("pm", "Look at this")
	a.Working()
	if s := a.Summary().Status; s != "working" {
		t.Fatalf("status %q after the next turn started, want working", s)
	}
}

// A long first line is cut to 80 characters for the activity; the chat keeps all of it.
func TestALongNeedsYouIsCutForTheActivityOnly(t *testing.T) {
	d := newDaemon(t)
	a := d.Agents.Add("pm", "/w", "claude", nil)
	long := strings.Repeat("x", 200)
	d.NeedsYou("pm", long)
	if got := a.Summary().Activity; len([]rune(got)) != 80 {
		t.Fatalf("activity has %d runes, want 80", len([]rune(got)))
	}
	items, _ := a.Timeline.Page(0, 10)
	if len(items) != 1 || items[0].Text != long {
		t.Fatalf("the chat lost text: %+v", items)
	}
}

// A Needs you for a session that is gone is dropped without a panic.
func TestNeedsYouForAGoneSessionIsDropped(t *testing.T) {
	d := newDaemon(t)
	d.NeedsYou("no-such-agent", "anything")
}
