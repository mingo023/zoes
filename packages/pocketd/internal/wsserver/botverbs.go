package wsserver

import (
	"errors"
	"slices"
	"strings"
	"time"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/launch"
	"pocketd/internal/proto"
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
		c.botDone(m.ID, c.s.Bots.DeleteBot(m.BotID))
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
