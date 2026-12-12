package wsserver

import (
	"errors"
	"slices"
	"strings"

	"pocketd/internal/launch"
	"pocketd/internal/orch"
	"pocketd/internal/peer"
	"pocketd/internal/proto"
)

func (c *conn) moveHello() {
	if c.s.Moves == nil || !c.who.Has(peer.Own) || !slices.Contains(c.caps, proto.CapSessionMove) {
		return
	}
	if c.stopMoves == nil {
		feed, stop := c.s.Moves.Subscribe()
		c.stopMoves = stop
		go c.forward(feed)
	}
	c.send(c.s.Moves.List())
}
func (c *conn) moveVerb(m proto.ClientMessage) error {
	if c.s.Moves == nil || !c.who.Has(peer.Own) || !slices.Contains(c.caps, proto.CapSessionMove) {
		return proto.ErrMalformed
	}
	var err error
	switch m.Type {
	case "session.move.list":
		c.send(c.s.Moves.List())
		return nil
	case "session.move":
		err = c.s.Moves.Start(c.ctx, m.RequestID, m.AgentID, m.HostID, c.ownerID(), c.ownerID(), m.StartNow)
	case "session.move.delete":
		err = c.s.Moves.Delete(c.ctx, m.RequestID, m.Force)
	default:
		err = c.s.Moves.Change(m.RequestID, strings.TrimPrefix(m.Type, "session.move."))
	}
	if err != nil {
		return err
	}
	c.send(proto.NewAck(m.ID))
	return nil
}
func (c *conn) movePrompt(m proto.ClientMessage) (bool, error) {
	if c.s.Moves == nil || m.Type != "agent.prompt" {
		return false, nil
	}
	if m.ID == "" {
		return true, errors.New("A message needs an id")
	}
	held, err := c.s.Moves.Hold(m.AgentID, c.clientID+":"+m.ID, m.Text)
	if held && err == nil {
		c.send(proto.NewAck(m.ID))
		if slices.Contains(c.caps, proto.CapDelivery) {
			c.send(proto.NewAgentDelivery(m.ID, m.AgentID, proto.DeliveryQueued, ""))
		}
	}
	return held, err
}

func (s *Server) MoveOutcome(r orch.Receipt) launch.Result { return s.outcome(r) }
