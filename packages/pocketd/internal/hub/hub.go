// Package hub fans server messages out to every connected phone.
package hub

import (
	"context"
	"encoding/json"
	"sync"
	"time"
)

const buffer = 1024

type Hub struct {
	// OfBot says whether a session is a bot's, whose messages go only to subscribers that take them; nil has none.
	// Set it before the first publish.
	OfBot func(session string) bool

	mu   sync.Mutex
	subs map[chan []byte]*sub
}

// Takes is what a subscriber gets beyond the messages everyone does.
type Takes struct {
	// Subagents is sub-agents' items, and Bots what is about bots' sessions.
	Subagents, Bots bool
}

type sub struct {
	Takes
	// waited is how long Drain has waited for it since it last had nothing left to take.
	waited time.Duration
	// late is whether Drain last saw it more than half a buffer behind, at charged.
	late    bool
	charged time.Time
}

func New() *Hub { return &Hub{subs: map[chan []byte]*sub{}} }

func (h *Hub) Subscribe() (<-chan []byte, func()) { return h.SubscribeTo(Takes{}) }

func (h *Hub) SubscribeTo(t Takes) (<-chan []byte, func()) {
	ch := make(chan []byte, buffer)
	h.mu.Lock()
	h.subs[ch] = &sub{Takes: t}
	h.mu.Unlock()
	return ch, func() { h.drop(ch) }
}

// Len is how many subscribers there are.
func (h *Hub) Len() int {
	h.mu.Lock()
	defer h.mu.Unlock()
	return len(h.subs)
}

func (h *Hub) drop(ch chan []byte) {
	h.mu.Lock()
	defer h.mu.Unlock()
	if _, ok := h.subs[ch]; ok {
		delete(h.subs, ch)
		close(ch)
	}
}

// Publish never blocks: a subscriber that fell a whole buffer behind is
// dropped, and its phone reconnects and pages the timeline again.
func (h *Hub) Publish(msg any) { h.publish(msg, Takes{}) }

// PublishFor is Publish for a message about session.
func (h *Hub) PublishFor(session string, msg any) {
	h.publish(msg, Takes{Bots: h.ofBot(session)})
}

// PublishSubagent sends an item of a sub-agent in session only to who takes
// them, so clients that predate them don't show its work as the agent's own.
func (h *Hub) PublishSubagent(session string, msg any) {
	h.publish(msg, Takes{Subagents: true, Bots: h.ofBot(session)})
}

func (h *Hub) ofBot(session string) bool { return h.OfBot != nil && h.OfBot(session) }

// Drain waits while a subscriber is more than half a buffer behind, up to ctx's end, and returns how long it waited.
// What publishes a long run of messages at once calls it between them, so a subscriber that is reading isn't dropped.
// Each subscriber is waited for up to patience in all until it has taken everything, so one that stopped reading
// costs that once, and doesn't use up the wait of those that read.
func (h *Hub) Drain(ctx context.Context, patience time.Duration) time.Duration {
	var slept, waited time.Duration
	for h.charge(slept, patience) && ctx.Err() == nil {
		before := time.Now()
		time.Sleep(time.Millisecond)
		slept = time.Since(before)
		waited += slept
	}
	return waited
}

// charge counts slept against each subscriber that was more than half a buffer behind when the sleep began, and
// reports whether one that still is has patience left. Drains that sleep at once charge it the time only once.
func (h *Hub) charge(slept, patience time.Duration) (wait bool) {
	h.mu.Lock()
	defer h.mu.Unlock()
	now := time.Now()
	for ch, s := range h.subs {
		if s.late {
			s.waited += min(slept, now.Sub(s.charged))
		}
		s.late, s.charged = len(ch) > buffer/2, now
		if len(ch) == 0 {
			s.waited = 0
		}
		wait = wait || s.late && s.waited < patience
	}
	return wait
}

func (h *Hub) publish(msg any, needs Takes) {
	raw, err := json.Marshal(msg)
	if err != nil {
		panic(err)
	}
	h.mu.Lock()
	defer h.mu.Unlock()
	for ch, s := range h.subs {
		if needs.Subagents && !s.Subagents || needs.Bots && !s.Bots {
			continue
		}
		select {
		case ch <- raw:
		default:
			delete(h.subs, ch)
			close(ch)
		}
	}
}
