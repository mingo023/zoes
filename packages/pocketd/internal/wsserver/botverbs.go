package wsserver

import (
	"errors"
	"slices"
	"strings"
	"sync"
	"time"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/launch"
	"pocketd/internal/proto"
	"pocketd/internal/providers"
)

// botVerb serves the bot verbs to a connection that offers bots.v2; without it they are as unknown as they were
// before it. Each answers with an ack or a coded error; the bots.v2 feed sends the changed bot.list on its own.
func (c *conn) botVerb(m proto.ClientMessage) error {
	if c.s.Bots == nil || !slices.Contains(c.caps, proto.CapBotsV2) {
		return proto.ErrMalformed
	}
	switch m.Type {
	case "bot.create":
		c.botDone(m.ID, c.s.createBot(m))
	case "bot.update":
		c.botDone(m.ID, c.s.updateBot(m))
	case "bot.delete":
		c.botDone(m.ID, c.s.deleteBot(m.BotID))
	case "bot.open":
		w, key := launchWho(c.who), "bot:"+m.BotID+":"+c.key+":"+m.ID
		go func() { c.botDone(m.ID, c.s.openBot(w, key, m.BotID, "")) }()
	case "bot.file.read":
		f, err := c.s.Bots.ReadBotFile(m.BotID, m.Path)
		c.botFile(m, f, err)
	case "bot.file.write":
		f, err := c.s.Bots.WriteBotFile(m.BotID, m.Path, m.Content, m.BaseRevision)
		c.botFile(m, f, err)
	default:
		return proto.ErrMalformed
	}
	return nil
}

// errOwnLoginNotAcknowledged refuses moving a bot or a group onto the owner's own GitHub login without the client
// having shown the warning (decision 23: in own-login mode the guard is a seatbelt, not a sandbox).
var errOwnLoginNotAcknowledged = errors.New("working as your own GitHub login needs its warning acknowledged")

// ownLogin refuses moving from identity current ("" for a new bot or group) to next, when next is the owner's own
// login, it wasn't already, and ack doesn't confirm the warning was shown.
func ownLogin(current, next string, ack bool) error {
	if next == botstore.IdentityOwner && current != botstore.IdentityOwner && !ack {
		return errOwnLoginNotAcknowledged
	}
	return nil
}

// botDone answers a bot verb: an ack, or the error coded so a client can say what went wrong.
func (c *conn) botDone(id string, err error) {
	var failed *launch.Failure
	switch {
	case err == nil:
		c.send(proto.NewAck(id))
	case errors.Is(err, errOwnLoginNotAcknowledged):
		c.send(proto.NewErrorCode(id, proto.CodeOwnLoginNotAcknowledged, err.Error()))
	case errors.Is(err, botstore.ErrNameTaken):
		c.send(proto.NewErrorCode(id, proto.CodeBotExists, err.Error()))
	case errors.Is(err, botstore.ErrUnknown):
		c.send(proto.NewErrorCode(id, proto.CodeUnknownBot, "This bot no longer exists"))
	case errors.Is(err, errUnknownProject):
		c.send(proto.NewErrorCode(id, proto.CodeUnknownProject, err.Error()))
	case errors.As(err, &failed):
		c.send(proto.NewCodedError(id, failed.Code, failed.Message, failed.Detail))
	default:
		c.send(proto.NewError(id, err.Error()))
	}
}

// createBot makes the bot m asks for on this host (hostId only routed the message here). It starts with first_run
// set and its job as SOUL.md's first paragraph; with no GitHub identity named it inherits one, the App while it is
// in no group. A one-member template gives it that member's soul, skills and settings; any other template is kept
// as provenance only.
func (s *Server) createBot(m proto.ClientMessage) error {
	if err := ownLogin("", m.GitHubIdentity, m.AckOwnLogin); err != nil {
		return err
	}
	project, err := s.projectID(m.Project)
	if err != nil {
		return err
	}
	b := botstore.Bot{Name: m.Name, Project: project, Template: m.Template, Avatar: m.Avatar,
		GitHubIdentity: m.GitHubIdentity, FirstRun: true}
	soul, skills := botstore.StarterSoul(m.Job), map[string][]byte(nil)
	if m.Template != "" {
		t, err := bots.Find(s.Bots, m.Template)
		if err != nil {
			return err
		}
		soul, skills = fromTemplate(&b, t, m.Job)
	}
	_, err = s.Bots.CreateBot(b, soul, skills, time.Now().UnixMilli())
	return err
}

// fromTemplate fills b from t when t has one member, and gives the soul (the job first, when there is one) and the
// skills b is made with. A template of more members changes nothing: b gets the starter soul of its job.
func fromTemplate(b *botstore.Bot, t botstore.Template, job string) ([]byte, map[string][]byte) {
	if len(t.Members) != 1 {
		return botstore.StarterSoul(job), nil
	}
	tm := t.Members[0]
	b.TemplateKey, b.Model, b.Effort, b.Access = tm.Key, tm.Model, tm.Effort, tm.Access
	b.Tools, b.DisallowedTools = tm.Tools, tm.DisallowedTools
	soul := tm.Soul
	if job = strings.TrimSpace(job); job != "" {
		soul = append([]byte(job+"\n\n"), tm.Soul...)
	}
	return soul, tm.Skills
}

// updateBot applies m's patch; its project, a path on the wire, is stored as the project's id ("" for none).
func (s *Server) updateBot(m proto.ClientMessage) error {
	if m.BotPatch == nil {
		return errors.New("bot.update needs a patch")
	}
	p := m.BotPatch
	if p.GitHubIdentity != nil {
		b, err := s.Bots.Bot(m.BotID)
		if err != nil {
			return err
		}
		if err := ownLogin(b.GitHubIdentity, *p.GitHubIdentity, m.AckOwnLogin); err != nil {
			return err
		}
	}
	patch := botstore.BotPatch{Name: p.Name, Model: p.Model, Effort: p.Effort, Access: p.Access,
		GitHubIdentity: p.GitHubIdentity, Avatar: p.Avatar, Tools: p.Tools, DisallowedTools: p.DisallowedTools,
		Askers: p.Askers, Paused: p.Paused}
	if p.AllTools {
		every := []string(nil) // a pointer to no list: every built-in tool
		patch.Tools = &every
	}
	if p.Project != nil {
		id, err := s.projectID(*p.Project)
		if err != nil {
			return err
		}
		patch.Project = &id
	}
	_, err := s.Bots.UpdateBot(m.BotID, patch)
	return err
}

// projectID is the id of the listed project at path, "" for no project; a path not listed is errUnknownProject.
func (s *Server) projectID(path string) (string, error) {
	if path == "" {
		return "", nil
	}
	if s.Registry == nil {
		return "", errUnknownProject
	}
	f := s.Registry.Load()
	if id := f.Repos[path].ID; id != "" && slices.Contains(f.Projects, path) {
		return id, nil
	}
	return "", errUnknownProject
}

// BotKickoff is the first prompt of a first-run bot's new home chat, so it opens with the bot's greeting; slice F's
// TurnPrefix adds the first-run rules to this turn.
const BotKickoff = "Your owner just opened this chat. Greet them and ask what they want from you today."

// opening holds a lock per bot id, so two opens of one bot start one home chat.
var opening sync.Map

// openBot shows bot id's home chat: a live one stays, else a new chat starts and becomes the bot's home chat. group
// is the group it is opened through ("" for none), so the run's GitHub identity resolves through it.
func (s *Server) openBot(w launch.Who, key, id, group string) error {
	lock, _ := opening.LoadOrStore(id, &sync.Mutex{})
	lock.(*sync.Mutex).Lock()
	defer lock.(*sync.Mutex).Unlock()
	b, err := s.Bots.Bot(id)
	if err != nil {
		return err
	}
	if b.Terminal != "" && s.Terminals != nil && s.Terminals.Get(b.Terminal) != nil {
		return nil
	}
	r := s.run(w, key, homeChatSpec(b, s.botFolder(b), group))
	if r.Err != nil {
		return r.Err
	}
	return s.Bots.SetBotTerminal(b.ID, r.TerminalID)
}

// botFolder is where bot b's home chat runs: its project's main checkout, or, for a bot of no project (or of one no
// longer listed), its own folder state/bots/<id>.
func (s *Server) botFolder(b botstore.Bot) string {
	if b.Project != "" && s.Registry != nil {
		if path := projectPaths(s.Registry.Load())[b.Project]; path != "" {
			return path
		}
	}
	return s.Bots.Dir(b.ID)
}

// homeChatSpec is the launch of bot b's home chat in folder, opened through group ("" for none): a claude chat
// that runs as b at b's access. A first-run bot's chat opens with the kickoff turn; any other waits for its owner.
func homeChatSpec(b botstore.Bot, folder, group string) proto.LaunchSpec {
	prompt := ""
	if b.FirstRun {
		prompt = BotKickoff
	}
	return proto.LaunchSpec{Project: folder, Checkout: proto.Checkout{Worktree: folder}, Provider: providers.Claude.ID,
		Access: b.Access, Prompt: prompt, Chat: true,
		Bot: &bots.Bot{Role: bots.Role(b.TemplateKey), ID: b.ID, Name: b.Name, Kind: botstore.KindChat, Approver: botstore.Owner, Group: group}}
}

// botFile answers bot.file.read and bot.file.write with the file as it now is, or a stale write with stale_file
// and the file's revision now in the detail: writing again on it keeps the client's text, reading takes theirs.
func (c *conn) botFile(m proto.ClientMessage, f botstore.BotFile, err error) {
	switch {
	case err == nil:
		c.send(proto.NewBotFile(m.ID, m.BotID, f.Path, f.Content, f.Revision))
	case errors.Is(err, botstore.ErrStaleFile):
		c.send(proto.NewCodedError(m.ID, proto.CodeStaleFile, err.Error(), f.Revision))
	default:
		c.botDone(m.ID, err)
	}
}

// deleteBot deletes bot id and its folder, then its connector secrets (read before, since its rows cascade and the
// keyring does not; a refused delete keeps them); then the live members of the groups it was in hear that their
// roster changed.
func (s *Server) deleteBot(id string) error {
	mates, err := groupMates(s.Bots, id)
	if err != nil {
		return err
	}
	cs, err := s.Bots.Connectors(id)
	if err != nil {
		return err
	}
	if err := s.Bots.DeleteBot(id); err != nil {
		return err
	}
	s.forgetConnectorSecrets(id, cs)
	s.regrouped(mates)
	return nil
}

// groupMates are the other members of every group bot id is in, each once, sorted.
func groupMates(store *botstore.Store, id string) ([]string, error) {
	gs, err := store.GroupsOf(id)
	if err != nil {
		return nil, err
	}
	var out []string
	for _, g := range gs {
		members, err := store.Members(g.ID)
		if err != nil {
			return nil, err
		}
		for _, b := range members {
			if b.ID != id {
				out = append(out, b.ID)
			}
		}
	}
	slices.Sort(out)
	return slices.Compact(out), nil
}
