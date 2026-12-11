package wsserver

import (
	"context"
	"errors"
	"slices"
	"time"

	"pocketd/internal/boat"
	"pocketd/internal/hosts"
	"pocketd/internal/peer"
	"pocketd/internal/proto"
)

// Boat is the Boat account whose machines the hosts include.
type Boat struct {
	Store *boat.Store
	API   string
}

// Client is the account's client, or nil while no key is saved.
func (b *Boat) Client() *boat.Client {
	key := b.Store.Key()
	if key == "" {
		return nil
	}
	return boat.New(b.API, key)
}

// boatWithin bounds a verb's calls to Boat; a create waits for the sandbox only, not for its install.
const boatWithin = 2 * time.Minute

// boatVerb serves boat.v1 to the owner; each verb calls Boat, so it answers off the conn's reader.
func (c *conn) boatVerb(m proto.ClientMessage) error {
	if c.s.Boat == nil || c.s.Hosts == nil || !c.who.Has(peer.Own) || !slices.Contains(c.caps, proto.CapBoat) {
		return proto.ErrMalformed
	}
	go func() {
		ctx, cancel := context.WithTimeout(c.ctx, boatWithin)
		defer cancel()
		c.send(c.boatAnswer(ctx, m))
	}()
	return nil
}

func (c *conn) boatAnswer(ctx context.Context, m proto.ClientMessage) any {
	b, hs := c.s.Boat, c.s.Hosts
	switch m.Type {
	case "boat.connect":
		if _, err := boat.New(b.API, m.Key).Account(ctx); err != nil {
			return boatError(m.ID, err)
		}
		if err := b.Store.SetKey(m.Key); err != nil {
			return proto.NewError(m.ID, err.Error())
		}
		// Boat hosts that failed for want of an account try again with this one.
		for _, e := range hs.List() {
			if e.Boat != "" {
				hs.Retry(e.ID)
			}
		}
		return b.account(ctx, m.ID)
	case "boat.disconnect":
		if err := b.Store.SetKey(""); err != nil {
			return proto.NewError(m.ID, err.Error())
		}
		return proto.NewBoatAccount(m.ID, false, "", nil)
	case "boat.create":
		e, err := hs.CreateBoat(ctx, m.Name, m.Size, func(id string) func(hosts.Progress) { return hs.progress(id, false) })
		if err != nil {
			return boatError(m.ID, err)
		}
		return proto.NewHostUpdate(m.ID, wireHost(e))
	case "host.wake":
		return ackOr(m.ID, hs.Wake(m.HostID))
	case "host.sleep":
		return ackOr(m.ID, hs.Sleep(ctx, m.HostID))
	}
	return b.account(ctx, m.ID)
}

// account reads the plan and wallet; a connected account Boat can't answer for still shows connected.
func (b *Boat) account(ctx context.Context, id string) proto.BoatAccount {
	c := b.Client()
	if c == nil {
		return proto.NewBoatAccount(id, false, "", nil)
	}
	a, err := c.Account(ctx)
	if err != nil {
		return proto.NewBoatAccount(id, true, "", nil)
	}
	return proto.NewBoatAccount(id, true, a.Plan, &a.Wallet.Balance)
}

func ackOr(id string, err error) any {
	if err != nil {
		return boatError(id, err)
	}
	return proto.NewAck(id)
}

func boatError(id string, err error) proto.Error {
	switch {
	case errors.Is(err, hosts.ErrNoBoat):
		return proto.NewErrorCode(id, proto.CodeNoBoat, err.Error())
	case errors.Is(err, hosts.ErrUnknown):
		return proto.NewErrorCode(id, proto.CodeUnknownHost, err.Error())
	case errors.Is(err, hosts.ErrNotBoat):
		return proto.NewErrorCode(id, proto.CodeInvalidHost, err.Error())
	case boat.Unauthorized(err):
		return proto.NewErrorCode(id, proto.CodeBoatKey, "Boat didn't accept that key")
	}
	return proto.NewError(id, err.Error())
}
