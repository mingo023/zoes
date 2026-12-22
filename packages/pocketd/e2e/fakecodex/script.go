package main

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"time"
)

// scriptTurn shows a script's lines in a turn as codex shows its own work.
type scriptTurn struct {
	a *appServer
	t *liveTurn
}

func (s *scriptTurn) Try(command string, run func() (string, int)) {
	s.shell(command, run, func(id string) bool { return s.a.approval != "on-request" || s.a.approve(s.t, id, command) })
}

func (s *scriptTurn) Exec(command string, run func() (string, int)) {
	s.shell(command, run, func(string) bool { return true })
}

func (s *scriptTurn) shell(command string, run func() (string, int), may func(id string) bool) {
	id := "c-" + uuid()
	it := map[string]any{"type": "commandExecution", "id": id, "command": command, "status": "inProgress"}
	s.a.item(s.t, it, false)
	if !may(id) {
		it["status"] = "declined"
		s.a.item(s.t, it, true)
		return
	}
	out, code := run()
	note("exec (%d): %s", code, command)
	status := "completed"
	if code != 0 {
		status = "failed"
	}
	it["status"], it["aggregatedOutput"], it["exitCode"] = status, out, code
	s.a.item(s.t, it, true)
}

func (s *scriptTurn) MCP(line string) {
	tool, args, _ := strings.Cut(line, " ")
	var input map[string]any
	json.Unmarshal([]byte(args), &input)
	it := map[string]any{"type": "mcpToolCall", "id": "m-" + uuid(), "server": "zoes", "tool": tool, "arguments": input, "status": "inProgress"}
	s.a.item(s.t, it, false)
	out := s.a.callMCP(s.t, line)
	note("mcp %s: %s", tool, out)
	it["status"], it["result"] = "completed", map[string]any{"content": []map[string]any{{"type": "text", "text": out}}}
	s.a.item(s.t, it, true)
}

func (s *scriptTurn) Ask(q string) bool {
	answers, ok := s.a.question(s.t, q, true)
	note("answers: %s", answers)
	return ok
}

func (s *scriptTurn) Await(word string) bool {
	for {
		if _, err := os.Stat(filepath.Join(os.Getenv("HOME"), word)); err == nil {
			return true
		}
		select {
		case <-s.t.stop:
			return false
		case text := <-s.t.steers:
			s.a.user(s.t, text)
		case <-time.After(20 * time.Millisecond):
		}
	}
}

// Usage reports a model call as codex does: the thread's running total, whose input includes the cached tokens.
func (s *scriptTurn) Usage(input, output, cached int) {
	last := map[string]int{"inputTokens": input + cached, "cachedInputTokens": cached, "outputTokens": output, "totalTokens": input + cached + output}
	if s.a.total == nil {
		s.a.total = map[string]int{}
	}
	for k, v := range last {
		s.a.total[k] += v
	}
	s.a.notify("thread/tokenUsage/updated", map[string]any{"threadId": s.a.thread.ID, "turnId": s.t.id, "tokenUsage": map[string]any{"total": s.a.total, "last": last, "modelContextWindow": 200000}})
}

func (s *scriptTurn) Say(text string) { s.a.message(s.t, text) }
