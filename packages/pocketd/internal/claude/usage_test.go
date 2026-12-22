package claude

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"pocketd/internal/proto"
)

func said(id, at string, in, write, read, out int) string {
	return fmt.Sprintf(`{"type":"assistant","timestamp":"2026-12-22T10:00:%sZ","message":{"id":%q,"model":"claude-haiku-5-5","content":[{"type":"text","text":"ok"}],"usage":{"input_tokens":%d,"cache_creation_input_tokens":%d,"cache_read_input_tokens":%d,"output_tokens":%d}}}`, at, id, in, write, read, out)
}

func ended(at string) string {
	return fmt.Sprintf(`{"type":"system","subtype":"turn_duration","timestamp":"2026-12-22T10:00:%sZ","durationMs":5}`, at)
}

func results(t *Turns, lines ...string) []*proto.TurnUsage {
	var out []*proto.TurnUsage
	for _, line := range lines {
		for _, e := range t.Map([]byte(line)) {
			if e.Kind == "result" {
				out = append(out, e.Usage)
			}
		}
	}
	return out
}

func TestATurnCountsEachMessageOnceWithItsSubAgents(t *testing.T) {
	conversation := filepath.Join(t.TempDir(), "session.jsonl")
	dir := filepath.Join(strings.TrimSuffix(conversation, ".jsonl"), "subagents")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	// A fork replays its parent's message before its own; the last line is from the turn after.
	sub := said("m1", "01", 2, 10, 100, 20) + "\n" + said("s1", "02", 1, 500, 0, 4) + "\n" + said("s2", "09", 1, 0, 500, 6) + "\n"
	if err := os.WriteFile(filepath.Join(dir, "agent-a.jsonl"), []byte(sub), 0o600); err != nil {
		t.Fatal(err)
	}
	turns := &Turns{Others: NewSubagents(conversation).Written}

	got := results(turns,
		said("m1", "01", 2, 10, 100, 20), said("m1", "01", 2, 10, 100, 20), said("m2", "03", 3, 0, 110, 30), ended("04"),
		said("m3", "10", 1, 0, 0, 1), ended("11"), ended("12"))

	want := []*proto.TurnUsage{{InputTokens: 516, OutputTokens: 54, CacheReadTokens: 210}, {InputTokens: 2, OutputTokens: 7, CacheReadTokens: 500}}
	if len(got) != 3 || *got[0] != *want[0] || *got[1] != *want[1] || got[2] != nil {
		t.Fatalf("usage per turn = %+v %+v %+v", got[0], got[1], got[2:])
	}
}

func TestATurnWithNoReportedUsageHasNone(t *testing.T) {
	got := results(new(Turns), `{"type":"assistant","message":{"id":"m1","model":"claude-haiku-5-5","content":[{"type":"text","text":"ok"}]}}`, ended("04"))
	if len(got) != 1 || got[0] != nil {
		t.Fatalf("usage = %+v", got)
	}
}
