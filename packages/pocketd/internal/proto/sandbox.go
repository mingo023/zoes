package proto

import (
	"maps"
	"slices"
)

// CapSandbox gates sandboxes, for owner conns only: sessions on cloud machines Zoes makes, which they share.
const CapSandbox = "sandbox.v1"

const (
	// CodeNoSandboxAccount is a verb that needs a provider connected first, or one whose key no longer works.
	CodeNoSandboxAccount = "sandbox_not_connected"
	// CodeSandboxSignin is a sign-in for sandboxes that didn't finish, or can't start.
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
	// SandboxSignins are the logins machines are sent.
	SandboxSignins = []string{"claude", "github"}
)

var sandboxVerbs = map[string]verbDecoder{
	"sandbox.status": func(fields, *ClientMessage) bool { return true },
	// The key is the user's Instabox API key.
	"sandbox.connect":    func(f fields, m *ClientMessage) bool { return f.text("key", &m.Password) },
	"sandbox.disconnect": func(fields, *ClientMessage) bool { return true },
	// Claude's sign-in, which ends in the code its page gives.
	"sandbox.claude":        func(fields, *ClientMessage) bool { return true },
	"sandbox.claude.code":   func(f fields, m *ClientMessage) bool { return f.text("code", &m.Password) },
	"sandbox.claude.cancel": func(fields, *ClientMessage) bool { return true },
	"sandbox.github":        func(f fields, m *ClientMessage) bool { return f.text("token", &m.Password) },
	"sandbox.signout": func(f fields, m *ClientMessage) bool {
		return f.text("provider", &m.Provider) && slices.Contains(SandboxSignins, m.Provider)
	},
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

// SandboxSize is a size the account may make: Hourly is dollars while it runs, and Chosen the one new machines get.
type SandboxSize struct {
	VCPUs  int     `json:"vcpus"`
	MemMiB int     `json:"memMiB"`
	Hourly float64 `json:"hourly"`
	Chosen bool    `json:"chosen"`
}

// SandboxAccount answers sandbox.status, sandbox.connect, sandbox.disconnect, sandbox.github, sandbox.signout and
// sandbox.size, and is pushed when the account changes. Claude says whether machines are signed in to it, and GitHub to
// whose account. A Free account pays nothing and has one size and room for one machine. Name and Sizes are missing while
// Instabox can't be reached.
type SandboxAccount struct {
	Type      string         `json:"type"`
	ID        string         `json:"id,omitempty"`
	Connected bool           `json:"connected"`
	Name      string         `json:"name,omitempty"`
	Free      bool           `json:"free,omitempty"`
	Claude    bool           `json:"claude,omitempty"`
	GitHub    *SandboxGitHub `json:"github,omitempty"`
	Sizes     []SandboxSize  `json:"sizes"`
}

// SandboxGitHub is whose token machines are sent. Expires is in Unix milliseconds, 0 for never.
type SandboxGitHub struct {
	Login   string `json:"login"`
	Name    string `json:"name,omitempty"`
	Avatar  string `json:"avatar,omitempty"`
	Expires int64  `json:"expires,omitempty"`
}

func NewSandboxAccount(id string) SandboxAccount {
	return SandboxAccount{Type: "sandbox.account", ID: id, Sizes: []SandboxSize{}}
}

// SandboxClaude answers sandbox.claude: the page the user opens in a browser, whose code goes back in
// sandbox.claude.code. The sign-in ends in another answer to the same request: a sandbox.account, or an error.
type SandboxClaude struct {
	Type string `json:"type"`
	ID   string `json:"id"`
	URL  string `json:"url"`
}

func NewSandboxClaude(id, url string) SandboxClaude { return SandboxClaude{"sandbox.claude", id, url} }

// SandboxWork is what a machine or a session's worktree holds that is on no remote: uncommitted files, and commits.
type SandboxWork struct {
	Files   int `json:"files"`
	Commits int `json:"commits"`
}

// Sandbox is one session on a machine. RequestID is the sandbox.start that made it. Step is set while it starts or once
// that failed, with Reason and Code saying why; a deleted one's Reason is set when its machine wasn't deleted for being
// idle. Machine is its machine's name and HostID the linked host that machine is, missing until it is made; both are
// missing once it is deleted. AgentID is its session there, as this machine tags it, and Project the folder here it was
// started from. Folder is that project's copy on the machine and Worktree where the session works there, once known.
// Since is when the machine began to run, 0 while paused. Work is what closing the session would lose: what its
// worktree holds, or all the machine does when no other session is on it. It is missing while nobody knows. Kept is a
// machine idle for long enough to delete that this session's Work keeps.
type Sandbox struct {
	RequestID string       `json:"requestId"`
	State     string       `json:"state"`
	Step      string       `json:"step,omitempty"`
	Reason    string       `json:"reason,omitempty"`
	Code      string       `json:"code,omitempty"`
	HostID    string       `json:"hostId,omitempty"`
	Machine   string       `json:"machine,omitempty"`
	AgentID   string       `json:"agentId,omitempty"`
	Project   string       `json:"project"`
	Folder    string       `json:"folder,omitempty"`
	Worktree  string       `json:"worktree,omitempty"`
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

// SandboxAction is what starting a session would do: join a machine, wake a paused one and join it, make one, or nothing
// while the only machine the account may have is full.
type SandboxAction string

const (
	SandboxJoin SandboxAction = "join"
	SandboxWake SandboxAction = "wake"
	SandboxMake SandboxAction = "make"
	SandboxFull SandboxAction = "full"
)

// SandboxMachine is a machine sessions share. HostID is missing while it is made. Seats is how many agents may work on
// it at once, and Working how many do or are about to.
type SandboxMachine struct {
	HostID  string  `json:"hostId,omitempty"`
	Name    string  `json:"name"`
	VCPUs   int     `json:"vcpus"`
	MemMiB  int     `json:"memMiB"`
	Hourly  float64 `json:"hourly"`
	Seats   int     `json:"seats"`
	Working int     `json:"working"`
	Paused  bool    `json:"paused,omitempty"`
}

// SandboxNext is where the next session goes, by the machine's name.
type SandboxNext struct {
	Action SandboxAction `json:"action"`
	Name   string        `json:"name"`
}

// SandboxMachines is every machine and where the next session goes, sent after hello and when either changes.
type SandboxMachines struct {
	Type     string           `json:"type"`
	Machines []SandboxMachine `json:"machines"`
	Next     SandboxNext      `json:"next"`
}

func NewSandboxMachines(all []SandboxMachine, next SandboxNext) SandboxMachines {
	return SandboxMachines{"sandbox.machines", all, next}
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
