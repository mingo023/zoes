package wsserver

import (
	"encoding/json"
	"errors"
	"path/filepath"
	"slices"
	"testing"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/registry"
)

func TestTheBottaskVerbsAreUnknownWithoutTheirCap(t *testing.T) {
	h := newBotsHost(t, func(s *Server) { s.BotTasks = struct{ BotTasks }{} })
	for _, verb := range []string{"bottask.list", "bot.starters"} {
		if m := h.ask(verb, map[string]any{"type": verb}); m["message"] != "Malformed message" {
			t.Fatalf("%s = %v", verb, m)
		}
	}
}

func TestAnotherComputersPocketdReachesOnlyTheBotsItRunsHere(t *testing.T) {
	h, other := newBotsHost(t), newBotsHost(t)
	h.ask("c1", map[string]any{"type": "bot.create", "name": "Mine"})
	mine := h.bot("Mine").ID
	ship := func(name, from string) string {
		other.ask(name, map[string]any{"type": "bot.create", "name": name})
		id := other.bot(name).ID
		sh, err := other.store.Ship(id)
		if err == nil {
			err = h.store.Receive(sh, from, "")
		}
		if err != nil {
			t.Fatal(err)
		}
		return id
	}
	theirs, third := ship("Theirs", "laptop"), ship("Third", "desktop")
	reg, err := registry.Open(h.db)
	if err != nil {
		t.Fatal(err)
	}
	c := &conn{s: &Server{Bots: h.store, Registry: reg}}
	create := proto.BotTaskRequest{Type: "bottask.create", BotID: theirs, Project: filepath.Base(h.project)}
	if _, err := c.scopeToComputer(&create); err != nil || create.Project != h.project {
		t.Fatalf("a named project = %q, %v", create.Project, err)
	}
	if _, err := c.scopeToComputer(&proto.BotTaskRequest{Type: "bottask.create", BotID: theirs, Project: "elsewhere"}); err == nil {
		t.Fatal("a project this computer lacks was taken")
	}
	home := proto.BotTaskRequest{Type: "bottask.create", BotID: theirs, Project: "elsewhere", Automation: &proto.Automation{ResultsTo: proto.ResultsHome}}
	if _, err := c.scopeToComputer(&home); err != nil || home.Project != "" {
		t.Fatalf("a firing for the Home chat = %q, %v", home.Project, err)
	}

	list := proto.BotTaskRequest{Type: "bottask.list", BotIDs: []string{mine, theirs, "gone", third}}
	if watch, err := c.scopeToComputer(&list); err != nil || !slices.Equal(list.BotIDs, []string{theirs}) || !slices.Equal(watch, []string{theirs, "gone"}) {
		t.Fatalf("list = %v, watched %v, %v", list.BotIDs, watch, err)
	}
	for _, id := range []string{mine, third} {
		if _, err := c.scopeToComputer(&proto.BotTaskRequest{Type: "bottask.get", BotID: id}); !errors.Is(err, botstore.ErrUnknown) {
			t.Fatalf("get %s = %v", id, err)
		}
	}
	var refused *orch.Failure
	if _, err := c.scopeToComputer(&proto.BotTaskRequest{Type: "bottask.list"}); !errors.As(err, &refused) {
		t.Fatalf("a list of no bots = %v", err)
	}
}

func TestALinkedHostsRowsAreCountedFilteredAndPagedWithThisComputers(t *testing.T) {
	row := func(bot, task, state, title string, at int64) proto.WorkRow {
		return proto.WorkRow{BotID: bot, TaskID: task, State: state, Title: title, StateAt: at, CreatedAt: at}
	}
	local := func() proto.WorkList {
		return proto.WorkList{Rows: []proto.WorkRow{row("a", "1", proto.WorkStateNeeds, "Ship", 3)}, Counts: proto.WorkCounts{Needs: 1}}
	}
	quiet := row("b", "3", proto.WorkStateClosed, "Nothing found", 1)
	quiet.Quiet = true
	away := []proto.WorkRow{row("b", "2", proto.WorkStateReview, "Fix login", 2), quiet, row("a", "1", proto.WorkStateClosed, "Ship", 1)}
	ids := func(r proto.BotTaskRequest) ([]string, proto.WorkCounts, string) {
		l, err := mergeWork(local(), away, r, nil)
		if err != nil {
			t.Fatal(err)
		}
		var got []string
		for _, row := range l.Rows {
			got = append(got, row.TaskID)
		}
		slices.Sort(got)
		return got, l.Counts, l.Cursor
	}

	if got, counts, _ := ids(proto.BotTaskRequest{}); !slices.Equal(got, []string{"1", "2"}) || counts != (proto.WorkCounts{Needs: 1, Review: 1}) {
		t.Fatalf("all = %v, %+v", got, counts)
	}
	if got, counts, _ := ids(proto.BotTaskRequest{States: []string{proto.WorkStateNeeds}}); !slices.Equal(got, []string{"1"}) || counts.Review != 1 {
		t.Fatalf("needing = %v, %+v", got, counts)
	}
	if got, _, _ := ids(proto.BotTaskRequest{States: []string{proto.WorkStateClosed}}); !slices.Contains(got, "3") {
		t.Fatalf("closed = %v", got)
	}
	if got, _, _ := ids(proto.BotTaskRequest{TaskIDs: []string{"3"}}); !slices.Contains(got, "3") {
		t.Fatalf("a quiet one by its id = %v", got)
	}
	if got, _, _ := ids(proto.BotTaskRequest{Query: "LOGIN"}); !slices.Contains(got, "2") {
		t.Fatalf("searched = %v", got)
	}
	first, _, next := ids(proto.BotTaskRequest{Limit: 1})
	rest, _, end := ids(proto.BotTaskRequest{Limit: 1, Cursor: next})
	if len(first) != 1 || len(rest) != 1 || first[0] == rest[0] || end != "" {
		t.Fatalf("pages = %v %q, %v %q", first, next, rest, end)
	}
	if _, err := mergeWork(local(), away, proto.BotTaskRequest{Cursor: "x"}, nil); err == nil {
		t.Fatal("an unknown cursor was taken")
	}
}

func TestEveryPageOfAHostsListIsRead(t *testing.T) {
	pages := map[string]proto.WorkList{
		"":  proto.NewWorkList("", []proto.WorkRow{{TaskID: "bt_1"}, {TaskID: "bt_2"}}, proto.WorkCounts{}, nil, "2"),
		"2": proto.NewWorkList("", []proto.WorkRow{{TaskID: "bt_3"}}, proto.WorkCounts{}, nil, ""),
	}
	rows, err := everyRow(func(r proto.BotTaskRequest) (json.RawMessage, error) { return json.Marshal(pages[r.Cursor]) }, proto.BotTaskRequest{Type: "bottask.list"})
	if err != nil || len(rows) != 3 || rows[2].TaskID != "bt_3" {
		t.Fatalf("%+v, %v", rows, err)
	}
}

func TestAHostsSessionAndAskIdsAreTaggedAsItsOwn(t *testing.T) {
	raw, err := json.Marshal(proto.NewWorkGet("theirs", proto.WorkGet{
		Runs: []proto.WorkRun{{SessionID: "s1"}, {}},
		Asks: []proto.WorkOpenAsk{{RequestID: "q1", AgentID: "s1"}},
	}))
	if err != nil {
		t.Fatal(err)
	}
	reply, err := (&Server{}).fromHost("devbox", "mine", raw)
	if err != nil {
		t.Fatal(err)
	}
	g := reply.(proto.WorkGet)
	if g.ID != "mine" || g.Row.Host != "devbox" || g.Runs[0].SessionID != "devbox/s1" || g.Runs[1].SessionID != "" || g.Asks[0].RequestID != "devbox/q1" || g.Asks[0].AgentID != "devbox/s1" {
		t.Fatalf("got %+v", g)
	}
}
