package main

import (
	"encoding/json"
	"fmt"
	"strings"
)

// scriptTurn shows a script's lines in a chat turn as claude shows its own work.
type scriptTurn struct {
	c     *chatter
	model string
}

func (t *scriptTurn) id() string {
	t.c.mu.Lock()
	defer t.c.mu.Unlock()
	t.c.next++
	return fmt.Sprintf("toolu_%d", t.c.next)
}

func (t *scriptTurn) call(name string, input any, run func(id string) (result string, failed bool)) {
	id := t.id()
	t.c.s.write(assistant(map[string]any{"type": "tool_use", "id": id, "name": name, "input": input}))
	result, failed := run(id)
	t.c.s.write(toolResult(id, result, failed))
}

func (t *scriptTurn) Try(command string, run func() (string, int)) {
	t.bash(command, run, func(id string) bool {
		t.c.mu.Lock()
		mode := t.c.mode
		t.c.mu.Unlock()
		return mode == "bypassPermissions" || t.c.permit(id, command)["behavior"] == "allow"
	})
}

func (t *scriptTurn) Exec(command string, run func() (string, int)) {
	t.bash(command, run, func(string) bool { return true })
}

func (t *scriptTurn) bash(command string, run func() (string, int), may func(id string) bool) {
	t.call("Bash", map[string]any{"command": command}, func(id string) (string, bool) {
		if !may(id) {
			return "denied", true
		}
		out, code := run()
		note("exec (%d): %s", code, command)
		if code != 0 {
			return fmt.Sprintf("Exit code %d\n%s", code, out), true
		}
		return out, false
	})
}

func (t *scriptTurn) MCP(line string) {
	tool, args, _ := strings.Cut(line, " ")
	var input map[string]any
	json.Unmarshal([]byte(args), &input)
	t.call("mcp__zoes__"+tool, input, func(string) (string, bool) {
		out := callMCP(line)
		note("mcp %s: %s", tool, out)
		return out, false
	})
}

func (t *scriptTurn) Ask(q string) bool {
	_, ok := t.c.question(t.id(), q)
	return ok
}

func (t *scriptTurn) Await(word string) bool { return !t.c.until(word) }

// Usage is a message of its own, since claude's usage counts once by message id.
func (t *scriptTurn) Usage(input, output, cached int) {
	a := assistant()
	m := a["message"].(map[string]any)
	m["model"], m["content"] = t.model, []any{}
	m["usage"] = map[string]any{"input_tokens": input, "output_tokens": output, "cache_read_input_tokens": cached, "cache_creation_input_tokens": 0}
	t.c.s.write(a)
}

func (t *scriptTurn) Say(text string) { t.c.say(t.model, text) }
