//go:build unix

package e2e

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"pocketd/internal/instabox/instaboxtest"
	"pocketd/internal/proto"
)

const (
	instaboxKey = "ibk_e2e_secret"
	githubToken = "github_pat_e2e_secret"
)

// sandboxAPIs points pocketd at srv and at a GitHub that knows githubToken.
func sandboxAPIs(t *testing.T, srv *instaboxtest.Server) func(*Harness) {
	github := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") != "Bearer "+githubToken {
			w.WriteHeader(http.StatusUnauthorized)
			return
		}
		w.Write([]byte(`{"login":"ada"}`))
	}))
	t.Cleanup(github.Close)
	return func(h *Harness) {
		h.Env = append(h.Env, "ZOES_INSTABOX_API="+srv.URL, "ZOES_GITHUB_API="+github.URL)
	}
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

func TestTwoSessionsShareAMachineThatGoesWithTheLastAndNoSecretLeaks(t *testing.T) {
	srv := instaboxtest.New(instaboxKey)
	t.Cleanup(srv.Close)
	host := Start(t, launchReady(""), asHost)
	mac := Start(t, fakeSSH, sandboxAPIs(t, srv))
	reach(t, mac, host)
	// The harness's own project there sits where the worktrees of one called "repo" go.
	there := host.Owner(proto.CapRegistryV2)
	there.Send(map[string]any{"type": "project.remove", "id": "c-own", "path": host.Repo})
	reply(there, "ack")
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
	start := func(id string) map[string]any {
		return map[string]any{"type": "sandbox.start", "requestId": id, "spec": inRepo(mac, map[string]any{"checkout": map[string]any{"new": map[string]any{"name": "fix-" + id}}, "provider": "codex", "prompt": "hello"})}
	}
	started := func(id string) proto.Sandbox {
		t.Helper()
		want(sandboxAnswer(owner, "start "+id, start(id), &seen), `"ack"`)
		return sandboxOf(owner.WaitFor("the session "+id, func(m Message) bool {
			seen = append(seen, m.Raw)
			sb := sandboxOf(m.Raw)
			if m.Type != "sandbox.update" || sb.RequestID != id {
				return false
			}
			if sb.State == proto.SandboxFailed {
				t.Fatalf("the start failed: %s", m.Raw)
			}
			return sb.State == proto.SandboxStarted
		}).Raw)
	}
	checkout := func(id string) string {
		out, _ := exec.Command("find", host.UserHome(), "-maxdepth", "6", "-type", "d", "-name", "fix-"+id).Output()
		return strings.TrimSpace(string(out))
	}

	want(sandboxAnswer(owner, "status", map[string]any{"type": "sandbox.status"}, &seen), `"connected":false`)
	want(sandboxAnswer(owner, "early", start("r1"), &seen), proto.CodeNoSandboxAccount)
	want(sandboxAnswer(owner, "wrong", map[string]any{"type": "sandbox.connect", "key": "ibk_other"}, &seen), proto.CodeNoSandboxAccount)
	want(sandboxAnswer(owner, "connect", map[string]any{"type": "sandbox.connect", "key": instaboxKey}, &seen), `"connected":true`, `"name":"zoes-tester"`, `"hourly":0.034`)

	want(sandboxAnswer(owner, "typo", map[string]any{"type": "sandbox.github", "token": "github_pat_typo"}, &seen), proto.CodeSandboxSignin)
	want(sandboxAnswer(owner, "github", map[string]any{"type": "sandbox.github", "token": githubToken}, &seen), `"login":"ada"`)

	first, second := started("r1"), started("r2")
	if first.AgentID == "" || first.HostID == "" || first.HostID != second.HostID || first.AgentID == second.AgentID || srv.Count() != 1 {
		t.Fatalf("started %+v and %+v on %d machines", first, second, srv.Count())
	}
	if b, _ := os.ReadFile(filepath.Join(host.UserHome(), ".git-credentials")); !strings.Contains(string(b), githubToken) {
		t.Fatalf("the machine wasn't sent the token: %q", b)
	}
	want(sandboxAnswer(owner, "check", map[string]any{"type": "sandbox.check", "requestId": "r1"}, &seen), `"work":{`)

	if checkout("r1") == "" || checkout("r2") == "" {
		t.Fatalf("worktrees %q and %q", checkout("r1"), checkout("r2"))
	}
	want(sandboxAnswer(owner, "close r1", map[string]any{"type": "sandbox.delete", "requestId": "r1"}, &seen), `"ack"`)
	if checkout("r1") != "" || checkout("r2") == "" || srv.Count() != 1 {
		t.Fatalf("after r1: worktrees %q and %q, %d machines", checkout("r1"), checkout("r2"), srv.Count())
	}
	want(sandboxAnswer(owner, "close r2", map[string]any{"type": "sandbox.delete", "requestId": "r2"}, &seen), `"ack"`)
	if srv.Count() != 0 {
		t.Fatal("the machine outlives its last session")
	}
	want(sandboxAnswer(owner, "out", map[string]any{"type": "sandbox.disconnect"}, &seen), `"connected":false`)

	// Stopped first, so the log is read once pocketd has written its last line.
	mac.Shutdown()
	for _, raw := range append(seen, mac.log.String()) {
		if strings.Contains(raw, instaboxKey) || strings.Contains(raw, githubToken) {
			t.Errorf("a frame or pocketd's log holds a secret: %s", raw)
		}
	}
}
