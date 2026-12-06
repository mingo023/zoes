package launch

import (
	"sync"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/proto"
	"pocketd/internal/providers"
)

// BotKickoff is the first prompt of a first-run bot's new home chat, so it opens with the bot's greeting; slice F's
// TurnPrefix adds the first-run rules to this turn.
const BotKickoff = "Your owner just opened this chat. Greet them and ask what they want from you today."

// homeLocks holds a lock per bot id, so two opens of one bot start one home chat.
var homeLocks sync.Map

// HomeChat is a bot's Home chat: its agent and terminal, and whether this call started it.
type HomeChat struct {
	AgentID, TerminalID string
	Started             bool
}

// lockHome holds bot id's open lock until the returned func runs, so nothing else opens or ends its Home chat meanwhile.
func lockHome(id string) func() {
	lock, _ := homeLocks.LoadOrStore(id, &sync.Mutex{})
	lock.(*sync.Mutex).Lock()
	return lock.(*sync.Mutex).Unlock
}

// Home is bot id's Home chat: a live one stays, else start runs a new chat that becomes the bot's Home chat. group
// is the group it is opened through ("" for none), so the run's GitHub identity resolves through it.
func (l *Launcher) Home(id, group string, start func(proto.LaunchSpec) Result) (HomeChat, error) {
	defer lockHome(id)()
	return l.home(id, group, start)
}

// home is Home with the bot's open lock held.
func (l *Launcher) home(id, group string, start func(proto.LaunchSpec) Result) (HomeChat, error) {
	b, err := l.Bots.Store.Bot(id)
	if err != nil {
		return HomeChat{}, err
	}
	if b.Terminal != "" && l.d != nil && l.d.Terminals != nil && l.d.Terminals.Get(b.Terminal) != nil {
		a, _ := l.agentIn(b.Terminal)
		return HomeChat{AgentID: a.ID, TerminalID: b.Terminal}, nil
	}
	r := start(HomeSpec(b, l.BotFolder(b), group))
	if r.Err != nil {
		return HomeChat{}, r.Err
	}
	if err := l.Bots.Store.SetBotTerminal(b.ID, r.TerminalID); err != nil {
		return HomeChat{}, err
	}
	return HomeChat{AgentID: r.AgentID, TerminalID: r.TerminalID, Started: true}, nil
}

// Renew drops bot id's Home chat and starts the one that follows it at once, through group; the caller closes the old
// one. It holds the bot's open lock, so no open in between finds the old chat.
func (l *Launcher) Renew(id, group string, start func(proto.LaunchSpec) Result) (HomeChat, error) {
	defer lockHome(id)()
	if err := l.Bots.Store.SetBotTerminal(id, ""); err != nil {
		return HomeChat{}, err
	}
	return l.home(id, group, start)
}

// BotFolder is where bot b's home chat runs: its project's main checkout, or, for a bot of no project (or of one no
// longer listed), its own folder state/bots/<id>.
func (l *Launcher) BotFolder(b botstore.Bot) string {
	if b.Project != "" && l.reg != nil {
		f := l.reg.Load()
		for _, p := range f.Projects {
			if f.Repos[p].ID == b.Project {
				return p
			}
		}
	}
	return l.Bots.Store.Dir(b.ID)
}

// HomeSpec is the launch of bot b's home chat in folder, opened through group ("" for none): a claude chat that runs
// as b at b's access. A first-run bot's chat opens with the kickoff turn; any other waits for its owner.
func HomeSpec(b botstore.Bot, folder, group string) proto.LaunchSpec {
	prompt := ""
	if b.FirstRun {
		prompt = BotKickoff
	}
	return proto.LaunchSpec{Project: folder, Checkout: proto.Checkout{Worktree: folder}, Provider: providers.Claude.ID,
		Access: b.Access, Prompt: prompt, Chat: true,
		Bot: &bots.Bot{Role: bots.Role(b.TemplateKey), ID: b.ID, Name: b.Name, Kind: botstore.KindChat, Approver: botstore.Owner, Group: group}}
}
