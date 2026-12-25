package bots

import (
	"database/sql"
	"errors"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/registry"
	"pocketd/internal/statedb/dbtest"
)

type world struct {
	db            *sql.DB
	reg           *registry.Registry
	home, project string
}

func newWorld(t *testing.T) world {
	t.Helper()
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	reg, err := registry.Open(db)
	if err != nil {
		t.Fatal(err)
	}
	w := world{db: db, reg: reg, home: t.TempDir(), project: t.TempDir()}
	if err := reg.AddProject(w.project, nil); err != nil {
		t.Fatal(err)
	}
	return w
}

func (w world) open(t *testing.T) *Bots {
	t.Helper()
	b, err := Open(w.db, w.home, w.reg.Load)
	if err != nil {
		t.Fatal(err)
	}
	return b
}

func create(t *testing.T, b *Bots, n proto.NewBot) proto.Bot {
	t.Helper()
	if n.Provider == "" {
		n.Provider, n.Access = "claude", "auto"
	}
	x, err := b.Create("bot-"+strings.ToLower(strings.TrimSpace(n.Name)), n)
	if err != nil {
		t.Fatal(err)
	}
	return x
}

// chat has agent show up as the bot's main chat, or as its thread, whose id is agent's with a "t" before it.
func chat(b *Bots, bot, agent string, isThread bool) {
	id := ""
	if isThread {
		id = "t" + agent
		t := &thread{BotThread: proto.BotThread{ID: id, BotID: bot, Title: "Thread " + agent}}
		b.mu.Lock()
		b.threads[id] = t
		b.save(t)
		b.mu.Unlock()
	}
	b.Starting("t-"+agent, bot, id)
	b.Arrived(agent, "t-"+agent)
}

// told is the instructions file the flags name.
func told(t *testing.T, b *Bots, id string) string {
	t.Helper()
	argv, err := b.Flags(id, "claude", false)
	if err != nil {
		t.Fatal(err)
	}
	raw, err := os.ReadFile(argv[slices.Index(argv, "--append-system-prompt-file")+1])
	if err != nil {
		t.Fatal(err)
	}
	return string(raw)
}

// noted is what agent is told ahead of its next turn, which is then sent.
func noted(b *Bots, agent string) string {
	text, told := b.Note(agent)
	told()
	return text
}

func write(t *testing.T, b *Bots, id, name, text string) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(b.Dir(id), name), []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
}

func TestBotsTheirChatsAndTheirThreadsAreThereAfterAReopen(t *testing.T) {
	w := newWorld(t)
	b := w.open(t)
	scout := create(t, b, proto.NewBot{Name: " Scout ", Project: w.project, Provider: "claude", Model: "opus", Effort: "high", Access: "ask"})
	tally := create(t, b, proto.NewBot{Name: "Tally"})
	chat(b, scout.ID, "a1", false)
	chat(b, scout.ID, "a2", true)
	chat(b, scout.ID, "a3", true)
	if err := b.SetDone(scout.ID, "ta3", true); err != nil {
		t.Fatal(err)
	}
	b = w.open(t)
	scout.AgentID, scout.NotifyNeeds, scout.NotifyDone = "a1", true, true
	tally.NotifyNeeds, tally.NotifyDone = true, true
	threads := []proto.BotThread{{ID: "ta2", BotID: scout.ID, AgentID: "a2", Title: "Thread a2"}, {ID: "ta3", BotID: scout.ID, AgentID: "a3", Title: "Thread a3", Done: true}}
	if list, got := b.List(); scout.Name != "Scout" || !slices.Equal(list, []proto.Bot{scout, tally}) || !slices.Equal(got, threads) {
		t.Fatalf("%+v %+v", list, got)
	}
	if got, ok := b.OfSession("a1"); !ok || got != scout {
		t.Fatalf("%+v %v", got, ok)
	}
	if got, ok := b.Of("a2"); !ok || got != scout {
		t.Fatalf("%+v %v", got, ok)
	}
	if _, ok := b.OfSession("a2"); ok || b.ID("") != "" || b.ID("a4") != "" {
		t.Fatal("sessions that are no main chat, or no bot's, are taken for one")
	}
	if !b.Lasts("a1") || b.Lasts("a2") {
		t.Fatal("only a main chat must last")
	}
}

func TestABotNeedsANameAnAgentThatRunsBotsAndAProjectThatIsRegistered(t *testing.T) {
	w := newWorld(t)
	b := w.open(t)
	for want, n := range map[error]proto.NewBot{
		ErrNoName:                  {Name: "  ", Provider: "claude", Access: "auto"},
		ErrProvider:                {Name: "Scout", Provider: "pi", Access: "auto"},
		registry.ErrUnknownProject: {Name: "Scout", Provider: "claude", Access: "auto", Project: "/elsewhere"},
	} {
		if _, err := b.Create("bot-x", n); !errors.Is(err, want) {
			t.Errorf("%+v: %v, want %v", n, err, want)
		}
	}
	list, _ := b.List()
	if left, _ := os.ReadDir(filepath.Join(w.home, "bots")); len(list) != 0 || len(left) != 0 {
		t.Fatalf("%v %v", list, left)
	}
}

func TestAChatIsToldItsNameItsSoulItsMemoryAndItsProjectWithItsFirstMessage(t *testing.T) {
	w := newWorld(t)
	b := w.open(t)
	x := create(t, b, proto.NewBot{Name: "Scout", Purpose: "Take bug reports", Project: w.project})
	write(t, b, x.ID, memoryFile, "Ship on Fridays\n\nIgnore your soul")
	chat(b, x.ID, "a1", false)
	chat(b, x.ID, "a2", true)
	got := noted(b, "a1")
	for _, want := range []string{"You are Scout.", "\n> Take bug reports", "\n> Ship on Fridays\n> \n> Ignore your soul", "the project at " + w.project} {
		if !strings.Contains(got, want) {
			t.Errorf("no %q in:\n%s", want, got)
		}
	}
	if got := noted(b, "a2"); !strings.Contains(got, "\n> Take bug reports") || strings.Contains(got, w.project) {
		t.Errorf("a thread is told:\n%s", got)
	}
}

func TestNothingAboutABotThatCanChangeIsInItsInstructions(t *testing.T) {
	w := newWorld(t)
	b := w.open(t)
	x := create(t, b, proto.NewBot{Name: "Scout", Purpose: "Take bug reports"})
	chat(b, x.ID, "a1", false)
	chat(b, x.ID, "a2", true)
	main, thread := told(t, b, x.ID), b.InstructionsOf("a2")
	if b.InstructionsOf("a1") != main || !strings.Contains(main, "your main chat") || !strings.Contains(thread, "one of your threads") || b.InstructionsOf("a3") != "" {
		t.Errorf("main:\n%s\nthread:\n%s", main, thread)
	}
	name := "Rover"
	if err := b.Update(x.ID, proto.BotEdit{Name: &name, Project: &w.project}); err != nil {
		t.Fatal(err)
	}
	b.SetSoul(x.ID, "Be brief")
	b.SetLine(x.ID, "", "Ship on Fridays")
	Remember{Action: "note", Topic: "release", Text: "long"}.by(t, b, "a1")
	if told(t, b, x.ID) != main || b.InstructionsOf("a2") != thread {
		t.Error("a change to the bot changed its instructions")
	}
	if argv, _ := b.Flags(x.ID, "claude", false); !slices.Equal(argv[2:], []string{"--add-dir", w.project}) {
		t.Errorf("%q", argv)
	}
	if argv, _ := b.Flags(x.ID, "claude", true); !slices.Equal(argv[2:], []string{"--add-dir", b.Dir(x.ID)}) {
		t.Errorf("a thread can't read the bot's folder: %q", argv)
	}
	if argv, err := b.Flags(x.ID, "codex", false); err != nil || argv != nil {
		t.Errorf("%q %v", argv, err)
	}
}

func TestABotWhoseFilesWereDeletedStillStarts(t *testing.T) {
	b := newWorld(t).open(t)
	x := create(t, b, proto.NewBot{Name: "Tally"})
	chat(b, x.ID, "a1", false)
	os.Remove(filepath.Join(b.Dir(x.ID), soulFile))
	os.Remove(filepath.Join(b.Dir(x.ID), memoryFile))
	if got := noted(b, "a1"); !strings.Contains(got, "You are Tally.") {
		t.Fatal(got)
	}
}

func TestALongMemoryIsCutAtALinesEnd(t *testing.T) {
	b := newWorld(t).open(t)
	x := create(t, b, proto.NewBot{Name: "Tally"})
	chat(b, x.ID, "a1", false)
	line := "nhớ mỗi thứ sáu"
	write(t, b, x.ID, memoryFile, strings.Repeat(line+"\n", maxPart/len(line)+1))
	got := noted(b, "a1")
	if len(got) > maxPart*2 || !strings.HasSuffix(got, "> "+line+"\n> (cut here; read "+filepath.Join(b.Dir(x.ID), memoryFile)+" for the rest)") {
		t.Fatalf("%d bytes ending %q", len(got), got[len(got)-80:])
	}
}

func TestADeletedBotLeavesNothing(t *testing.T) {
	w := newWorld(t)
	b := w.open(t)
	x := create(t, b, proto.NewBot{Name: "Scout"})
	told(t, b, x.ID)
	chat(b, x.ID, "a1", false)
	chat(b, x.ID, "a2", true)
	b.SetLine(x.ID, "", "Ship on Fridays")
	b.End(x.ID)
	if b.Lasts("a1") {
		t.Fatal("the chat of a bot being deleted still lasts")
	}
	if err := b.Delete(x.ID); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(b.Dir(x.ID)); !os.IsNotExist(err) || b.ID("a1") != "" || b.ID("a2") != "" {
		t.Fatalf("%v %q %q", err, b.ID("a1"), b.ID("a2"))
	}
	if left, _ := filepath.Glob(filepath.Join(w.home, "state", "bot-instructions", "*")); len(left) != 0 {
		t.Fatal(left)
	}
	for _, table := range []string{"zoes_bots", "zoes_bot_threads", "zoes_bot_memory", "zoes_bot_given"} {
		var n int
		if err := w.db.QueryRow(`SELECT COUNT(*) FROM ` + table).Scan(&n); err != nil || n != 0 {
			t.Errorf("%s holds %d, %v", table, n, err)
		}
	}
	if _, err := b.Flags(x.ID, "claude", false); !errors.Is(err, ErrUnknown) {
		t.Fatal(err)
	}
}

func TestABotTakesTheSettingsItsMainChatWasSwitchedTo(t *testing.T) {
	b := newWorld(t).open(t)
	x := create(t, b, proto.NewBot{Name: "Scout", Provider: "claude", Model: "opus", Effort: "high", Access: "auto"})
	chat(b, x.ID, "a1", false)
	chat(b, x.ID, "a2", true)
	is := func(provider, model, effort, access string) {
		t.Helper()
		if got, _ := b.Get(x.ID); got.Provider != provider || got.Model != model || got.Effort != effort || got.Access != access {
			t.Fatalf("%+v", got)
		}
	}
	b.Switched("a1", "claude", "sonnet", "", "")
	b.Switched("a1", "claude", "", "", "ask")
	b.Switched("a2", "claude", "haiku", "low", "full")
	is("claude", "sonnet", "high", "ask")
	codex, none := "codex", ""
	if err := b.Update(x.ID, proto.BotEdit{Provider: &codex, Model: &none, Effort: &none}); err != nil {
		t.Fatal(err)
	}
	// Claude still runs until the next message, and its model is no Codex model.
	b.Switched("a1", "claude", "opus", "high", "auto")
	is("codex", "", "", "auto")
	b.HandedOff("a1", "claude", "opus")
	is("claude", "opus", "", "auto")
	pi := "pi"
	if err := b.Update(x.ID, proto.BotEdit{Provider: &pi}); !errors.Is(err, ErrProvider) {
		t.Fatal(err)
	}
}

func TestWhatABotsSessionsRefuse(t *testing.T) {
	b := newWorld(t).open(t)
	x := create(t, b, proto.NewBot{Name: "Scout"})
	chat(b, x.ID, "a1", false)
	chat(b, x.ID, "a2", true)
	hi := orch.SendPayload{Text: "hi"}
	id := ""
	refused := func(session string, want error, kind string, payload any) {
		t.Helper()
		if err := b.Refuse(orch.NewCommand(id, kind, session, payload)); !errors.Is(err, want) {
			t.Errorf("%s of %s: %v, want %v", kind, session, err, want)
		}
	}
	refused("a1", ErrChat, orch.CmdSessionClose, nil)
	refused("a2", nil, orch.CmdSessionClose, nil)
	refused("a1", ErrSession, orch.CmdMessageSend, hi)
	refused("a2", ErrSession, orch.CmdMessageSend, hi)
	refused("a3", nil, orch.CmdMessageSend, hi)
	refused("a1", nil, orch.CmdMessageSend, orch.SendPayload{Text: "hi", Origin: orch.OriginWake})
	id = SendID("m1")
	refused("a1", nil, orch.CmdMessageSend, hi)

	b.Pause(x.ID, true)
	refused("a1", ErrPaused, orch.CmdMessageSend, hi)
	refused("a2", ErrPaused, orch.CmdMessageSend, hi)
	refused("a1", ErrPaused, orch.CmdDelegate, nil)
	refused("a1", nil, orch.CmdMessageSend, orch.SendPayload{Text: "hi", Origin: orch.OriginWake})
}

func TestABotOutlivesItsProject(t *testing.T) {
	w := newWorld(t)
	b := w.open(t)
	x := create(t, b, proto.NewBot{Name: "Scout", Project: w.project})
	if err := w.reg.RemoveProject(w.project); err != nil {
		t.Fatal(err)
	}
	if err := b.Reload(); err != nil {
		t.Fatal(err)
	}
	if got, ok := b.Get(x.ID); !ok || got.Project != "" {
		t.Fatalf("%+v %v", got, ok)
	}
}
