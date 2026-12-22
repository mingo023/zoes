package orchhost

import (
	"context"
	"encoding/json"
	"errors"
	"log"
	"strings"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/bottask"
	"pocketd/internal/botwake"
	"pocketd/internal/github"
	"pocketd/internal/hosts"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

var _ bottask.Host = (*Host)(nil)

var errNoBots = &orch.Failure{Code: orch.CodeUnavailable, Message: "This host runs no bots"}

// StartSession is bottask.Host. The bot works from its own folder, as its Home chat does, and leaves a repo to workers.
func (h *Host) StartSession(_ context.Context, s bottask.Start) (string, error) {
	if h.Launcher == nil || h.Bots == nil {
		return "", errNoBots
	}
	if id := h.Bots.TaskSession(s.Key); id != "" && h.liveChat(id) != nil {
		return id, nil
	}
	folder := h.Launcher.BotFolder(s.Bot)
	spec := proto.LaunchSpec{Project: folder, Checkout: proto.Checkout{Worktree: folder}, Provider: s.Bot.Harness(), Access: s.Bot.Access, Prompt: s.Prompt, Chat: true,
		Bot: &bots.Bot{Role: s.Bot.TemplateKey, ID: s.Bot.ID, Name: s.Bot.Name, Kind: botstore.KindTask, Approver: botstore.Owner, Automation: s.Key}}
	if s.ReviewOf != "" {
		spec.Provider, spec.Project, spec.Access, spec.Bot.Kind = s.Agent, s.Project, "ask", botstore.KindReview
		spec.Checkout = proto.Checkout{New: &proto.NewWorktree{Name: "review-" + strings.TrimPrefix(s.Key, "br_"), Base: s.ReviewOf, ForAgent: true}}
	}
	r := h.homeStarter(s.Key)(spec)
	if r.Err != nil {
		return "", &orch.Failure{Code: orch.CodeUnavailable, Message: r.Err.Message}
	}
	return r.AgentID, nil
}

// Home is bottask.Host.
func (h *Host) Home(botID string) (string, error) {
	if h.Launcher == nil || h.Bots == nil {
		return "", errNoBots
	}
	home, err := h.Launcher.Home(botID, "", h.homeStarter("task:"+botID))
	if err == nil && home.AgentID == "" {
		err = errors.New("The bot's chat is still starting")
	}
	return home.AgentID, err
}

// SessionOpen is bottask.Host.
func (h *Host) SessionOpen(session string) bool {
	if hosts.Tagged(session) {
		return h.open(session)
	}
	return h.liveChat(session) != nil
}

// CloseSession is bottask.Host.
func (h *Host) CloseSession(session string) {
	if _, err := h.engine.Dispatch(orch.NewCommand("", orch.CmdSessionClose, session, nil)); err != nil {
		log.Printf("orchhost: closing %s: %v", session, err)
	}
}

// ProjectList is bottask.Host.
func (h *Host) ProjectList() []bottask.Project {
	f := h.Projects.Load()
	var ps []bottask.Project
	for _, p := range f.Projects {
		ps = append(ps, bottask.Project{ID: f.Repos[p].ID, Name: f.Name(p), Path: p})
	}
	return ps
}

// PRFiles is bottask.Host.
func (h *Host) PRFiles(ctx context.Context, project string, ref proto.PRRef) ([]proto.ProofFile, error) {
	if h.ReadPRFiles == nil {
		return nil, errors.New("GitHub is off")
	}
	return h.ReadPRFiles(ctx, project, ref)
}

// Prove is bottask.Host.
func (h *Host) Prove(ctx context.Context, b botstore.Bot, tree, branch string) (proto.BotProof, error) {
	p, err := h.prove(ctx, b, tree, branch, proto.PRRef{})
	if p.Problem != string(github.NoPR) || err != nil {
		return p, err
	}
	// GitHub has no open one; the branch's last may be merged.
	if pr := h.PR(ctx, tree); pr != nil && pr.State == "MERGED" {
		p.PR = &proto.ProofPR{PRRef: github.Ref(pr.URL, pr.Number), Title: pr.Title, URL: pr.URL, Base: pr.Base, Head: branch}
		p.Merged = true
	}
	return p, nil
}

// Merge is bottask.Host.
func (h *Host) Merge(ctx context.Context, tree string, ref proto.PRRef, commit string) error {
	if h.MergePR == nil {
		return errors.New("GitHub is off")
	}
	return h.MergePR(ctx, tree, ref, commit)
}

// WakeForTask queues text as a turn for task in bot botID's Home chat, as WakeBot does for the bot itself.
func (h *Host) WakeForTask(botID, task, key, text string) (botwake.Sent, error) {
	home, err := h.Home(botID)
	if err != nil {
		return botwake.Sent{}, err
	}
	var after int64
	if a, err := h.Registry.Get(home); err == nil {
		_, after = a.Timeline.State()
	}
	r, err := h.engine.Dispatch(orch.NewCommand("bt_wake_"+key+"_"+home, orch.CmdMessageSend, home,
		orch.SendPayload{Text: text, Mode: "queue", Origin: orch.OriginTask, Refs: []string{task}}))
	if err != nil {
		return botwake.Sent{}, err
	}
	var queued struct{ EntryID string }
	json.Unmarshal(r.Result, &queued)
	return botwake.Sent{Agent: home, After: after, Entry: queued.EntryID}, nil
}

// front is what a turn of a bot's session a starts with that its bot hasn't heard: "" for none.
func (h *Host) front(session string, p orch.TurnPayload) string {
	if h.Front == nil || p.Origin != "" && p.Origin != orch.OriginUser && p.Origin != orch.OriginTask {
		return ""
	}
	return h.Front(session)
}
