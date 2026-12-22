package mcp

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/bottask"
	"pocketd/internal/gitview"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/statedb/dbtest"
)

type taskHost struct{ bottask.Host }

func (taskHost) ProjectList() []bottask.Project       { return nil }
func (taskHost) SessionOpen(string) bool              { return true }
func (taskHost) CloseSession(string)                  {}
func (taskHost) Home(string) (string, error)          { return "parent", nil }
func (taskHost) PR(context.Context, string) *proto.PR { return nil }
func (taskHost) StartSession(context.Context, bottask.Start) (string, error) {
	return "", &orch.Failure{Code: orch.CodeUnavailable, Message: "no sessions here"}
}

type taskFixture struct {
	*fixture
	bots   *botstore.Store
	tasks  *bottask.Tasks
	pm, qa botstore.Bot
}

// newTaskFixture is a PM bot calling from its Home chat, the session "parent", and a QA bot with a session of its own, "qa".
func newTaskFixture(t *testing.T) *taskFixture { return taskFixtureAs(t, botstore.KindChat) }

// taskFixtureAs is newTaskFixture with "parent" a PM run of kind.
func taskFixtureAs(t *testing.T, kind string) *taskFixture {
	t.Helper()
	f := &taskFixture{fixture: newFixture(t)}
	f.bots = botstore.Open(dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db")), filepath.Join(t.TempDir(), "state"), os.RemoveAll)
	f.host.bots = f.bots
	for i, b := range []*botstore.Bot{&f.pm, &f.qa} {
		made, err := f.bots.CreateBot(botstore.Bot{Name: []string{"PM", "QA"}[i], NewWork: botstore.NewWorkNow}, []byte("soul"), nil, int64(i+1))
		if err != nil {
			t.Fatal(err)
		}
		*b = made
	}
	f.tasks = bottask.New(bottask.Options{Engine: f.engine, Bots: f.bots, Git: gitview.New(nil), Host: taskHost{}, Timing: bottask.Timing{Sweep: time.Hour}})
	tools := NewToolkit(f.host)
	tools.Tasks = f.tasks
	srv := httptest.NewServer((&Server{Tokens: f.tokens, Tools: tools, Version: "test"}).Handler())
	t.Cleanup(srv.Close)
	f.srv = srv
	f.run(t, botstore.RunSpec{BotID: f.qa.ID, Kind: botstore.KindChat}, "qa")
	spec := botstore.RunSpec{BotID: f.pm.ID, Kind: kind}
	if kind == botstore.KindWorker {
		spec = botstore.RunSpec{Kind: kind, Parent: f.run(t, botstore.RunSpec{BotID: f.pm.ID, Kind: botstore.KindChat}, "home").ID}
	}
	botCaller(f.fixture, orch.Hop{Caller: f.run(t, spec, "parent"), Root: "parent", Project: "/repo", AskStart: true})
	if kind == botstore.KindChat {
		if err := f.store.MarkHome("parent", f.pm.ID, 1); err != nil {
			t.Fatal(err)
		}
		f.exec(t, `INSERT INTO turns (id, session_id, started_at, state) VALUES (1, 'parent', 1, 'running')`)
	}
	return f
}

func (f *taskFixture) exec(t *testing.T, query string, args ...any) {
	t.Helper()
	if _, err := f.store.DB().Exec(query, args...); err != nil {
		t.Fatal(err)
	}
}

func (f *taskFixture) run(t *testing.T, spec botstore.RunSpec, session string) *botstore.Run {
	t.Helper()
	spec.Approver = "owner"
	r, err := f.bots.NewRun(spec, "s-"+session, 1)
	if err == nil {
		err = f.bots.Bind(r.ID, "t-"+session, session)
	}
	if err != nil {
		t.Fatal(err)
	}
	return &r
}

func (f *taskFixture) count(t *testing.T) (n int) {
	t.Helper()
	if err := f.store.DB().QueryRow(`SELECT count(*) FROM bot_tasks`).Scan(&n); err != nil {
		t.Fatal(err)
	}
	return n
}

func (f *taskFixture) delegations(t *testing.T) []orch.Delegation {
	t.Helper()
	ds, err := f.store.Delegations(`1 ORDER BY created_at, rowid`)
	if err != nil {
		t.Fatal(err)
	}
	return ds
}

func TestABotOpensATaskProvesItAndHandsItIn(t *testing.T) {
	f := newTaskFixture(t)
	id := f.ok(t, "bot_task_open", `{"request":"Keep the cart","criteria":["It survives sign-in"],"clientRequestId":"o1"}`)["task"].(string)
	if again := f.ok(t, "bot_task_open", `{"request":"Keep the cart","clientRequestId":"o1"}`); again["task"] != id || f.count(t) != 1 {
		t.Fatalf("a replayed open = %v", again)
	}
	shot := filepath.Join(t.TempDir(), "cart.png")
	if err := os.WriteFile(shot, []byte("png"), 0o600); err != nil {
		t.Fatal(err)
	}
	for _, proof := range []string{`{"path":"` + shot + `"}`, `{"url":"https://preview.example/cart"}`, `{"command":"npm test","output":"4 passed"}`} {
		f.ok(t, "bot_task_attach", proof)
	}
	for _, proof := range []string{`{}`, `{"command":"npm test"}`, `{"url":"file:///etc/passwd"}`, `{"url":"https://a.example","path":"` + shot + `"}`} {
		if sc, isErr := f.call(t, "bot_task_attach", proof); !isErr || errorCode(sc) != orch.CodeInvalid {
			t.Errorf("attach %s = %v", proof, sc)
		}
	}
	if got := f.ok(t, "bot_task_submit", `{"summary":"The cart stays","checks":[{"criterion":"It survives sign-in","status":"passed"}]}`); got["task"] != id {
		t.Fatalf("submit = %v", got)
	}
	if text := f.ok(t, "bot_task_read", `{}`)["text"].(string); !strings.Contains(text, "Keep the cart") || !strings.Contains(text, "The cart stays") {
		t.Errorf("read = %s", text)
	}
}

func TestNoToolActsOnAnotherBotsTask(t *testing.T) {
	for _, kind := range []string{botstore.KindChat, botstore.KindWorker} {
		for tool, args := range map[string]string{
			"bot_task_attach":  `{"task":"ID","url":"https://a.example"}`,
			"bot_task_submit":  `{"task":"ID","summary":"Done"}`,
			"bot_task_nothing": `{"task":"ID","reason":"Nothing to do"}`,
			"bot_task_read":    `{"task":"ID"}`,
			"task_comments":    `{"taskId":"ID"}`,
			"task_comment":     `{"taskId":"ID","text":"Hello"}`,
			"delegate_task":    `{"task":"Test it","botTask":"ID"}`,
		} {
			t.Run(kind+" "+tool, func(t *testing.T) {
				f := taskFixtureAs(t, kind)
				theirs, err := f.tasks.Open("qa", bottask.NewTask{Request: "Test sign-in"})
				if err != nil {
					t.Fatal(err)
				}
				before, err := f.tasks.Read("qa", theirs.ID)
				if err != nil {
					t.Fatal(err)
				}
				if sc, isErr := f.call(t, tool, strings.ReplaceAll(args, "ID", theirs.ID)); !isErr || errorCode(sc) != orch.CodeNotFound {
					t.Errorf("%v (error %v)", sc, isErr)
				}
				after, err := f.tasks.Read("qa", theirs.ID)
				if err != nil || after != before || len(f.delegations(t)) != 0 || f.count(t) != 1 {
					t.Errorf("their task is now %s, %v", after, err)
				}
			})
		}
	}
}

func TestFindingsComeOnlyFromASecondOpinion(t *testing.T) {
	f := newTaskFixture(t)
	f.ok(t, "bot_task_open", `{"request":"Keep the cart"}`)
	sc, isErr := f.call(t, "bot_task_findings", `{"findings":[{"path":"a.ts","line":1,"side":"new","text":"Bug"}]}`)
	if !isErr || errorCode(sc) != orch.CodeForbidden {
		t.Errorf("findings = %v", sc)
	}
}

func TestALessonQuotedFromATaskCommentNamesTheTask(t *testing.T) {
	f := taskFixtureAs(t, botstore.KindTask)
	id := f.ok(t, "bot_task_open", `{"request":"Keep the cart"}`)["task"].(string)
	f.exec(t, `INSERT INTO bot_task_comments (task_id, id, round, kind, author, body, notes, created_at, sent_at) VALUES (?, 'c1', 1, 'comment', 'owner', 'Always keep the coupon on sign-in', '[]', 1, 1)`, id)
	got := f.ok(t, "suggest_memory", `{"text":"Keep coupons on sign-in","quote":"always keep the coupon"}`)
	drafts, err := f.bots.Drafts(time.Now().UnixMilli())
	var d botstore.MemoryDraft
	if err != nil || len(drafts) != 1 || drafts[0].ID != got["draftId"] || json.Unmarshal(drafts[0].Body, &d) != nil || d.BotTask != id {
		t.Errorf("drafts = %+v, %v", drafts, err)
	}
}

func TestToolSearchFindsTheTaskTools(t *testing.T) {
	f := newTaskFixture(t)
	found := fmt.Sprint(f.ok(t, "tool_search", `{"query":"task proof hand in"}`))
	for _, name := range []string{"bot_task_attach", "bot_task_submit"} {
		if !strings.Contains(found, name) {
			t.Errorf("%s isn't found: %s", name, found)
		}
	}
}

func TestADelegationIsARunOfTheTaskItBelongsTo(t *testing.T) {
	f := newTaskFixture(t)
	f.ok(t, "delegate_task", `{"task":"Fix the cart","title":"Fix cart"}`)
	f.ok(t, "delegate_task", `{"task":"Test the cart"}`)
	ds := f.delegations(t)
	if f.count(t) != 1 || len(ds) != 2 || ds[0].BotTask == "" || ds[1].BotTask != ds[0].BotTask {
		t.Fatalf("%d tasks, delegations %+v", f.count(t), ds)
	}
	if ds[1].AwaitsStart {
		t.Error("its owner was asked to start work already under way")
	}
}

func TestADelegationToAFolderZoesDoesntListStillGoes(t *testing.T) {
	f := newTaskFixture(t)
	f.ok(t, "delegate_task", `{"task":"Fix the cart","project":"/elsewhere"}`)
	if ds := f.delegations(t); len(ds) != 1 || ds[0].BotTask == "" {
		t.Errorf("delegations %+v", ds)
	}
}

func TestARefusedDelegationLeavesNoTaskBehind(t *testing.T) {
	f := newTaskFixture(t)
	if sc, isErr := f.call(t, "delegate_task", `{"task":"Fix the cart","isolation":"nowhere"}`); !isErr {
		t.Fatalf("delegate = %v", sc)
	}
	if n := f.count(t); n != 0 {
		t.Errorf("%d tasks left", n)
	}
}

func TestAGoalOpensATaskThatOnlyAHandInFinishes(t *testing.T) {
	f := newTaskFixture(t)
	g := f.ok(t, "goal_open", `{"text":"Fix sign-in","criteria":[{"text":"It survives a restart"}],"clientRequestId":"g1"}`)
	goal, task := g["goalId"].(string), g["task"].(string)
	if again := f.ok(t, "goal_open", `{"text":"Fix sign-in","criteria":[{"text":"It survives a restart"}],"clientRequestId":"g1"}`); again["task"] != task || f.count(t) != 1 {
		t.Fatalf("a replayed goal_open = %v", again)
	}
	f.ok(t, "delegate_task", `{"task":"Fix it","goal":"`+goal+`"}`)
	if ds := f.delegations(t); ds[0].BotTask != task || ds[0].Goal != goal {
		t.Errorf("delegation = %+v", ds[0])
	}
	sc, isErr := f.call(t, "goal_update", `{"goalId":"`+goal+`","state":"done"}`)
	if !isErr || errorCode(sc) != orch.CodeConflict || !strings.Contains(fmt.Sprint(sc), "bot_task_submit") {
		t.Errorf("done = %v", sc)
	}
}

func TestABotAnswersOnItsOwnTasksDiscussion(t *testing.T) {
	f := newTaskFixture(t)
	id := f.ok(t, "bot_task_open", `{"request":"Keep the cart"}`)["task"].(string)
	f.ok(t, "task_comment", `{"taskId":"`+id+`","text":"Starting with sign-in"}`)
	if got := f.ok(t, "task_comments", `{"taskId":"`+id+`"}`)["text"].(string); !strings.Contains(got, "Starting with sign-in") {
		t.Errorf("comments = %s", got)
	}
}
