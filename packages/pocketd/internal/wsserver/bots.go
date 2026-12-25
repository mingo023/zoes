package wsserver

import (
	"cmp"
	"errors"
	"fmt"
	"log"
	"slices"
	"sync"
	"time"

	"pocketd/internal/hub"
	"pocketd/internal/launch"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/registry"
)

// botCloseWait is how long a bot's sessions have to end before what is left of the bot goes.
const botCloseWait = 10 * time.Second

func (c *conn) servesBots() bool {
	return c.s.Bots != nil && slices.Contains(c.caps, proto.CapBots)
}

// hidden is whether session is a bot's and this client doesn't take those.
func (c *conn) hidden(session string) bool {
	return session != "" && c.s.Bots != nil && !c.servesBots() && c.s.Bots.ID(session) != ""
}

func (c *conn) takes() hub.Takes {
	return hub.Takes{Subagents: slices.Contains(c.caps, proto.CapSubagents), Bots: c.servesBots()}
}

// agents is agent.list without the sessions hidden from this client.
func (c *conn) agents() []proto.AgentSummary {
	return slices.DeleteFunc(c.s.agents(), func(a proto.AgentSummary) bool { return c.hidden(a.ID) })
}

// botOf is the bot session works for.
func (s *Server) botOf(session string) string {
	if s.Bots == nil {
		return ""
	}
	return s.Bots.ID(session)
}

// helloBots follows the bots from the first hello.
func (c *conn) helloBots() {
	if !c.servesBots() || c.stopBots != nil {
		return
	}
	var msgs <-chan []byte
	msgs, c.stopBots = c.s.Bots.Subscribe()
	c.send(proto.NewBotList(c.s.Bots.List()))
	for _, d := range c.s.Bots.Doing() {
		c.send(d)
	}
	go c.forward(msgs)
}

func (c *conn) closeBots() {
	if c.stopBots != nil {
		c.stopBots()
	}
}

// botVerb serves bots.*; without the cap they are unknown. Those that wait for an agent answer once it is done, and
// the connection's other messages go on meanwhile.
func (c *conn) botVerb(m proto.ClientMessage) error {
	if !c.servesBots() {
		return proto.ErrMalformed
	}
	v, bots := *m.Bot, c.s.Bots
	later := func(do func() error) error {
		go func() {
			if err := do(); err != nil {
				c.send(errorReply(m.ID, err))
				return
			}
			c.send(proto.NewAck(m.ID))
		}()
		return nil
	}
	var err error
	switch m.Type {
	case "bots.create":
		who := launchWho(c.who)
		go func() {
			b, fl := c.s.createBot(who, v.ID, v.New)
			if fl != nil {
				c.send(proto.NewCodedError(m.ID, fl.Code, fl.Message, fl.Detail))
				return
			}
			c.send(proto.NewBotCreated(m.ID, b.ID, b.AgentID))
		}()
		return nil
	case "bots.update":
		return later(func() error { return c.s.updateBot(v.ID, v.Edit) })
	case "bots.delete":
		return later(func() error { return c.s.deleteBot(v.ID) })
	case "bots.thread.delete":
		return later(func() error { return c.s.deleteThread(v.ID, v.ThreadID) })
	case "bots.memory.get":
		soul, lines, err := bots.Memory(v.ID)
		if err == nil {
			c.send(proto.NewBotMemory(m.ID, v.ID, soul, lines))
		}
		return err
	case "bots.pause":
		err = bots.Pause(v.ID, v.Paused)
	case "bots.soul.set":
		err = bots.SetSoul(v.ID, v.Text)
	case "bots.memory.set":
		err = bots.SetLine(v.ID, v.LineID, v.Text)
	case "bots.memory.undo":
		err = bots.Undo(v.ID, v.LineID)
	case "bots.thread.done":
		err = bots.SetDone(v.ID, v.ThreadID, v.Done)
	case "bots.thread.rename":
		err = bots.RenameThread(v.ID, v.ThreadID, v.Title)
	case "bots.chat.get":
		messages, older, err := bots.Chat(v.ID, v.ThreadID, v.Before, v.Limit)
		if err == nil {
			c.send(proto.NewBotChat(m.ID, v.ID, v.ThreadID, messages, older))
		}
		return err
	case "bots.steps.get":
		items, err := bots.Steps(v.ID, v.MessageID)
		if err == nil {
			c.send(proto.NewBotSteps(m.ID, v.ID, v.MessageID, items))
		}
		return err
	case "bots.send":
		return later(func() error { return bots.Say(v.ID, v.ThreadID, v.MessageID, v.Text) })
	case "bots.stop":
		return later(func() error { return bots.StopTurn(v.ID, v.ThreadID) })
	}
	if err == nil {
		c.send(proto.NewAck(m.ID))
	}
	return err
}

// making is a bot being created, which a retry waits for.
type making struct {
	done chan struct{}
	bot  proto.Bot
	fail *launch.Failure
}

type makings struct {
	mu   sync.Mutex
	bots map[string]*making
}

// createBot makes bot id and starts its main chat, or answers with the bot a create before this one made.
func (s *Server) createBot(w launch.Who, id string, n proto.NewBot) (proto.Bot, *launch.Failure) {
	s.makingBots.mu.Lock()
	x := s.makingBots.bots[id]
	if x != nil {
		s.makingBots.mu.Unlock()
		<-x.done
		return x.bot, x.fail
	}
	x = &making{done: make(chan struct{})}
	if s.makingBots.bots == nil {
		s.makingBots.bots = map[string]*making{}
	}
	s.makingBots.bots[id] = x
	s.makingBots.mu.Unlock()
	x.bot, x.fail = s.makeBot(w, id, n)
	s.makingBots.mu.Lock()
	delete(s.makingBots.bots, id)
	s.makingBots.mu.Unlock()
	close(x.done)
	return x.bot, x.fail
}

func (s *Server) makeBot(w launch.Who, id string, n proto.NewBot) (proto.Bot, *launch.Failure) {
	b, had := s.Bots.Get(id)
	if b.AgentID != "" {
		return b, nil
	}
	if !had {
		var err error
		if b, err = s.Bots.Create(id, n); err != nil {
			f := orch.AsFailure(err)
			if errors.Is(err, registry.ErrUnknownProject) {
				f.Code = proto.CodeUnknownProject
			}
			return b, &launch.Failure{Code: f.Code, Message: f.Message}
		}
	}
	r := s.startBot(w, b)
	b.AgentID = r.AgentID
	if r.Err != nil && !had {
		// Its chat never started, so there is no bot.
		if t := s.Terminals.Get(r.TerminalID); t != nil {
			s.Bots.End(id)
			t.Close()
			s.ended([]string{r.AgentID})
		}
		if err := s.Bots.Delete(id); err != nil {
			log.Printf("bots: taking back %s: %v", id, err)
		}
	}
	return b, r.Err
}

func (s *Server) startBot(w launch.Who, b proto.Bot) launch.Result {
	spec := proto.LaunchSpec{Bot: b.ID, Project: b.Project, Provider: b.Provider, Model: b.Model, Effort: b.Effort, Access: b.Access, Chat: true}
	return s.Launch.Create(w, "bot:"+b.ID, spec, func(string, string) {}, func(launch.Creating) {})
}

// StartBots starts a chat for each bot that has none, as when pocketd stopped before it started.
func (s *Server) StartBots() {
	list, _ := s.Bots.List()
	for _, b := range list {
		if _, err := s.Agents.Get(b.AgentID); err == nil {
			continue
		}
		if r := s.startBot(launch.Who{Owner: true, Key: "bots"}, b); r.Err != nil {
			log.Printf("bot %s has no chat: %s", b.ID, r.Err.Message)
		}
	}
}

// updateBot changes the bot, and its running main chat with it. Another agent takes over with the next message, which
// hands it the conversation.
func (s *Server) updateBot(id string, e proto.BotEdit) error {
	b, ok := s.Bots.Get(id)
	if !ok {
		return s.Bots.Update(id, e)
	}
	provider := b.Provider
	if e.Provider != nil && *e.Provider != b.Provider {
		provider = *e.Provider
		none := ""
		// They name the other agent's.
		e.Model, e.Effort = cmp.Or(e.Model, &none), cmp.Or(e.Effort, &none)
	}
	changed := func(to *string, was string) string {
		if to == nil || *to == was {
			return ""
		}
		return *to
	}
	p := orch.SettingsPayload{Model: changed(e.Model, b.Model), Effort: changed(e.Effort, b.Effort), Access: changed(e.Access, b.Access)}
	if err := launch.ValidSwitch(provider, p.Model, p.Effort); err != nil {
		return &orch.Failure{Code: proto.CodeBotInvalid, Message: err.Error()}
	}
	if a, err := s.Agents.Get(b.AgentID); err == nil {
		if a.Provider() != provider {
			p.Model, p.Effort = "", ""
		}
		if p.Model != "" || p.Effort != "" || p.Access != "" {
			if _, err := s.Orch.DispatchWait(orch.NewCommand("", orch.CmdSessionSettings, b.AgentID, p), promptWait); err != nil {
				return err
			}
		}
	}
	return s.Bots.Update(id, e)
}

// deleteBot closes the bot's sessions and drops the rest of it. A thread's worktree with uncommitted work stays.
func (s *Server) deleteBot(id string) error {
	b, ok := s.Bots.Get(id)
	if !ok {
		return nil
	}
	s.Bots.End(id)
	sessions := []string{b.AgentID}
	for _, t := range s.Bots.Threads(id) {
		if t.AgentID != "" {
			sessions = append(sessions, t.AgentID)
		}
	}
	for _, x := range sessions {
		if err := s.closeSession(x); err != nil {
			log.Printf("bot %s: closing session %s: %v", id, x, err)
		}
	}
	s.ended(sessions)
	if err := s.Bots.Delete(id); err != nil {
		return err
	}
	if err := s.Orch.Store().Unbot(id); err != nil {
		return err
	}
	return s.Automations.Reload()
}

// deleteThread closes the thread's session and drops what was said in it. Its branch and uncommitted work stay.
func (s *Server) deleteThread(bot, id string) error {
	t, err := s.Bots.Thread(bot, id)
	if err != nil {
		return err
	}
	if t.AgentID != "" {
		if err := s.closeSession(t.AgentID); err != nil {
			return err
		}
		if !s.ended([]string{t.AgentID}) {
			return fmt.Errorf("The thread is still ending")
		}
	}
	return s.Bots.DropThread(bot, id)
}

func (s *Server) closeSession(id string) error {
	if _, err := s.Agents.Get(id); err != nil {
		return nil
	}
	_, err := s.Orch.DispatchWait(orch.Command{Kind: orch.CmdSessionClose, Session: id}, promptWait)
	return err
}

// ended waits for sessions to be gone, and says whether they are.
func (s *Server) ended(sessions []string) bool {
	running := func(id string) bool { _, err := s.Agents.Get(id); return err == nil }
	for deadline := time.Now().Add(botCloseWait); slices.ContainsFunc(sessions, running); time.Sleep(50 * time.Millisecond) {
		if time.Now().After(deadline) {
			return false
		}
	}
	return true
}
