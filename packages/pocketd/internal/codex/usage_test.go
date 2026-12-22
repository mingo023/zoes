package codex

import (
	"testing"

	"pocketd/internal/proto"
)

func count(in, cached, out int64) tokens {
	return tokens{InputTokens: in, CachedInputTokens: cached, OutputTokens: out}
}

func TestATurnTakesWhatEachThreadsTotalGrewBy(t *testing.T) {
	s := &Session{thread: "main", agents: map[string]string{"sub": "call"}}
	// A resume says where the thread stands before any turn.
	s.tally("main", count(1000, 600, 50), count(400, 300, 10))
	s.turning = true
	s.tally("main", count(1500, 900, 60), count(500, 300, 10))
	s.tally("main", count(1500, 900, 60), count(500, 300, 10))
	s.tally("sub", count(200, 100, 5), count(200, 100, 5))
	s.tally("another chat", count(9000, 0, 0), count(9000, 0, 0))

	got := s.spent.take()
	if want := (proto.TurnUsage{InputTokens: 300, OutputTokens: 15, CacheReadTokens: 400}); got == nil || *got != want {
		t.Fatalf("usage = %+v, want %+v", got, want)
	}
	if again := s.spent.take(); again != nil {
		t.Fatalf("a turn that used nothing = %+v", again)
	}
}

func TestAThreadFirstHeardMidTurnCountsItsLastCall(t *testing.T) {
	s := &Session{thread: "main", turning: true}
	s.tally("main", count(900, 800, 30), count(100, 40, 7))
	got := s.spent.take()
	if want := (proto.TurnUsage{InputTokens: 60, OutputTokens: 7, CacheReadTokens: 40}); got == nil || *got != want {
		t.Fatalf("usage = %+v, want %+v", got, want)
	}
}
