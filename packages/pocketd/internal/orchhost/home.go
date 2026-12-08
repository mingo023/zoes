package orchhost

import (
	"cmp"
	"context"
	"encoding/json"
	"errors"
	"log"
	"time"

	"pocketd/internal/botwake"
	"pocketd/internal/launch"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// homePoll is how often an ending Home chat is looked at until its turn is over.
const homePoll = 100 * time.Millisecond

// handoff finds the Home chat a hand-off goes to, opening one when the bot has none live. It sends nothing:
// delegation.started sends the hand-off's turn, which waits in the queue while the Home is in a turn.
func (h *Host) handoff(e orch.Effect) (map[string]any, error) {
	var p orch.HandoffPayload
	json.Unmarshal(e.Payload, &p)
	if h.Launcher == nil || h.Bots == nil {
		return nil, &orch.Failure{Code: orch.CodeUnavailable, Message: "This host runs no bots"}
	}
	home, err := h.Launcher.Home(p.BotID, p.Group, h.homeStarter(cmp.Or(p.TaskID, "handoff")))
	if err != nil {
		return nil, &orch.Failure{Code: orch.CodeUnavailable, Message: err.Error()}
	}
	if home.AgentID == "" {
		return nil, &orch.Failure{Code: orch.CodeUnavailable, Message: "The bot's chat is still starting; hand it again in a moment"}
	}
	return map[string]any{"childId": home.AgentID}, nil
}

// homeStarter starts a Home chat as the orchestrator does its launches, under key.
func (h *Host) homeStarter(key string) func(proto.LaunchSpec) launch.Result {
	if h.startHome != nil {
		return h.startHome
	}
	return func(spec proto.LaunchSpec) launch.Result {
		return h.Launcher.Create(launch.Who{Owner: true, Key: "orch"}, key, spec, func(string, string) {}, func(launch.Creating) {})
	}
}

// EndHome ends bot botID's Home chat once its current turn is over and opens the next one at once, so the bot
// always has one. It returns at once: the bot asks for it from that very turn. What the old chat still has queued,
// hand-offs included, moves to the new one.
func (h *Host) EndHome(ctx context.Context, botID string) error {
	if h.Launcher == nil || h.Bots == nil {
		return errors.New("this host runs no bots")
	}
	b, err := h.Bots.Bot(botID)
	if err != nil {
		return err
	}
	old := ""
	for _, s := range h.Registry.List() {
		if b.Terminal != "" && s.TerminalID == b.Terminal {
			old = s.ID
		}
	}
	go h.renewHome(context.WithoutCancel(ctx), botID, old)
	return nil
}

// renewHome waits out old's turn, opens the bot's next Home chat, moves old's queue there and closes old.
func (h *Host) renewHome(ctx context.Context, botID, old string) {
	h.waitIdle(ctx, old)
	home, err := h.Launcher.Renew(botID, "", h.homeStarter("home:"+botID))
	if err != nil {
		log.Printf("orchhost: new Home chat of %s: %v", botID, err)
		return
	}
	if old == "" {
		return
	}
	for h.engine != nil && home.AgentID != "" {
		_, err := h.engine.Dispatch(orch.NewCommand("", orch.CmdHomeMove, old, orch.TaskPayload{ChildID: home.AgentID}))
		if f := orch.AsFailure(err); f == nil || f.Code != orch.CodeConflict {
			if err != nil {
				log.Printf("orchhost: moving the queue of %s: %v", old, err)
			}
			break
		}
		// A queued message is on its way to the old chat: let its turn run, then move the rest.
		time.Sleep(homePoll)
		h.waitIdle(ctx, old)
	}
	h.waitIdle(ctx, old)
	a, err := h.Registry.Get(old)
	if err != nil {
		return
	}
	if d := a.Driver(); d != nil {
		d.Close()
	}
	if h.CloseTerminal != nil {
		h.CloseTerminal(a.Summary().TerminalID)
	}
}

// waitIdle returns once session id is in no turn, or is gone, or ctx ends.
func (h *Host) waitIdle(ctx context.Context, id string) {
	busy := h.homeBusy
	if busy == nil {
		busy = func(id string) bool {
			a, err := h.Registry.Get(id)
			if err != nil {
				return false
			}
			s := a.Summary().Status
			return s == "working" || s == "needsYou"
		}
	}
	for id != "" && busy(id) {
		select {
		case <-ctx.Done():
			return
		case <-time.After(homePoll):
		}
	}
}

// handoffFrom is the name of the bot that sent the hand-off turn p starts: the bot its task's parent session runs as.
// "" for any other turn, and for a hand-off from a session that is no bot.
func (h *Host) handoffFrom(p orch.TurnPayload) string {
	if p.Origin != orch.OriginHandoff || len(p.Refs) == 0 || h.engine == nil || h.Bots == nil {
		return ""
	}
	ts, err := h.engine.Store().Delegations(`task_id = ?`, p.Refs[0])
	if err != nil || len(ts) == 0 {
		return ""
	}
	run, err := h.Bots.RunOfAgent(ts[0].ParentID)
	if err != nil {
		return ""
	}
	return h.botName(run.BotID)
}

// WakeBot queues text as a wake turn in bot botID's Home chat, opening one when it has none, and says where the turn
// went. The same key sent to the same chat again is not sent twice.
func (h *Host) WakeBot(botID, key, text string) (botwake.Sent, error) {
	if h.Launcher == nil || h.Bots == nil || h.engine == nil {
		return botwake.Sent{}, errors.New("this host runs no bots")
	}
	home, err := h.Launcher.Home(botID, "", h.homeStarter("wake:"+botID))
	if err != nil {
		return botwake.Sent{}, err
	}
	if home.AgentID == "" {
		return botwake.Sent{}, errors.New("the bot's chat is still starting")
	}
	var after int64
	if a, err := h.Registry.Get(home.AgentID); err == nil {
		_, after = a.Timeline.State()
	}
	r, err := h.engine.Dispatch(orch.NewCommand("wake_"+key+"_"+home.AgentID, orch.CmdMessageSend, home.AgentID,
		orch.SendPayload{Text: text, Mode: "queue", Origin: orch.OriginTicket}))
	if err != nil {
		return botwake.Sent{}, err
	}
	var queued struct{ EntryID string }
	json.Unmarshal(r.Result, &queued)
	return botwake.Sent{Agent: home.AgentID, After: after, Entry: queued.EntryID}, nil
}
