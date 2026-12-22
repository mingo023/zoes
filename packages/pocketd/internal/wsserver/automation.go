package wsserver

import (
	"context"
	"database/sql"
	"errors"
	"os"
	"slices"

	"pocketd/internal/automation"
	"pocketd/internal/botstore"
	"pocketd/internal/mcp"
	"pocketd/internal/peer"
	"pocketd/internal/proto"
	"pocketd/internal/registry"
)

// automations keeps the owner's desktop current: a snapshot on hello and after every change.
// A client without the cap, like an older pocketd, gets Malformed message.
func (c *conn) automations(caps []string) {
	if c.s.Automations == nil || !c.who.Has(peer.Own) || !slices.Contains(caps, proto.CapAutomations) {
		return
	}
	if c.stopAutomations != nil {
		c.pushAutomations()
		return
	}
	ctx, cancel := context.WithCancel(c.ctx)
	c.stopAutomations = cancel
	go c.feedAutomations(ctx)
}

func (c *conn) feedAutomations(ctx context.Context) {
	for {
		changed := c.s.Automations.Changed()
		c.pushAutomations()
		select {
		case <-ctx.Done():
			return
		case <-changed:
		}
	}
}

// pushAutomations waits for a verb in flight, so its ack comes first.
func (c *conn) pushAutomations() {
	c.automationMu.Lock()
	defer c.automationMu.Unlock()
	autos, runs := c.s.Automations.Snapshot()
	// Only a client that knows bot tasks expects an automation in no folder.
	if slices.Contains(c.caps, proto.CapBotTasksV2) {
		autos = append(autos, c.s.starterWakes()...)
	}
	for i := range autos {
		autos[i].WebhookURL = mcp.WebhookURL(autos[i])
	}
	c.send(proto.NewAutomations(autos, runs))
}

func (c *conn) automation(m proto.ClientMessage) error {
	if c.s.Automations == nil || !slices.Contains(c.caps, proto.CapAutomations) {
		return proto.ErrMalformed
	}
	c.automationMu.Lock()
	defer c.automationMu.Unlock()
	if err := c.automate(m); err != nil {
		c.send(automationError(m.ID, err))
		return nil
	}
	c.send(proto.NewAck(m.ID))
	return nil
}

func (c *conn) automate(m proto.ClientMessage) error {
	store, now := c.s.Automations, c.s.Scheduler.Now()
	switch m.Type {
	case "automation.save":
		if err := c.usableFolder(m.Automation.Folder); err != nil {
			return err
		}
		a := *m.Automation
		// The desktop's form doesn't carry what an agent or a bot set, so an edit keeps it and a new one has none, but
		// for the bot a new one is a wake of.
		old, _ := store.Automation(a.ID)
		bot := old.BotID
		if old.ID == "" && a.BotID != "" {
			if c.s.Bots == nil {
				return errUnknownBot
			}
			if _, err := c.s.Bots.Bot(a.BotID); errors.Is(err, botstore.ErrUnknown) {
				return errUnknownBot
			} else if err != nil {
				return err
			}
			bot = a.BotID
		}
		a.CreatedBy, a.Bound, a.Webhook, a.WebhookSecret, a.WebhookToken = old.CreatedBy, old.Bound, old.Webhook, old.WebhookSecret, old.WebhookToken
		a.BotID, a.CreatedByBot, a.EnabledBy, a.EnabledAt = bot, old.CreatedByBot, old.EnabledBy, old.EnabledAt
		if old.ID == "" && a.Schedule.Kind == "webhook" {
			a.Webhook = true
		}
		if wake, ok := c.s.starterWake(a.ID); ok {
			// Choosing a project never turns it on.
			a.BotID, a.Enabled = wake.BotID, false
			return store.Add(a, func(tx *sql.Tx) error { return botstore.TakeStarter(tx, wake.BotID) })
		}
		// Every client of this host is the owner's, so a save that turns it on is the owner turning it on.
		if a.Enabled && !old.Enabled {
			a.EnabledBy, a.EnabledAt = botstore.Owner, now.UnixMilli()
		}
		_, err := store.Save(a, now)
		return err
	case "automation.enable":
		if _, ok := c.s.starterWake(m.AutomationID); ok {
			if m.Enabled {
				return errNoProject
			}
			return nil
		}
		return store.Enable(m.AutomationID, m.Enabled, botstore.Owner, now)
	case "automation.delete":
		if wake, ok := c.s.starterWake(m.AutomationID); ok {
			err := c.s.Bots.SetStarter(wake.BotID, "")
			store.Touch()
			return err
		}
		return store.Delete(m.AutomationID)
	}
	if _, ok := c.s.starterWake(m.AutomationID); ok {
		return errNoProject
	}
	_, err := c.s.Scheduler.RunNow(m.AutomationID)
	return err
}

var (
	errUnknownProject = registry.ErrUnknownProject
	errFolderUnusable = errors.New("This folder can't be opened")
	errUnknownBot     = errors.New("That bot isn't on this Mac anymore")
)

func (c *conn) usableFolder(folder string) error {
	if !slices.ContainsFunc(c.s.Projects(), func(p proto.Project) bool { return p.Path == folder }) {
		return errUnknownProject
	}
	if st, err := os.Stat(folder); err != nil || !st.IsDir() {
		return errFolderUnusable
	}
	return nil
}

func automationError(id string, err error) proto.Error {
	switch {
	case errors.Is(err, automation.ErrInvalid), errors.Is(err, errFolderUnusable), errors.Is(err, errUnknownBot), errors.Is(err, errNoProject):
		return proto.NewCodedError(id, proto.CodeInvalidAutomation, err.Error(), "")
	case errors.Is(err, automation.ErrUnknown):
		return proto.NewCodedError(id, proto.CodeUnknownAutomation, err.Error(), "")
	case errors.Is(err, errUnknownProject):
		return proto.NewCodedError(id, proto.CodeUnknownProject, err.Error(), "")
	case errors.Is(err, automation.ErrBusy):
		return proto.NewCodedError(id, proto.CodeAutomationBusy, err.Error(), "")
	}
	return proto.NewError(id, err.Error())
}
