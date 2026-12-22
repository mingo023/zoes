//go:build unix

package fakescript

import (
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"
)

func scripts(t *testing.T, names ...string) {
	t.Helper()
	home := t.TempDir()
	t.Setenv("HOME", home)
	os.Mkdir(filepath.Join(home, "fake-script"), 0o700)
	for _, n := range names {
		if err := os.WriteFile(filepath.Join(home, "fake-script", n), []byte("say "+n), 0o600); err != nil {
			t.Fatal(err)
		}
	}
}

func TestTheScriptNamedLastInAPromptRunsWhereverItIsSaid(t *testing.T) {
	scripts(t, "night-redo", "night-fix", "night-fix2", "fix")
	for prompt, want := range map[string]string{
		"Your owner gave you a task:\n\nnight-redo\n\nHand it in.":     "night-redo",
		"Task “night-redo”.\n\nc.txt:1\n> two\nnight-fix\n\nKeep them": "night-fix",
		"please night-fix2 now": "night-fix2",
		"only fix this":         "fix",
		"nothing here":          "",
	} {
		lines, ok := Find(prompt)
		if got := strings.TrimPrefix(strings.Join(lines, ""), "say "); got != want || ok != (want != "") {
			t.Errorf("%q ran %q, want %q", prompt, got, want)
		}
	}
}

func TestAPromptRunsNothingWithoutAScriptFolder(t *testing.T) {
	t.Setenv("HOME", t.TempDir())
	if lines, ok := Find("run ls"); ok {
		t.Fatal(lines)
	}
}

type recorder struct {
	did   []string
	stops bool
}

func (r *recorder) Exec(command string, run func() (string, int)) {
	out, code := run()
	r.did = append(r.did, "exec "+command+" → "+strconv.Itoa(code)+" "+strings.TrimSpace(out))
}

func (r *recorder) Try(command string, run func() (string, int)) { r.Exec(command, run) }
func (r *recorder) MCP(call string)                              { r.did = append(r.did, "mcp "+call) }
func (r *recorder) Ask(q string) bool                            { r.did = append(r.did, "ask "+q); return !r.stops }
func (r *recorder) Await(string) bool                            { return !r.stops }
func (r *recorder) Say(text string)                              { r.did = append(r.did, "say "+text) }
func (r *recorder) Usage(i, o, c int)                            { r.did = append(r.did, fmt.Sprint("usage ", i, " ", o, " ", c)) }

func TestLinesRunInOrderAndAFailedCommandDoesNotStopThem(t *testing.T) {
	t.Chdir(t.TempDir())
	r := &recorder{}
	ok := Run(r, []string{"put-file sub/a.txt one two", "", "exec cat sub/a.txt", "exec echo no; exit 3", `mcp task_status {"a": 1}`, "usage 10 20 30"})
	want := []string{"exec cat sub/a.txt → 0 one two", "exec echo no; exit 3 → 3 no", `mcp task_status {"a": 1}`, "usage 10 20 30", "say script done"}
	if !ok || !slices.Equal(r.did, want) {
		t.Fatalf("%v %q", ok, r.did)
	}
}

func TestAnInterruptedWaitEndsTheScript(t *testing.T) {
	r := &recorder{stops: true}
	if Run(r, []string{"ask Which port?", "say after"}) || !slices.Equal(r.did, []string{"ask Which port?"}) {
		t.Fatalf("%q", r.did)
	}
}
