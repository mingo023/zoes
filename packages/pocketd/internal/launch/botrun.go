package launch

import (
	"crypto/rand"
	"fmt"
	"slices"

	"pocketd/internal/daemon"
	"pocketd/internal/proc"
	"pocketd/internal/providers"
)

// newSessionID is a version 4 UUID from crypto/rand: the claude session id pocketd picks for a bot run and binds
// its run record to before claude starts (decision 2).
func newSessionID() string {
	var b [16]byte
	rand.Read(b[:]) // never fails: crypto/rand.Read panics rather than return an error (Go 1.24+)
	b[6] = b[6]&0x0f | 0x40
	b[8] = b[8]&0x3f | 0x80
	return fmt.Sprintf("%x-%x-%x-%x-%x", b[0:4], b[4:6], b[6:8], b[8:10], b[10:])
}

// claudeIn is the one claude among procs that was started for session sid, by --session-id or --resume. The shell
// that wraps it and `pocketd pipe` carry sid in their argv too, but are no claude. false when there is none yet,
// or when two claim it: a run binds to one process or to none.
func claudeIn(procs []proc.Proc, sid string) (int, bool) {
	pid, n := 0, 0
	for _, p := range procs {
		if daemon.Provider(p.Argv) == providers.Claude.ID && slices.Contains(p.Argv, sid) {
			pid, n = p.Pid, n+1
		}
	}
	return pid, n == 1
}
