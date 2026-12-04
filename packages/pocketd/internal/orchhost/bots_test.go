package orchhost

import (
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"pocketd/internal/agent"
	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/hub"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/statedb"
)

type botsFixture struct {
	h                *Host
	pm, qa, seo      botstore.Bot
	group            botstore.Group
	pmRun, qaRun, wk botstore.Run
	raised           [][2]string
}

// A PM and a QA share a group; SEO is in none. The PM's chat (agent-pm) is the root, QA runs a job the PM handed it
// (agent-qa), and the PM has a worker (agent-w). A session "ghost" is a bot with no run, "solo" is no bot.
func newBotsFixture(t *testing.T) *botsFixture {
	t.Helper()
	home := t.TempDir()
	db, err := statedb.Open(home)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { db.Close() })
	s := botstore.Open(db, filepath.Join(home, "state"), func(string) error { return nil })
	f := &botsFixture{}
	mk := func(name, key string) botstore.Bot {
		b, err := s.CreateBot(botstore.Bot{Name: name, TemplateKey: key, Access: "full"}, []byte("soul"), nil, 1)
		if err != nil {
			t.Fatal(err)
		}
		return b
	}
	f.pm, f.qa, f.seo = mk("PM", "pm"), mk("QA", "qa"), mk("SEO", "")
	if f.group, err = s.CreateGroup(botstore.Group{Name: "Software house", Folder: "teams/grp-test", GitHubIdentity: botstore.IdentityApp}, []string{f.pm.ID, f.qa.ID}, 1); err != nil {
		t.Fatal(err)
	}
	run := func(spec botstore.RunSpec, agentID string) botstore.Run {
		r, err := s.NewRun(spec, "sid-"+agentID, 1)
		if err != nil {
			t.Fatal(err)
		}
		if err := s.Bind(r.ID, "t-"+agentID, agentID); err != nil {
			t.Fatal(err)
		}
		r.Agent = agentID
		return r
	}
	f.pmRun = run(botstore.RunSpec{BotID: f.pm.ID, Kind: botstore.KindChat, Access: "full", Approver: botstore.Owner}, "agent-pm")
	f.qaRun = run(botstore.RunSpec{BotID: f.qa.ID, Kind: botstore.KindDelegated, Parent: f.pmRun.ID, Group: f.group.ID}, "agent-qa")
	f.wk = run(botstore.RunSpec{BotID: f.pm.ID, Kind: botstore.KindWorker, Parent: f.pmRun.ID}, "agent-w")
	reg := agent.NewRegistry(hub.New())
	reg.Add("ghost", "/r", "claude", nil).SetBot(&proto.Bot{Role: "pm", Name: "PM"})
	reg.Add("solo", "/r", "claude", nil)
	f.h = &Host{Registry: reg, Bots: s, NeedsYou: func(agentID, text string) { f.raised = append(f.raised, [2]string{agentID, text}) }}
	return f
}

// A member's name, in any case, resolves to its bot through the group the two share; the root is the PM's chat.
func TestAMemberNameResolvesToItsBotThroughTheSharedGroup(t *testing.T) {
	f := newBotsFixture(t)
	hop := f.h.Hop("agent-pm", "qa")
	if hop.Err != nil || hop.Caller == nil || hop.Caller.ID != f.pmRun.ID || hop.Target != f.qa.ID || hop.Group != f.group.ID || hop.Root != "agent-pm" {
		t.Fatalf("hop = %+v, err %v", hop, hop.Err)
	}
	for _, name := range []string{"", "dev"} {
		if w := f.h.Hop("agent-pm", name); w.Err != nil || w.Target != "" || w.Caller == nil {
			t.Errorf("worker start %q: %+v", name, w)
		}
	}
}

// Each refusal carries bot names and the chain root, and HopRefused raises it there for the owner.
func TestARefusedHopNamesTheBotsAndIsRaisedOnTheRoot(t *testing.T) {
	f := newBotsFixture(t)
	for _, c := range []struct {
		session, name, code, from, to string
	}{
		{"agent-pm", "SEO", botstore.CodeNotAMember, "PM", "SEO"},
		{"agent-qa", "PM", botstore.CodeChainLoop, "QA", "PM"},
		{"agent-w", "QA", botstore.CodeChainTooDeep, "PM", "QA"},
		{"agent-w", "", botstore.CodeChainTooDeep, "PM", ""},
	} {
		hop := f.h.Hop(c.session, c.name)
		if hop.Err == nil || hop.Err.Code != c.code || hop.Err.From != c.from || hop.Err.To != c.to || hop.Root != "agent-pm" {
			t.Errorf("%s -> %q: %+v, err %+v", c.session, c.name, hop, hop.Err)
			continue
		}
		f.h.HopRefused(hop)
	}
	if len(f.raised) != 4 || f.raised[1][0] != "agent-pm" || !strings.Contains(f.raised[1][1], "QA could not hand work to PM") {
		t.Fatalf("raised %v", f.raised)
	}
}

// A session with no run names no bot; with no name it gets no hop at all.
func TestASessionWithNoRunNamesNoBot(t *testing.T) {
	f := newBotsFixture(t)
	if hop := f.h.Hop("solo", "QA"); hop.Caller != nil || hop.Err == nil || hop.Err.Code != botstore.CodeNotAMember {
		t.Fatalf("solo naming QA: %+v", hop)
	}
	if hop := f.h.Hop("solo", ""); !reflect.DeepEqual(hop, orch.Hop{}) {
		t.Fatalf("solo starting a child: %+v", hop)
	}
	f.h.HopRefused(f.h.Hop("solo", "QA"))
	if len(f.raised) != 0 {
		t.Fatalf("a refusal with no chain raised %v", f.raised)
	}
}

// A hand-off launches a new delegated run of the member under the caller's run; no member launches a worker of it.
func TestAHandOffLaunchesANewRunOfTheMemberOrAWorker(t *testing.T) {
	f := newBotsFixture(t)
	b, err := f.h.bot(orch.LaunchPayload{Agent: "claude", Parent: "agent-pm", Bot: "QA", BotID: f.qa.ID})
	if want := (&bots.Bot{ID: f.qa.ID, Kind: botstore.KindDelegated, Parent: f.pmRun.ID, Group: f.group.ID}); err != nil || !reflect.DeepEqual(b, want) {
		t.Fatalf("member: %+v, %v; want %+v", b, err, want)
	}
	b, err = f.h.bot(orch.LaunchPayload{Agent: "claude", Parent: "agent-pm"})
	if want := (&bots.Bot{ID: f.pm.ID, Kind: botstore.KindWorker, Parent: f.pmRun.ID, Group: f.pmRun.Group}); err != nil || !reflect.DeepEqual(b, want) {
		t.Fatalf("worker: %+v, %v; want %+v", b, err, want)
	}
}

// A launch under a bot always runs as one: a bot with no run, a member no longer shared, and a 0.1.81 role launch
// all launch nothing; a session that is no bot still starts a plain child.
func TestALaunchUnderABotNeverRunsAsNoBot(t *testing.T) {
	f := newBotsFixture(t)
	for _, c := range []struct {
		name string
		p    orch.LaunchPayload
		code string
	}{
		{"a bot with no run", orch.LaunchPayload{Agent: "claude", Parent: "ghost"}, orch.CodeForbidden},
		{"a member not shared", orch.LaunchPayload{Agent: "claude", Parent: "agent-pm", BotID: f.seo.ID}, botstore.CodeNotAMember},
		{"a queued 0.1.81 role", orch.LaunchPayload{Agent: "claude", Parent: "solo", Bot: "qa"}, orch.CodeInvalid},
	} {
		if b, err := f.h.bot(c.p); b != nil || orch.AsFailure(err) == nil || orch.AsFailure(err).Code != c.code {
			t.Errorf("%s: %+v, %v, want %s", c.name, b, err, c.code)
		}
	}
	if b, err := f.h.bot(orch.LaunchPayload{Agent: "claude", Parent: "solo"}); b != nil || err != nil {
		t.Errorf("a plain child: %+v, %v", b, err)
	}
}
