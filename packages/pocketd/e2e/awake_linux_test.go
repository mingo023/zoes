package e2e

import (
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
)

// inhibitors counts pid's systemd-inhibit children, running and defunct.
func inhibitors(pid int) (running, defunct int) {
	stats, _ := filepath.Glob("/proc/[0-9]*/stat")
	for _, path := range stats {
		raw, err := os.ReadFile(path)
		if err != nil {
			continue
		}
		s := string(raw)
		shut := strings.LastIndexByte(s, ')')
		fields := strings.Fields(s[shut+1:])
		if !strings.Contains(s[:shut], "(systemd-inhibit") || len(fields) < 2 || fields[1] != strconv.Itoa(pid) {
			continue
		}
		if fields[0] == "Z" {
			defunct++
		} else {
			running++
		}
	}
	return running, defunct
}

func TestAnUpgradeWhileKeepingAwakeLeavesNoDefunctInhibitorAndHoldsAgain(t *testing.T) {
	if exec.Command("systemd-inhibit", "--list").Run() != nil {
		t.Skip("no logind here to hold an inhibitor")
	}
	h, phone, term, _ := StartClaude(t)
	h.Prompt(term, "run ls")
	phone.WaitFor("permission.request", func(m Message) bool { return m.Type == "permission.request" })
	pid := h.Status().PID
	h.eventually("an inhibitor held while the agent needs you", func() bool {
		running, _ := inhibitors(pid)
		return h.Status().KeepingAwake && running == 1
	})

	h.Upgrade()

	h.eventually("the new image holding again", func() bool {
		running, _ := inhibitors(pid)
		return h.Status().PID == pid && h.Status().KeepingAwake && running == 1
	})
	if running, defunct := inhibitors(pid); defunct > 0 {
		t.Fatalf("the upgrade left %d defunct systemd-inhibit children (%d running)", defunct, running)
	}
}
