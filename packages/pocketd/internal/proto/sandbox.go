package proto

import (
	"maps"
	"slices"
)

// CapSandbox gates sandboxes, for owner conns only: a cloud machine made for one session and deleted with it.
const CapSandbox = "sandbox.v1"

const (
	// CodeNoSandboxAccount is a verb that needs a provider connected first, or one whose key no longer works.
	CodeNoSandboxAccount = "sandbox_not_connected"
	// CodeSandboxSignin is a sign-in for new sandboxes that didn't finish, or can't start.
	CodeSandboxSignin = "sandbox_signin"
	// CodeAgentLogin is a vendor login on a host that couldn't start, or a sandbox whose start waits for one.
	CodeAgentLogin = "agent_login"
)

// The states of a sandbox: a start under way or failed, a session running on it, and deleted by Zoes with the user
// still to hear of it.
const (
	SandboxStarting = "starting"
	SandboxFailed   = "failed"
	SandboxStarted  = "started"
	SandboxDeleted  = "deleted"
)

// The steps of a start, in order.
const (
	SandboxCreating  = "creating"
	SandboxSigningIn = "signing_in"
	SandboxCopying   = "copying"
	SandboxLaunching = "launching"
)

var (
	// AgentLoginProviders are the agents whose own login can run on a host.
	AgentLoginProviders = []string{"claude", "codex"}
	// SandboxSignins are the logins new sandboxes share.
	SandboxSignins = []string{"claude", "github"}
)

var sandboxVerbs = map[string]verbDecoder{
	"sandbox.status": func(fields, *ClientMessage) bool { return true },
	// The key is the user's Instabox API key.
	"sandbox.connect":    func(f fields, m *ClientMessage) bool { return f.text("key", &m.Password) },
	"sandbox.disconnect": func(fields, *ClientMessage) bool { return true },
	"sandbox.signin": func(f fields, m *ClientMessage) bool {
		return f.text("provider", &m.Provider) && slices.Contains(SandboxSignins, m.Provider)
	},
	"sandbox.signin.cancel": func(fields, *ClientMessage) bool { return true },
	"sandbox.size": func(f fields, m *ClientMessage) bool {
		return f.get("vcpus", &m.VCPUs) && m.VCPUs > 0 && f.get("memMiB", &m.MemMiB) && m.MemMiB > 0
	},
	"sandbox.start": func(f fields, m *ClientMessage) bool {
		return sandboxID(f, m) && decodeSpec(f["spec"], &m.Spec) && f.optionalString("archiveDir", &m.ArchiveDir)
	},
	"sandbox.retry":  sandboxID,
	"sandbox.check":  sandboxID,
	"sandbox.delete": sandboxID,
	"host.wake":      func(f fields, m *ClientMessage) bool { return f.text("hostId", &m.HostID) },
	"host.sleep":     func(f fields, m *ClientMessage) bool { return f.text("hostId", &m.HostID) },
	"host.agent_login": func(f fields, m *ClientMessage) bool {
		return f.text("hostId", &m.HostID) && f.text("provider", &m.Provider) && slices.Contains(AgentLoginProviders, m.Provider)
	},
	"host.agent_login.cancel": func(f fields, m *ClientMessage) bool { return f.text("hostId", &m.HostID) },
}

func sandboxID(f fields, m *ClientMessage) bool {
	return f.text("requestId", &m.RequestID) && ValidLocalID(m.RequestID) && len(m.RequestID) <= 64
}

// SandboxVerbs are the verbs sandbox.v1 adds, all owner only.
func SandboxVerbs() []string { return slices.Sorted(maps.Keys(sandboxVerbs)) }

// SandboxSize is a size the account may make: Hourly is dollars while it runs, and Chosen the one new sandboxes get.
type SandboxSize struct {
	VCPUs  int     `json:"vcpus"`
	MemMiB int     `json:"memMiB"`
	Hourly float64 `json:"hourly"`
	Chosen bool    `json:"chosen"`
}

// SandboxAccount answers sandbox.status, sandbox.connect, sandbox.disconnect and sandbox.size, and is pushed when the
// account changes. Claude and GitHub say whether new sandboxes sign in to each. A Free account pays nothing and has one
// size and room for one sandbox. Name and Sizes are missing while Instabox can't be reached.
type SandboxAccount struct {
	Type      string        `json:"type"`
	ID        string        `json:"id,omitempty"`
	Connected bool          `json:"connected"`
	Name      string        `json:"name,omitempty"`
	Free      bool          `json:"free,omitempty"`
	Claude    bool          `json:"claude,omitempty"`
	GitHub    bool          `json:"github,omitempty"`
	Sizes     []SandboxSize `json:"sizes"`
}

func NewSandboxAccount(id string) SandboxAccount {
	return SandboxAccount{Type: "sandbox.account", ID: id, Sizes: []SandboxSize{}}
}

// SandboxSignin answers sandbox.signin: the address the user opens in a browser, and for GitHub the code to type there.
// The sign-in ends in a sandbox.account push, or an error with this request's id.
type SandboxSignin struct {
	Type     string `json:"type"`
	ID       string `json:"id"`
	Provider string `json:"provider"`
	URL      string `json:"url"`
	Code     string `json:"code,omitempty"`
}

func NewSandboxSignin(id, provider, url, code string) SandboxSignin {
	return SandboxSignin{"sandbox.signin", id, provider, url, code}
}

// SandboxWork is what a sandbox holds that is on no remote: uncommitted files, and commits.
type SandboxWork struct {
	Files   int `json:"files"`
	Commits int `json:"commits"`
}

// Sandbox is one session's machine. RequestID is the sandbox.start that made it. Step is set while it starts or once
// that failed, with Reason and Code saying why; a deleted one's Reason is set when Zoes didn't delete it for being idle.
// HostID is the linked host it is, AgentID its session there, as this machine tags it, and Project the folder here it
// was started from. Since is when it began to run, 0 while paused. Work is missing while nobody knows. Kept is a sandbox
// idle for long enough to delete that Work keeps.
type Sandbox struct {
	RequestID string       `json:"requestId"`
	State     string       `json:"state"`
	Step      string       `json:"step,omitempty"`
	Reason    string       `json:"reason,omitempty"`
	Code      string       `json:"code,omitempty"`
	HostID    string       `json:"hostId,omitempty"`
	AgentID   string       `json:"agentId,omitempty"`
	Project   string       `json:"project"`
	Branch    string       `json:"branch,omitempty"`
	Provider  string       `json:"provider"`
	Prompt    string       `json:"prompt,omitempty"`
	VCPUs     int          `json:"vcpus"`
	MemMiB    int          `json:"memMiB"`
	Hourly    float64      `json:"hourly"`
	Since     int64        `json:"since,omitempty"`
	Work      *SandboxWork `json:"work,omitempty"`
	Kept      bool         `json:"kept,omitempty"`
}

// SandboxList is every sandbox, sent after hello and when one goes.
type SandboxList struct {
	Type      string    `json:"type"`
	Sandboxes []Sandbox `json:"sandboxes"`
}

func NewSandboxList(all []Sandbox) SandboxList {
	if all == nil {
		all = []Sandbox{}
	}
	return SandboxList{"sandbox.list", all}
}

// SandboxUpdate is one sandbox after it changed, and with an id answers sandbox.check.
type SandboxUpdate struct {
	Type    string  `json:"type"`
	ID      string  `json:"id,omitempty"`
	Sandbox Sandbox `json:"sandbox"`
}

func NewSandboxUpdate(id string, sb Sandbox) SandboxUpdate {
	return SandboxUpdate{"sandbox.update", id, sb}
}

// HostAgentLogin answers host.agent_login: the address that signs the provider in on the host, once the user opens it
// in a browser on this machine. It ends in host.agent_login.done.
type HostAgentLogin struct {
	Type     string `json:"type"`
	ID       string `json:"id"`
	HostID   string `json:"hostId"`
	Provider string `json:"provider"`
	URL      string `json:"url"`
}

func NewHostAgentLogin(id, hostID, provider, url string) HostAgentLogin {
	return HostAgentLogin{"host.agent_login", id, hostID, provider, url}
}

// HostAgentLoginDone is pushed when the login on a host ends; Message says why when it didn't work.
type HostAgentLoginDone struct {
	Type     string `json:"type"`
	HostID   string `json:"hostId"`
	Provider string `json:"provider"`
	OK       bool   `json:"ok"`
	Message  string `json:"message,omitempty"`
}

func NewHostAgentLoginDone(hostID, provider string, ok bool, message string) HostAgentLoginDone {
	return HostAgentLoginDone{"host.agent_login.done", hostID, provider, ok, message}
}
