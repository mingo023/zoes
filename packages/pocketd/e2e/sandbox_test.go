//go:build unix

package e2e

import (
	"encoding/json"
	"strings"
	"testing"

	"pocketd/internal/instabox/instaboxtest"
	"pocketd/internal/proto"
)

const instaboxKey = "ibk_e2e_secret"

func instaboxAPI(srv *instaboxtest.Server) func(*Harness) {
	return func(h *Harness) { h.Env = append(h.Env, "ZOES_INSTABOX_API="+srv.URL) }
}

// sandboxAnswer sends a verb and is its answer as sent, kept in seen.
func sandboxAnswer(p *Phone, id string, m map[string]any, seen *[]string) string {
	p.t.Helper()
	m["id"] = id
	p.Send(m)
	return p.WaitFor("the answer to "+id, func(m Message) bool {
		*seen = append(*seen, m.Raw)
		return m.ID == id
	}).Raw
}

func sandboxOf(raw string) proto.Sandbox {
	var m struct{ Sandbox proto.Sandbox }
	json.Unmarshal([]byte(raw), &m)
	return m.Sandbox
}

func TestASandboxRunsASessionPausesWakesAndGoesWithoutItsKeyLeaking(t *testing.T) {
	srv := instaboxtest.New(instaboxKey)
	t.Cleanup(srv.Close)
	host := Start(t, launchReady(""), asHost)
	mac := Start(t, fakeSSH, instaboxAPI(srv))
	reach(t, mac, host)
	owner := mac.Owner(proto.CapHosts, proto.CapSandbox)
	var seen []string
	want := func(raw string, parts ...string) {
		t.Helper()
		for _, part := range parts {
			if !strings.Contains(raw, part) {
				t.Fatalf("lacks %s: %s", part, raw)
			}
		}
	}
	start := map[string]any{"type": "sandbox.start", "requestId": "r1", "spec": inRepo(mac, map[string]any{"checkout": map[string]any{"new": map[string]any{"name": "fix"}}, "provider": "codex", "prompt": "hello"})}

	want(sandboxAnswer(owner, "status", map[string]any{"type": "sandbox.status"}, &seen), `"connected":false`)
	want(sandboxAnswer(owner, "early", start, &seen), proto.CodeNoSandboxAccount)
	want(sandboxAnswer(owner, "wrong", map[string]any{"type": "sandbox.connect", "key": "ibk_other"}, &seen), proto.CodeNoSandboxAccount)
	want(sandboxAnswer(owner, "connect", map[string]any{"type": "sandbox.connect", "key": instaboxKey}, &seen), `"connected":true`, `"name":"zoes-tester"`, `"hourly":0.034`)

	want(sandboxAnswer(owner, "start", start, &seen), `"ack"`)
	var sb proto.Sandbox
	owner.WaitFor("the session", func(m Message) bool {
		seen = append(seen, m.Raw)
		if m.Type != "sandbox.update" {
			return false
		}
		sb = sandboxOf(m.Raw)
		if sb.State == proto.SandboxFailed {
			t.Fatalf("the start failed: %s", m.Raw)
		}
		return sb.State == proto.SandboxStarted
	})
	if sb.AgentID == "" || sb.HostID == "" || srv.Count() != 1 {
		t.Fatalf("started: %+v", sb)
	}

	want(sandboxAnswer(owner, "check", map[string]any{"type": "sandbox.check", "requestId": "r1"}, &seen), `"work":{`)
	want(sandboxAnswer(owner, "sleep", map[string]any{"type": "host.sleep", "hostId": sb.HostID}, &seen), `"ack"`)
	waitLink(owner, sb.HostID, proto.LinkAsleep, "")
	want(sandboxAnswer(owner, "wake", map[string]any{"type": "host.wake", "hostId": sb.HostID}, &seen), `"ack"`)
	waitLink(owner, sb.HostID, proto.LinkOnline, "")

	want(sandboxAnswer(owner, "delete", map[string]any{"type": "sandbox.delete", "requestId": "r1"}, &seen), `"ack"`)
	if srv.Count() != 0 {
		t.Fatal("the machine outlives its sandbox")
	}
	want(sandboxAnswer(owner, "out", map[string]any{"type": "sandbox.disconnect"}, &seen), `"connected":false`)

	for _, raw := range seen {
		if strings.Contains(raw, instaboxKey) {
			t.Errorf("a frame holds the key: %s", raw)
		}
	}
	// Stopped first, so the log is read once pocketd has written its last line.
	mac.Shutdown()
	if strings.Contains(mac.log.String(), instaboxKey) {
		t.Errorf("pocketd's output holds the key: %s", mac.log.String())
	}
}
