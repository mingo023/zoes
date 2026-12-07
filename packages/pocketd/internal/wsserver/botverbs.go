package wsserver

import (
	"cmp"
	"errors"
	"slices"
	"strings"
	"time"

	"pocketd/internal/automation"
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
// as provenance only. Made from an automation, the bot takes its prompt as the job and its project, and the
// automation becomes the bot's wake, so it runs once, as the bot.
func (s *Server) createBot(m proto.ClientMessage) error {
	if err := ownLogin("", m.GitHubIdentity, m.AckOwnLogin); err != nil {
		return err
	}
	auto, err := s.automationForBot(m.AutomationID)
	if err != nil {
		return err
	}
	var project string
	if auto.ID != "" {
		m.Job = cmp.Or(m.Job, auto.Prompt)
		project, err = s.automationProject(auto.Folder)
	} else {
		project, err = s.projectID(m.Project)
	}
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
	made, err := s.Bots.CreateBot(b, soul, skills, time.Now().UnixMilli())
	if err != nil || auto.ID == "" {
		return err
	}
	// The owner turning it into a bot approves the bot's runs, as turning a wake on would.
	if err := s.Automations.AttachBot(auto.ID, made.ID, botstore.Owner, s.Scheduler.Now()); err != nil {
		return errors.Join(err, s.deleteBot(made.ID))
	}
	return nil
}

var errBotNeedsClaude = errors.New("Only Claude Code runs bots. Switch this automation to Claude Code first")

// deleteWakes deletes the automations that are wakes of bot id, which go with the bot.
func (s *Server) deleteWakes(id string) error {
	if s.Automations == nil {
		return nil
	}
	autos, _ := s.Automations.Snapshot()
	for _, a := range autos {
		if a.BotID != id {
			continue
		}
		if err := s.Automations.Delete(a.ID); err != nil && !errors.Is(err, automation.ErrUnknown) {
			return err
		}
	}
	return nil
}

// automationProject is the id of the project holding folder, an automation's folder: the project's root or one of
// its worktrees.
func (s *Server) automationProject(folder string) (string, error) {
	if s.Registry == nil {
		return "", errUnknownProject
	}
	id, _, err := automation.Place(s.Registry.Load(), folder)
	return id, err
}

// automationForBot is automation id, which a new bot is made from; none when id is "".
func (s *Server) automationForBot(id string) (proto.Automation, error) {
	if id == "" {
		return proto.Automation{}, nil
	}
	if s.Automations == nil {
		return proto.Automation{}, automation.ErrUnknown
	}
	a, ok := s.Automations.Automation(id)
	switch {
	case !ok:
		return a, automation.ErrUnknown
	case a.BotID != "":
		return a, automation.ErrTaken
	case a.Provider != providers.Claude.ID:
		return a, errBotNeedsClaude
	}
	return a, nil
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
		Askers: p.Askers, Paused: p.Paused, CodeWork: p.CodeWork, OpenAtOnce: p.OpenAtOnce, QuietTicketChanges: p.TicketQuiet, TicketOnlyFound: p.TicketOnlyFound, BotWakes: storeBotWakes(p.BotWakes)}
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
	var old botstore.Bot
	if p.BotWakes != nil || p.Name != nil {
		old, _ = s.Bots.Bot(m.BotID)
	}
	b, err := s.Bots.UpdateBot(m.BotID, patch)
	if err != nil {
		return err
	}
	if p.BotWakes != nil || b.Name != old.Name {
		s.regrouped(ruleSenders(old, b))
	}
	return nil
}

// ruleSenders are the bots a change to bot after, from before, tells something new: each sender whose hand-off rule
// was added, removed or edited, and every sender of the rules it has when its name changed, once. A sender's
// instructions name the bot that takes its hand-offs.
func ruleSenders(before, after botstore.Bot) []string {
	renamed := before.Name != after.Name
	var out []string
	for _, w := range before.BotWakes {
		if renamed || !slices.Contains(after.BotWakes, w) {
			out = append(out, w.From)
		}
	}
	for _, w := range after.BotWakes {
		if renamed || !slices.Contains(before.BotWakes, w) {
			out = append(out, w.From)
		}
	}
	slices.Sort(out)
	return slices.Compact(out)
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

// openBot shows bot id's home chat: a live one stays, else a new chat starts and becomes the bot's home chat. group
// is the group it is opened through ("" for none), so the run's GitHub identity resolves through it.
func (s *Server) openBot(w launch.Who, key, id, group string) error {
	if _, err := s.Bots.Bot(id); err != nil {
		return err
	}
	_, err := s.Launch.Home(id, group, func(spec proto.LaunchSpec) launch.Result { return s.run(w, key, spec) })
	return err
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
// keyring does not; a refused delete keeps them); then the live members of the groups it was in, and the
// senders of its hand-off rules, hear that their instructions changed.
func (s *Server) deleteBot(id string) error {
	audience, err := deletionAudience(s.Bots, id)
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
	if err := s.deleteWakes(id); err != nil {
		return err
	}
	s.forgetConnectorSecrets(id, cs)
	s.regrouped(audience)
	return nil
}

// deletionAudience are the bots told that bot id is gone: its group mates, and the senders of the hand-off rules it has,
// whose instructions name it.
func deletionAudience(store *botstore.Store, id string) ([]string, error) {
	out, err := groupMates(store, id)
	if err != nil {
		return nil, err
	}
	b, err := store.Bot(id)
	if err != nil {
		return nil, err
	}
	for _, w := range b.BotWakes {
		out = append(out, w.From)
	}
	slices.Sort(out)
	return slices.Compact(out), nil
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
