package launch

import (
	"regexp"
	"testing"

	"pocketd/internal/proc"
)

// A session id pocketd picks is a version 4 UUID, and two are never the same.
func TestASessionIDIsARandomVersion4UUID(t *testing.T) {
	v4 := regexp.MustCompile(`^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$`)
	a, b := newSessionID(), newSessionID()
	if !v4.MatchString(a) || !v4.MatchString(b) || a == b {
		t.Fatalf("%q, %q", a, b)
	}
}

// The claude a run binds to is the claude itself: not the shell that wraps it, not `pocketd pipe`, and not when
// two claudes claim the same session.
func TestTheRunsClaudeIsTheOneClaudeStartedForItsSession(t *testing.T) {
	sid := "0b6c5a52-3f4e-4d1a-9c7e-2b1f0e9d8c7a"
	shell := proc.Proc{Pid: 10, Argv: []string{"/bin/zsh", "-l", "-c", "\"$@\"", "/bin/zsh", "/bin/claude", "--session-id", sid}}
	pipe := proc.Proc{Pid: 11, Argv: []string{"/Applications/Anywhere.app/pocketd", "pipe", "/bin/claude", "--session-id", sid}}
	claude := proc.Proc{Pid: 12, Argv: []string{"/bin/claude", "--session-id", sid, "--permission-mode", "default"}}
	resumed := proc.Proc{Pid: 13, Argv: []string{"/bin/claude", "--resume", sid}}
	other := proc.Proc{Pid: 14, Argv: []string{"/bin/claude", "--session-id", "another"}}
	for _, c := range []struct {
		name  string
		procs []proc.Proc
		want  int
		ok    bool
	}{
		{"a chat launch", []proc.Proc{shell, pipe, claude, other}, 12, true},
		{"a resume", []proc.Proc{shell, resumed}, 13, true},
		{"before claude started", []proc.Proc{shell, pipe}, 0, false},
		{"two claudes claiming it", []proc.Proc{claude, resumed}, 0, false},
	} {
		if pid, ok := claudeIn(c.procs, sid); ok != c.ok || ok && pid != c.want {
			t.Errorf("%s: %d, %v; want %d, %v", c.name, pid, ok, c.want, c.ok)
		}
	}
}
