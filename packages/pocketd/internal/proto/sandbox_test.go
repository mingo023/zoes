package proto

import "testing"

var sandboxHost = Host{ID: "zoes-1", Name: "zoes-1", Sandbox: HostSandbox{"instabox", "m_k7m2p9qa"}, Socket: "/Users/me/.zoes/hosts/zoes-1.sock",
	Target: HostTarget{Kind: "address", Addr: "ssh.instabox.sh", Port: 2222, User: "m_k7m2p9qa"}}

func linked(state string) HostUpdate {
	h := sandboxHost
	h.Link.State = state
	return NewHostUpdate("", h)
}

func sandboxAccount(id string) SandboxAccount {
	a := NewSandboxAccount(id)
	a.Connected, a.Name, a.Claude, a.GitHub, a.Sizes = true, "mingo", true, &SandboxGitHub{"mingo", "Mingo", "https://avatars.githubusercontent.com/u/1", 1777000000000}, []SandboxSize{{2, 4096, 0.017, false}, {4, 8192, 0.034, true}}
	return a
}

func sandboxIn(state string, f func(*Sandbox)) Sandbox {
	sb := Sandbox{RequestID: "r1", State: state, Project: "/Users/me/code/zoes", Branch: "fix-login", Provider: "claude", Prompt: "Fix the login", VCPUs: 4, MemMiB: 8192, Hourly: 0.034}
	f(&sb)
	return sb
}

var sandboxServerGolden = map[string]any{
	"sandbox_account":              sandboxAccount("b1"),
	"sandbox_account_disconnected": NewSandboxAccount("b2"),
	"sandbox_claude":               NewSandboxClaude("s1", "https://claude.ai/oauth/authorize?Zk3-_example"),
	"sandbox_machines": NewSandboxMachines([]SandboxMachine{
		{HostID: "zoes-1", Name: "zoes-1", VCPUs: 4, MemMiB: 8192, Hourly: 0.034, Seats: 8, Working: 2},
		{HostID: "zoes-2", Name: "zoes-2", VCPUs: 2, MemMiB: 4096, Hourly: 0.017, Seats: 4, Paused: true},
	}, SandboxNext{SandboxJoin, "zoes-1"}),
	"sandbox_machines_empty": NewSandboxMachines([]SandboxMachine{}, SandboxNext{SandboxMake, "zoes-1"}),
	"error_sandbox_signin":   NewErrorCode("s1", CodeSandboxSignin, "Install Claude Code on this machine first"),
	"sandbox_list":           NewSandboxList([]Sandbox{sandboxIn(SandboxStarting, func(sb *Sandbox) { sb.Step = SandboxCreating })}),
	"sandbox_list_empty":     NewSandboxList(nil),
	"sandbox_update_started": NewSandboxUpdate("", sandboxIn(SandboxStarted, func(sb *Sandbox) {
		sb.HostID, sb.Machine, sb.AgentID, sb.Since, sb.Work = "zoes-1", "zoes-1", "zoes-1/a1", 1766000000000, &SandboxWork{Files: 2, Commits: 1}
		sb.Folder, sb.Worktree = "/home/me/code/zoes", "/home/me/.zoes/worktrees/zoes/fix-login"
	})),
	"sandbox_update_failed": NewSandboxUpdate("c1", sandboxIn(SandboxFailed, func(sb *Sandbox) {
		sb.Step, sb.Reason, sb.Code, sb.HostID, sb.Machine = SandboxCopying, "Sign in to Codex on this sandbox", CodeAgentLogin, "zoes-1", "zoes-1"
	})),
	"sandbox_update_kept": NewSandboxUpdate("", sandboxIn(SandboxStarted, func(sb *Sandbox) {
		sb.HostID, sb.Machine, sb.AgentID, sb.Work, sb.Kept = "zoes-1", "zoes-1", "zoes-1/a1", &SandboxWork{Commits: 1}, true
	})),
	"sandbox_update_deleted": NewSandboxUpdate("", sandboxIn(SandboxDeleted, func(sb *Sandbox) {
		sb.AgentID = "zoes-1/a1"
	})),
	"host_agent_login":        NewHostAgentLogin("l1", "cloud-1", "claude", "https://claude.com/cai/oauth/authorize?code=true&redirect_uri=http%3A%2F%2Flocalhost%3A52114%2Fcallback"),
	"host_agent_login_done":   NewHostAgentLoginDone("cloud-1", "claude", true, ""),
	"host_agent_login_failed": NewHostAgentLoginDone("cloud-1", "codex", false, "codex login ended before it signed in"),
	"host_update_asleep":      linked(LinkAsleep),
	"host_update_waking":      linked(LinkWaking),
}

func TestSandboxVerbsRefuseWhatTheyCantActOn(t *testing.T) {
	const spec = `"spec":{"provider":"claude","project":"/p","checkout":{"new":{"name":"fix"}},"prompt":"hi","access":"auto","plan":false}`
	for _, raw := range []string{
		`{"type":"sandbox.connect","id":"1"}`,
		`{"type":"sandbox.connect","id":"1","key":""}`,
		`{"type":"sandbox.claude.code","id":"1","code":""}`,
		`{"type":"sandbox.github","id":"1"}`,
		`{"type":"sandbox.signout","id":"1","provider":"codex"}`,
		`{"type":"sandbox.size","id":"1","vcpus":0,"memMiB":4096}`,
		`{"type":"sandbox.size","id":"1","vcpus":4}`,
		`{"type":"sandbox.start","id":"1",` + spec + `}`,
		`{"type":"sandbox.start","id":"1","requestId":"../x",` + spec + `}`,
		`{"type":"sandbox.start","id":"1","requestId":"r1"}`,
		`{"type":"sandbox.delete","id":"1"}`,
		`{"type":"host.wake","id":"1"}`,
		`{"type":"host.agent_login","id":"1","hostId":"cloud-1"}`,
		`{"type":"host.agent_login","id":"1","hostId":"cloud-1","provider":"gemini"}`,
		`{"type":"host.agent_login.cancel","id":"1"}`,
	} {
		if _, err := DecodeClient([]byte(raw)); err != ErrMalformed {
			t.Errorf("%s: got %v, want ErrMalformed", raw, err)
		}
	}
	m, err := DecodeClient([]byte(`{"type":"sandbox.size","id":"1","vcpus":2,"memMiB":4096}`))
	if err != nil || m.VCPUs != 2 || m.MemMiB != 4096 {
		t.Fatalf("%+v %v", m, err)
	}
	if m, err = DecodeClient([]byte(`{"type":"sandbox.start","id":"1","requestId":"r1",` + spec + `}`)); err != nil || m.RequestID != "r1" || m.Spec == nil {
		t.Fatalf("%+v %v", m, err)
	}
}
