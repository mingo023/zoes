package orchhost

import (
	"cmp"
	"context"
	"log"
	"path/filepath"
	"slices"
	"time"

	"pocketd/internal/agent"
	"pocketd/internal/bots"
	"pocketd/internal/launch"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// botHandoff is how the user's next message p takes a bot's main chat to the agent the bot was switched to; nil for
// one that already runs it, and mid-turn, when the message joins the turn.
func (h *Host) botHandoff(a *agent.Agent, p orch.TurnPayload) (*proto.ChatHandoff, error) {
	if h.Bots == nil || p.Origin != "" && p.Origin != orch.OriginUser || turnless(a, p.Text) {
		return nil, nil
	}
	b, ok := h.Bots.OfSession(a.ID())
	if turn := a.Turn(); !ok || b.Provider == a.Provider() || turn != "idle" && turn != "done" {
		return nil, nil
	}
	d, ok := a.Driver().(interface {
		PreviewContext(provider, model string) (proto.ContextPreview, error)
	})
	if !ok {
		return nil, agent.ErrResuming
	}
	c, err := d.PreviewContext(b.Provider, b.Model)
	if err != nil {
		return nil, err
	}
	return &proto.ChatHandoff{Provider: b.Provider, Model: b.Model, Context: c.Context, Revision: c.Revision}, nil
}

func (h *Host) handedOff(a *agent.Agent, to proto.ChatHandoff) {
	if h.Bots == nil {
		return
	}
	b, ok := h.Bots.OfSession(a.ID())
	if !ok {
		return
	}
	if b.Provider != to.Provider {
		if err := h.Bots.HandedOff(a.ID(), to.Provider, to.Model); err != nil {
			log.Printf("bot %s: %v", b.ID, err)
		}
		return
	}
	if b.Effort != "" {
		if err := launch.Switch(a, "", b.Effort, nil, ""); err != nil {
			log.Printf("bot %s: effort %s: %v", b.ID, b.Effort, err)
		}
	}
}

// switched keeps with the bot what its main chat was switched to.
func (h *Host) switched(a *agent.Agent, model, effort, access string) {
	if h.Bots == nil {
		return
	}
	if err := h.Bots.Switched(a.ID(), a.Provider(), model, effort, access); err != nil {
		log.Printf("bots: settings of session %s: %v", a.ID(), err)
	}
}

// Peers is bots.Bots.Peers over the running sessions, oldest first.
func (h *Host) Peers(ids []string) []bots.Peer {
	var live []proto.AgentSummary
	for _, id := range ids {
		if a, err := h.Registry.Get(id); err == nil {
			live = append(live, a.Summary())
		}
	}
	slices.SortFunc(live, func(a, b proto.AgentSummary) int { return cmp.Compare(b.UpdatedAt, a.UpdatedAt) })
	live = live[:min(len(live), bots.MaxPeers)]
	slices.SortFunc(live, func(a, b proto.AgentSummary) int {
		return cmp.Or(cmp.Compare(a.CreatedAt, b.CreatedAt), cmp.Compare(a.ID, b.ID))
	})
	out := make([]bots.Peer, len(live))
	for i, s := range live {
		out[i] = bots.Peer{Agent: s.ID, State: "idle", Branch: s.Branch, Reply: h.engine.Store().LatestReply(s.ID)}
		switch {
		case s.Status == "needsYou":
			out[i].State = "waiting for the user"
		case s.Status == "working":
			out[i].State, out[i].Files = "working", h.editing(s)
		case s.Failed:
			out[i].State = "failed"
		}
	}
	return out
}

// editing is the last files the session's turn changed, at most 3.
func (h *Host) editing(s proto.AgentSummary) []string {
	items := h.Items(s.ID)
	var files []string
	for i := len(items) - 1; i >= 0 && len(files) < 3 && items[i].Kind != "user"; i-- {
		c := items[i].Call
		if c == nil || c.Detail.Kind != "edit" && c.Detail.Kind != "write" {
			continue
		}
		path := c.Detail.Path
		if rel, err := filepath.Rel(s.Cwd, path); err == nil && filepath.IsLocal(rel) {
			path = rel
		}
		if !slices.Contains(files, path) {
			files = append(files, path)
		}
	}
	return files
}

// BotOf is mcp's: the bot session works for, and whether it is the bot's main chat.
func (h *Host) BotOf(session string) (b proto.Bot, main, ok bool) {
	if h.Bots == nil {
		return proto.Bot{}, false, false
	}
	b, ok = h.Bots.Of(session)
	return b, ok && b.AgentID == session, ok
}

// BotIn is mcp's: an agent may ask for its tools before it shows up as a session.
func (h *Host) BotIn(terminal string) (bot string, main bool) {
	if h.Bots == nil {
		return "", false
	}
	if s, ok := h.SessionIn(terminal); ok {
		b, main, _ := h.BotOf(s.ID)
		return b.ID, main
	}
	return h.Bots.StartingIn(terminal)
}

func (h *Host) Remember(session string, r bots.Remember) error { return h.Bots.Remember(session, r) }

// BotChats is mcp's: the bots, whose tools work on their threads.
func (h *Host) BotChats() *bots.Bots { return h.Bots }

// botStops is how long a bot's session has to stop.
const botStops = 30 * time.Second

// BotSessions is bots.Sessions over the host's agents.
type BotSessions struct{ *Host }

func (h BotSessions) Launch(thread string, s proto.LaunchSpec) error {
	name := cmp.Or(launch.Slug(s.Title), "task")
	// It has no base: the worktree starts from the project's default branch, whatever the user has checked out.
	s.Checkout = proto.Checkout{New: &proto.NewWorktree{Name: name, AutoName: true, ForAgent: true}}
	r := h.Launcher.Create(launch.Who{Owner: true, Key: "bots"}, thread, s, func(string, string) {}, func(launch.Creating) {})
	if r.Err != nil {
		return &orch.Failure{Code: orch.CodeUnavailable, Message: cmp.Or(r.Err.Message, r.Err.Code)}
	}
	if a, err := h.Registry.Get(r.AgentID); err == nil {
		a.SetLineage("", "", "agent")
	}
	return nil
}

func (h BotSessions) Send(session, id, text string) error {
	r, err := h.engine.Dispatch(orch.NewCommand(bots.SendID(id), orch.CmdMessageSend, session, orch.SendPayload{Text: text, Mode: "steer", Origin: orch.OriginUser}))
	if err != nil {
		return err
	}
	// Giving up would call a message unsent that still arrives.
	return h.engine.WaitContext(context.Background(), r.Effects)
}

func (h BotSessions) Wake(session, text string) error {
	_, err := h.engine.Dispatch(orch.NewCommand("", orch.CmdMessageSend, session, orch.SendPayload{Text: text, Mode: "queue", Origin: orch.OriginWake}))
	return err
}

func (h BotSessions) Stop(session string) error {
	_, err := h.engine.DispatchWait(orch.NewCommand("", orch.CmdSessionStop, session, nil), botStops)
	return err
}

func (h BotSessions) Status(session string) string {
	a, err := h.Registry.Get(session)
	if err != nil {
		return ""
	}
	return a.Summary().Status
}

func (h BotSessions) Ended(session string, turn int64) bots.End {
	reply, over := h.engine.Ended(session, turn)
	return bots.End{Item: reply, Over: over}
}

func (h BotSessions) Steps(session, item string) []proto.Item {
	items, err := h.engine.Store().Steps(session, item)
	if err != nil {
		log.Printf("bots: steps of session %s: %v", session, err)
	}
	return items
}
