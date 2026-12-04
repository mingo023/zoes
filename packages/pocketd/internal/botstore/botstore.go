// Package botstore keeps the bots, the groups they are in and the records of their runs in pocketd.db, and
// each bot's and group's folder under pocketd's state folder. It imports only the standard library.
package botstore

import "errors"

const (
	// Owner is the person every client of this host is, today. A column naming a person holds it, so a
	// shared host later needs no migration.
	Owner = "owner"

	KindChat, KindDelegated, KindWorker, KindAutomation = "chat", "delegated", "worker", "automation"
	IdentityApp, IdentityOwner                          = "app", "owner"
	// MaxChainDepth is how many hops a bot chain may go below its root; plain sessions keep orch.Limits.Depth.
	MaxChainDepth = 5

	CodeNotAMember   = "not_a_member"
	CodeChainTooDeep = "chain_too_deep"
	CodeChainLoop    = "chain_loop"

	// MetaMigrated is the meta key MigrateTeams sets once every Team has its bots.
	MetaMigrated = "bots.migrated.009"
)

var (
	ErrUnknown   = errors.New("no such bot, group or run")
	ErrNameTaken = errors.New("a bot already has that name")
	ErrNotMember = errors.New("not a member of a group you share")
	// ErrProjectTaken refuses a second Software house on a project: the client talks to one PM per project.
	ErrProjectTaken = errors.New("This project already has a Software house")
)

// Bot is a row of bots: who a bot is and how its runs start.
type Bot struct {
	ID, Name, Host, Project, Template, TemplateKey string // Project: project id, "" none
	Model                                          string // "" = host default (NULL in the DB)
	Effort                                         string
	Tools                                          []string // nil = all built-in tools
	DisallowedTools                                []string
	Access                                         string // ask | edits | auto | full
	GitHubIdentity                                 string // "" = inherit, "app", "owner"
	Askers                                         []string
	Avatar                                         string
	Paused, FirstRun                               bool
	Terminal                                       string // home chat
	LookAround, TidyUp                             string
	CreatedAt                                      int64
	Position                                       int
}

// Group is a row of bot_groups: bots working together, with a lead and a shared folder.
type Group struct {
	ID, Name, Project, Template, LeadBot, GitHubIdentity string
	Folder                                               string // relative to state/
	PM, Terminal                                         string // compat: the lead's current session, for team.list
	CreatedAt                                            int64
	Position                                             int
}

// Member is a row of group_members.
type Member struct {
	Group, Bot string
	Position   int
}
