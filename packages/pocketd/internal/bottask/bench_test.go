package bottask

import (
	"cmp"
	"context"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/gitview"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/statedb/dbtest"
)

// bench is a pocketd with one bot, Mira, and one project: the real stores and engine, and agents the test plays.
type bench struct {
	t       *testing.T
	tasks   *Tasks
	store   *orch.Store
	bots    *botstore.Store
	engine  *orch.Engine
	sink    *orch.Sink
	bot     botstore.Bot
	project string
	timing  Timing
	stop    context.CancelFunc
	at      atomic.Pointer[Tasks] // what the hooks reach

	mu       sync.Mutex
	n        int
	sessions map[string]*played
	prompts  []prompt
	failing  int                  // how many of the next sessions fail to start
	deaf     int                  // how many of the next sessions start and never take their prompt
	home     string               // the bot's Home chat
	homeless bool                 // no Home chat comes up
	worker   string               // the agent its workers run on, "" for claude
	early    func(session string) // what a session does before StartSession returns
	pr       atomic.Pointer[proto.PR]
	proof    proto.BotProof
	prFiles  []proto.ProofFile
	merged   []string
	merging  func() error // what happens while GitHub merges
	pushes   []string
}

type played struct {
	proto.AgentSummary
	seq int64
}

// prompt is one a session took.
type prompt struct {
	session, text, origin string
	refs                  []string
}

func newBench(t *testing.T, set func(*bench)) *bench {
	t.Helper()
	root := t.TempDir()
	db := dbtest.Open(t, filepath.Join(root, "pocketd.db"))
	store, err := orch.Open(root)
	if err != nil {
		t.Fatal(err)
	}
	b := &bench{t: t, store: store, bots: botstore.Open(db, filepath.Join(root, "state"), nil), sessions: map[string]*played{}, project: filepath.Join(root, "store"),
		timing: Timing{Sweep: time.Hour, Lost: time.Minute, Comments: 30 * time.Millisecond, StartRetry: 50 * time.Millisecond}}
	if err := os.Mkdir(b.project, 0o700); err != nil {
		t.Fatal(err)
	}
	git(t, b.project, "init", "-b", "main")
	commit(t, b.project, "src/cart.ts", "one\ntwo\nthree\n", "Start")
	if _, err := db.Exec(`INSERT INTO projects (id, path, position) VALUES ('p1', ?, 0)`, b.project); err != nil {
		t.Fatal(err)
	}
	if b.bot, err = b.bots.CreateBot(botstore.Bot{Name: "Mira", Access: "full", NewWork: botstore.NewWorkNow, Project: "p1", Projects: []string{"p1"}}, nil, nil, 1); err != nil {
		t.Fatal(err)
	}
	b.engine = orch.NewEngine(store, b)
	b.engine.Agent = func(string) orch.AgentInfo {
		return orch.AgentInfo{Known: true, Access: []string{"ask", "edits", "auto", "full"}, CanSteer: true}
	}
	b.engine.Bots = b.hop
	b.sink = orch.NewSink(store)
	b.at.Store(New(Options{Engine: b.engine, Bots: b.bots, Host: b}))
	b.sink.OnTurn = func(c orch.TurnChange) { b.engine.OnTurn(c); b.at.Load().Turn(c) }
	b.sink.OnWork = func(session string) { b.at.Load().Worked(session) }
	b.engine.OnChange = func(c orch.Change) { b.at.Load().Changed(c) }
	b.engine.Keep = func(session string) bool { return b.at.Load().Keep(session) }
	if set != nil {
		set(b)
	}
	b.boot()
	t.Cleanup(func() {
		b.stop()
		b.sink.Close()
		b.engine.Close()
		store.Close()
	})
	return b
}

// boot starts the service, again after the one before stopped as pocketd would.
func (b *bench) boot() {
	if b.stop != nil {
		b.stop()
	}
	tasks := New(Options{Engine: b.engine, Bots: b.bots, Git: gitview.New(nil), Host: b, Timing: b.timing})
	tasks.Notify = func(_, task string, sections ...string) {
		b.mu.Lock()
		defer b.mu.Unlock()
		b.pushes = append(b.pushes, task+" "+strings.Join(sections, ","))
	}
	b.tasks = tasks
	b.at.Store(tasks)
	ctx, stop := context.WithCancel(context.Background())
	done := make(chan struct{})
	go func() { tasks.Run(ctx); close(done) }()
	b.stop = func() {
		stop()
		<-done
		b.wait("the last looks", func() bool {
			tasks.mu.Lock()
			defer tasks.mu.Unlock()
			return len(tasks.looks) == 0
		})
	}
}

func (b *bench) hop(session, _ string) orch.Hop {
	run, err := b.bots.RunOfAgent(session)
	if err != nil {
		return orch.Hop{}
	}
	bot, _ := b.bots.Bot(run.BotID)
	return orch.Hop{Caller: &run, Project: b.project, Root: session, AskStart: bot.NewWork == botstore.NewWorkAsk, Workers: []string{"claude", "codex", "pi"}}
}

// The agents.

func (b *bench) open(kind, parent, agent, cwd, key string) string {
	b.mu.Lock()
	b.n++
	id := fmt.Sprintf("%s-%d", kind, b.n)
	b.mu.Unlock()
	run, err := b.bots.NewRun(botstore.RunSpec{BotID: b.bot.ID, Kind: kind, Parent: parent, Project: b.project, Access: "full", Approver: botstore.Owner, Automation: key}, "conversation-"+id, time.Now().UnixMilli())
	if err == nil {
		err = b.bots.Bind(run.ID, "term-"+id, id)
	}
	if err != nil {
		b.t.Errorf("open %s: %v", kind, err)
	}
	p := &played{AgentSummary: proto.AgentSummary{ID: id, Provider: agent, Status: "idle", Access: "full", Project: b.project, Cwd: cwd, ChatOnly: true, CreatedAt: time.Now().UnixMilli(), UpdatedAt: 1}}
	b.mu.Lock()
	b.sessions[id] = p
	b.mu.Unlock()
	b.sink.Summary(p.AgentSummary)
	b.sink.Flush()
	return id
}

func (b *bench) say(p *played, it proto.Item) {
	p.seq++
	it.Seq, it.ID, it.Ts = p.seq, fmt.Sprintf("%s-i%d", p.ID, p.seq), time.Now().UnixMilli()
	b.sink.Item(p.ID, 1, it)
}

func (b *bench) status(p *played, status string) {
	p.Status = status
	b.sink.Summary(p.AgentSummary)
}

func (b *bench) take(p prompt) {
	b.mu.Lock()
	defer b.mu.Unlock()
	s := b.sessions[p.session]
	b.prompts = append(b.prompts, p)
	b.say(s, proto.Item{Kind: "user", Text: p.text})
	s.Failed, s.Error = false, ""
	if s.Status != "working" {
		b.status(s, "working")
	}
}

// Run is orch.Effector.
func (b *bench) Run(_ context.Context, e orch.Effect) (map[string]any, error) {
	switch e.Kind {
	case orch.EffLaunch:
		var p orch.LaunchPayload
		json.Unmarshal(e.Payload, &p)
		if b.fails() {
			return nil, &orch.Failure{Code: orch.CodeUnavailable, Message: "No room for a worker"}
		}
		tree := p.Worktree
		if p.Checkout == "worktree" {
			tree = filepath.Join(filepath.Dir(b.project), strings.ToLower(strings.ReplaceAll(cmp.Or(p.Branch, p.Title), " ", "-"))+"-"+p.TaskID)
			tree = strings.ReplaceAll(tree, "fix/", "")
			args := []string{"worktree", "add", tree, p.Branch}
			if p.Branch == "" {
				args = []string{"worktree", "add", "-b", "fix/" + p.TaskID, tree}
			}
			git(b.t, b.project, args...)
		}
		parent, _ := b.bots.RunOfAgent(p.Parent)
		id := b.open(botstore.KindWorker, parent.ID, p.Agent, tree, "")
		b.take(prompt{session: id, text: p.Prompt})
		return map[string]any{"childId": id, "targetId": id}, nil
	case orch.EffTurnStart:
		var p orch.TurnPayload
		json.Unmarshal(e.Payload, &p)
		if !b.SessionOpen(e.Lane) {
			return nil, &orch.Failure{Code: orch.CodeNotFound, Message: "That session isn't running"}
		}
		b.take(prompt{e.Lane, p.Text, p.Origin, p.Refs})
		return map[string]any{"started": true}, nil
	case orch.EffInterrupt:
		b.end(e.Lane, "", "interrupted")
	case orch.EffClose:
		b.close(e.Lane)
	}
	return nil, nil
}

func (b *bench) fails() bool {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.failing == 0 {
		return false
	}
	b.failing--
	return true
}

// end finishes a session's turn with reply, or with what failed it.
func (b *bench) end(session, reply, failed string) {
	b.mu.Lock()
	defer b.mu.Unlock()
	s := b.sessions[session]
	if s.Status != "working" && s.Status != "needsYou" {
		return
	}
	if reply != "" {
		b.say(s, proto.Item{Kind: "assistant", Text: reply})
	}
	b.say(s, proto.Item{Kind: "result", OK: failed == "", Error: failed, Usage: &proto.TurnUsage{InputTokens: 10, OutputTokens: 5}})
	s.Failed, s.Error = failed != "", failed
	b.status(s, "done")
}

// close is a session's end, whoever asked for it.
func (b *bench) close(session string) {
	b.mu.Lock()
	defer b.mu.Unlock()
	if s := b.sessions[session]; s.Status != "closed" {
		b.status(s, "closed")
	}
}

func (b *bench) ran(session, command string) {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.say(b.sessions[session], proto.Item{Kind: "tool", Call: &proto.ToolCall{Name: "Bash", Status: "ok", Detail: proto.ToolDetail{Kind: "shell", Command: command}}})
}

func (b *bench) asks(session, id, kind, question string) {
	b.t.Helper()
	payload := map[string]any{"toolName": "Bash", "detail": map[string]any{"command": question}}
	if kind == "question" {
		payload = map[string]any{"toolName": "AskUserQuestion", "questions": []map[string]any{{"question": question}}}
	}
	raw, _ := json.Marshal(payload)
	b.mu.Lock()
	b.status(b.sessions[session], "needsYou")
	b.mu.Unlock()
	b.sink.Flush()
	b.dispatch(orch.CmdRequestOpen, session, orch.RequestPayload{RequestID: id, Kind: kind, Payload: raw})
}

func (b *bench) answered(session, id string) {
	b.t.Helper()
	b.mu.Lock()
	b.status(b.sessions[session], "working")
	b.mu.Unlock()
	b.sink.Flush()
	b.dispatch(orch.CmdRequestClose, session, orch.RequestPayload{RequestID: id, Decision: proto.AnswerOnce})
}

func (b *bench) dispatch(kind, session string, payload any) orch.Receipt {
	b.t.Helper()
	r, err := b.engine.Dispatch(orch.NewCommand("", kind, session, payload))
	if err != nil {
		b.t.Fatalf("%s on %s: %v", kind, session, err)
	}
	return r
}

// The host.

func (b *bench) StartSession(_ context.Context, s Start) (string, error) {
	if b.fails() {
		return "", &orch.Failure{Code: orch.CodeUnavailable, Message: "claude isn't installed"}
	}
	cwd, kind := b.project, botstore.KindTask
	if s.ReviewOf != "" {
		kind = botstore.KindReview
		cwd = filepath.Join(filepath.Dir(b.project), "review-"+s.Key)
		git(b.t, s.Project, "worktree", "add", "--detach", cwd, s.ReviewOf)
	}
	id := b.open(kind, "", cmp.Or(s.Agent, "claude"), cwd, s.Key)
	b.mu.Lock()
	deaf := b.deaf > 0
	if deaf {
		b.deaf--
	}
	b.mu.Unlock()
	if s.Prompt != "" && !deaf {
		b.take(prompt{session: id, text: s.Prompt})
	}
	if b.early != nil {
		b.early(id)
	}
	return id, nil
}

func (b *bench) Home(string) (string, error) {
	b.mu.Lock()
	home, gone := b.home, b.homeless
	b.mu.Unlock()
	if gone {
		return "", &orch.Failure{Code: orch.CodeUnavailable, Message: "The bot's chat is still starting"}
	}
	if home != "" && b.SessionOpen(home) {
		return home, nil
	}
	home = b.open(botstore.KindChat, "", "claude", b.project, "")
	if err := b.store.MarkHome(home, b.bot.ID, time.Now().UnixMilli()); err != nil {
		return "", err
	}
	b.mu.Lock()
	b.home = home
	b.mu.Unlock()
	return home, nil
}

func (b *bench) SessionOpen(session string) bool {
	b.mu.Lock()
	defer b.mu.Unlock()
	s := b.sessions[session]
	return s != nil && s.Status != "closed"
}

func (b *bench) CloseSession(session string) {
	b.engine.Dispatch(orch.NewCommand("", orch.CmdSessionClose, session, nil))
}

func (b *bench) ProjectList() []Project { return []Project{{ID: "p1", Name: "store", Path: b.project}} }

func (b *bench) PR(context.Context, string) *proto.PR { return b.pr.Load() }

func (b *bench) PRFiles(context.Context, string, proto.PRRef) ([]proto.ProofFile, error) {
	return b.prFiles, nil
}

func (b *bench) Prove(context.Context, botstore.Bot, string, string) (proto.BotProof, error) {
	return b.proof, nil
}

func (b *bench) Merge(ctx context.Context, _ string, ref proto.PRRef, commit string) error {
	if b.merging != nil {
		if err := cmp.Or(b.merging(), ctx.Err()); err != nil {
			return err
		}
	}
	b.merged = append(b.merged, fmt.Sprintf("%s#%d at %s", ref.Repo, ref.Number, commit))
	return nil
}

// What tests do and wait for.

func (b *bench) wait(what string, ok func() bool) {
	b.t.Helper()
	for deadline := time.Now().Add(10 * time.Second); !ok(); time.Sleep(5 * time.Millisecond) {
		if time.Now().After(deadline) {
			b.t.Fatalf("still waiting for %s\n%s", what, b.dump())
		}
	}
}

func (b *bench) dump() string {
	var out strings.Builder
	ts, _ := tasks(b.store.DB(), `1`)
	for _, t := range ts {
		fmt.Fprintf(&out, "%s %q %s round %d owes %q stands %v (%s)\n", t.ID, t.Title, where(t), t.Round, t.Owes, t.Standing, t.ReasonText)
		rs, _ := runs(b.store.DB(), t.ID)
		for _, r := range rs {
			fmt.Fprintf(&out, "  run %s %s %s round %d in %q worker %q error %q told %v\n", r.ID, r.Kind, r.State, r.Round, r.Session, r.Worker, r.Error, r.Told)
		}
	}
	b.mu.Lock()
	defer b.mu.Unlock()
	for _, p := range b.prompts {
		fmt.Fprintf(&out, "prompt to %s (%s %v): %.80q\n", p.session, p.origin, p.refs, p.text)
	}
	return out.String()
}

func (b *bench) task(id string) Task {
	b.t.Helper()
	t, err := taskOf(b.store.DB(), id)
	if err != nil {
		b.t.Fatal(err)
	}
	return t
}

func (b *bench) reaches(id, state string) Task {
	b.t.Helper()
	b.wait(id+" to be "+state, func() bool { return where(b.task(id)) == state })
	return b.task(id)
}

// settled waits until nothing is being looked at, so what doesn't happen has had its chance to.
func (b *bench) settled() {
	b.t.Helper()
	b.sink.Flush()
	quiet := 0
	b.wait("the looks to end", func() bool {
		b.tasks.mu.Lock()
		busy := len(b.tasks.looks) > 0
		b.tasks.mu.Unlock()
		if quiet++; busy {
			quiet = 0
		}
		return quiet > 20
	})
}

// prompted waits for the n-th prompt that holds text, from 1.
func (b *bench) prompted(n int, text string) prompt {
	b.t.Helper()
	var got prompt
	b.wait(fmt.Sprintf("prompt %d saying %q", n, text), func() bool {
		b.mu.Lock()
		defer b.mu.Unlock()
		seen := 0
		for _, p := range b.prompts {
			if strings.Contains(p.text, text) {
				if seen++; seen == n {
					got = p
					return true
				}
			}
		}
		return false
	})
	b.sink.Flush()
	return got
}

func (b *bench) count(text string) int {
	b.mu.Lock()
	defer b.mu.Unlock()
	n := 0
	for _, p := range b.prompts {
		if strings.Contains(p.text, text) {
			n++
		}
	}
	return n
}

// do runs verb on task as its owner would, on what they last read.
func (b *bench) do(verb, task string, set func(*proto.BotTaskRequest)) proto.WorkDone {
	b.t.Helper()
	done, err := b.tries(verb, task, set)
	if err != nil {
		b.t.Fatalf("%s: %v\n%s", verb, err, b.dump())
	}
	return done
}

func (b *bench) tries(verb, task string, set func(*proto.BotTaskRequest)) (proto.WorkDone, error) {
	b.t.Helper()
	b.mu.Lock()
	b.n++
	r := proto.BotTaskRequest{ID: "1", Type: "bottask." + verb, BotID: b.bot.ID, TaskID: task, RequestID: fmt.Sprintf("r%d", b.n)}
	b.mu.Unlock()
	if slices.Contains([]string{"approve", "sendback", "merge"}, verb) {
		r.Revision = b.get(task).Revision
	}
	if set != nil {
		set(&r)
	}
	return b.tasks.Do(context.Background(), r)
}

func (b *bench) get(task string) proto.WorkGet {
	b.t.Helper()
	g, err := b.tasks.Get(context.Background(), proto.BotTaskRequest{ID: "1", BotID: b.bot.ID, TaskID: task})
	if err != nil {
		b.t.Fatal(err)
	}
	return g
}

func (b *bench) branches(task string) []proto.WorkBranch {
	b.t.Helper()
	c, err := b.tasks.Changes(context.Background(), proto.BotTaskRequest{ID: "1", BotID: b.bot.ID, TaskID: task})
	if err != nil {
		b.t.Fatal(err)
	}
	return c.Branches
}

// asked creates a task as its owner does.
func (b *bench) asked(text string) string {
	b.t.Helper()
	return b.do("create", "", func(r *proto.BotTaskRequest) { r.Text = text }).TaskID
}

// events are the kinds of a task's activity, oldest first, but for its steps.
func (b *bench) events(task string) []string {
	b.t.Helper()
	a, err := b.tasks.Activity(proto.BotTaskRequest{ID: "1", BotID: b.bot.ID, TaskID: task, Limit: 100})
	if err != nil {
		b.t.Fatal(err)
	}
	var out []string
	for _, e := range a.Events {
		out = append(out, e.Kind)
	}
	slices.Reverse(out)
	return out
}

// delegates has session start a worker for a task, and waits for its prompt.
func (b *bench) delegates(session, task, title string) prompt {
	b.t.Helper()
	b.mu.Lock()
	n := len(b.prompts)
	b.mu.Unlock()
	t, _, held, err := b.tasks.ForWork(session, task, NewTask{Title: title, Request: title})
	if err != nil {
		b.t.Fatal(err)
	}
	b.dispatch(orch.CmdDelegate, session, orch.DelegatePayload{Agent: cmp.Or(b.worker, "claude"), Brief: title, Title: title, BotTask: t.ID, Goal: t.GoalID, Started: !held})
	if held {
		return prompt{}
	}
	var got prompt
	b.wait("a worker on "+title, func() bool {
		b.mu.Lock()
		defer b.mu.Unlock()
		for _, p := range b.prompts[n:] {
			if strings.HasPrefix(p.session, "worker") && strings.Contains(p.text, title) {
				got = p
				return true
			}
		}
		return false
	})
	b.wait("the engine to know its worker", func() bool {
		ts, _ := b.store.Delegations(`child_id = ?`, got.session)
		return len(ts) > 0 && ts[len(ts)-1].Status == orch.TaskWorking
	})
	return got
}

func (b *bench) submits(session, task, summary string) {
	b.t.Helper()
	if _, err := b.tasks.Submit(session, task, Handin{Summary: summary}); err != nil {
		b.t.Fatalf("%v\n%s", err, b.dump())
	}
}
