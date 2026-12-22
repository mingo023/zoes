//go:build unix

package e2e

import (
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"pocketd/internal/proto"
)

func fakeScript(t *testing.T, h *Harness, name string, lines ...string) {
	t.Helper()
	dir := filepath.Join(h.Home, "fake-script")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, name), []byte(strings.Join(lines, "\n")+"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
}

func scriptedItems(p *Phone, id string) []proto.Item {
	p.t.Helper()
	var items []proto.Item
	if err := json.Unmarshal([]byte(itemsOf(p, id)), &items); err != nil {
		p.t.Fatal(err)
	}
	return items
}

func toolItem(items []proto.Item, command string) proto.ToolCall {
	for _, it := range items {
		if it.Kind == "tool" && (it.Call.Detail.Command == command || it.Call.Name == command) {
			return *it.Call
		}
	}
	return proto.ToolCall{}
}

func output(c proto.ToolCall) string {
	if c.Output == nil {
		return ""
	}
	return *c.Output
}

const commitOne = "git add -A && git -c user.name=e2e -c user.email=e2e@x -c commit.gpgsign=false commit -qm one"

var scripted = map[string]func(*testing.T) (*Harness, *Phone, string, string){
	"claude": func(t *testing.T) (*Harness, *Phone, string, string) { return chatClaude(t) },
	"codex":  func(t *testing.T) (*Harness, *Phone, string, string) { return chatCodex(t, nil) },
}

func TestAFakeAgentsScriptCommitsCallsAToolAndReportsItsUsage(t *testing.T) {
	for provider, start := range scripted {
		t.Run(provider, func(t *testing.T) {
			h, phone, _, id := start(t)
			fakeScript(t, h, "night-green", "put-file a.txt one", "exec "+commitOne, "exec echo no; exit 3", "mcp orchestrator_capabilities {}", "usage 100 20 300", "say built it")
			phone.Prompt(id, "Your owner gave you a task:\n\nnight-green, please\n\nHand it in.")
			phone.WaitAll("the turn", streamOf(id, "assistant", "built it"), streamOf(id, "result", ""), statusOf(id, "done"))

			log, err := exec.Command("git", "-C", h.Repo, "log", "--format=%s", "--name-only", "-1").Output()
			if err != nil || string(log) != "one\n\na.txt\n" {
				t.Fatalf("last commit %q %v", log, err)
			}
			items := scriptedItems(phone, id)
			if c := toolItem(items, commitOne); c.Status != "ok" {
				t.Fatalf("the commit: %+v", c)
			}
			if c := toolItem(items, "echo no; exit 3"); c.Status != "error" || !strings.Contains(output(c), "no") {
				t.Fatalf("the failing command: %+v %q", c, output(c))
			}
			name := map[string]string{"claude": "mcp__zoes__orchestrator_capabilities", "codex": "zoes.orchestrator_capabilities"}[provider]
			if c := toolItem(items, name); c.Status != "ok" || !strings.Contains(output(c), "claude") {
				t.Fatalf("the tool call: %+v %q", c, output(c))
			}
			i := slices.IndexFunc(items, func(it proto.Item) bool { return it.Kind == "result" })
			want := proto.TurnUsage{InputTokens: 100, OutputTokens: 20, CacheReadTokens: 300}
			if i < 0 || items[i].Usage == nil || *items[i].Usage != want {
				t.Fatalf("result: %+v", items[max(i, 0):])
			}
		})
	}
}

func TestAFakeAgentsScriptWaitsForItsAnswerAndItsWord(t *testing.T) {
	for provider, start := range scripted {
		t.Run(provider, func(t *testing.T) {
			h, phone, term, id := start(t)
			fakeScript(t, h, "night-ask", "ask Which port?", "say heard you", "await night-go", "say and went")
			phone.Prompt(id, "night-ask")
			req := phone.WaitFor("the question", asked)
			if req.Request.ToolName != "AskUserQuestion" || !strings.Contains(req.Raw, "Which port?") {
				t.Fatalf("asked %s", req.Raw)
			}
			if items := itemsOf(phone, id); strings.Contains(items, "heard you") {
				t.Fatalf("went on unanswered: %s", items)
			}
			resolve(phone, req, map[string]any{"decision": "allow", "answers": map[string]string{"Which port?": "8080"}})
			phone.WaitStream(id, "assistant", "heard you")
			if provider == "claude" {
				if c := toolItem(scriptedItems(phone, id), "AskUserQuestion"); !strings.Contains(output(c), "8080") {
					t.Fatalf("the answer: %q", output(c))
				}
			} else {
				h.WaitScreen(term, "8080")
			}
			if err := os.WriteFile(filepath.Join(h.Home, "night-go"), nil, 0o600); err != nil {
				t.Fatal(err)
			}
			phone.WaitStream(id, "result", "")
			if items := itemsOf(phone, id); !strings.Contains(items, "and went") {
				t.Fatalf("after the word: %s", items)
			}
		})
	}
}

func TestAFakeAgentsScriptCanCrashIt(t *testing.T) {
	for provider, start := range scripted {
		t.Run(provider, func(t *testing.T) {
			h, phone, _, id := start(t)
			fakeScript(t, h, "night-crash", "say going", "crash", "say still here")
			phone.Prompt(id, "night-crash")
			phone.WaitStatus(id, "closed")
			if items := itemsOf(phone, id); strings.Contains(items, "still here") {
				t.Fatalf("went on after the crash: %s", items)
			}
		})
	}
}

func TestABotsWorkerRunsItsScriptAndAScriptCanCrashAnAgent(t *testing.T) {
	h := Start(t, launchReady(""))
	phone := h.Owner(proto.CapBotsV2, proto.CapOrchestrator)
	_, home := startBot(phone, h, "Scout")
	fakeScript(t, h, "night-lead", `mcp delegate_task {"task":"night-worker","title":"Build","project":"`+h.Repo+`"}`)
	fakeScript(t, h, "night-worker", "put-file a.txt one", "exec "+commitOne, "say built")
	phone.Prompt(home, "Do night-lead")
	h.eventually("the worker done", func() bool { return workOf(phone, home, "Build").Status == "completed" })
	if w := workOf(phone, home, "Build"); w.Branch == "" || w.Diff == nil || w.Diff.Files != 1 {
		t.Fatalf("the worker: %+v", w)
	}

	// The lead's script has its own name: a prompt that held the worker's would run the worker's in the lead.
	fakeScript(t, h, "night-boom", `mcp delegate_task {"task":"night-crash","title":"Boom","project":"`+h.Repo+`"}`)
	fakeScript(t, h, "night-crash", "exec true", "crash")
	phone.Prompt(home, "Do night-boom")
	h.eventually("the crashed worker ended", func() bool { return workOf(phone, home, "Boom").Status == "cancelled" })
}
