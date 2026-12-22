package bottask

import (
	"cmp"
	"math"
	"slices"
	"strings"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// at is where a page of activity or comments ended.
type pageEnd struct {
	At   int64  `json:"a"`
	Rank int    `json:"r"`
	ID   string `json:"i"`
}

func page[T any](items []T, r proto.BotTaskRequest, end func(T) pageEnd) ([]T, string, error) {
	compare := func(a, b pageEnd) int {
		return cmp.Or(cmp.Compare(b.At, a.At), cmp.Compare(a.Rank, b.Rank), strings.Compare(b.ID, a.ID))
	}
	slices.SortFunc(items, func(a, b T) int { return compare(end(a), end(b)) })
	if r.Cursor != "" {
		var last pageEnd
		if err := readCursor(r.Cursor, &last); err != nil {
			return nil, "", err
		}
		items = slices.DeleteFunc(items, func(x T) bool { return compare(end(x), last) <= 0 })
	}
	if limit := cmp.Or(r.Limit, proto.DefaultWorkPage); len(items) > limit {
		return items[:limit], cursorOf(end(items[limit-1])), nil
	}
	return items, "", nil
}

// Activity is what happened to a task: what was written down as it did, and what its sessions still hold of their steps.
func (s *Tasks) Activity(r proto.BotTaskRequest) (proto.WorkActivity, error) {
	v, err := s.mine(r)
	if err != nil {
		return proto.WorkActivity{}, err
	}
	events, err := all(s.store.DB(), func(row scanner) (e proto.WorkEvent, err error) {
		var body string
		if err := row.Scan(&body); err != nil {
			return e, err
		}
		return e, fromJSON(body, &e)
	}, `SELECT body FROM bot_task_events WHERE task_id = ?`, v.ID)
	if err != nil {
		return proto.WorkActivity{}, err
	}
	stored := map[string]bool{}
	for _, e := range events {
		stored[e.ID] = true
	}
	if v.workers, err = s.store.Delegations(`bot_task = ?`, v.ID); err != nil {
		return proto.WorkActivity{}, err
	}
	for _, x := range v.runs {
		events = append(events, slices.DeleteFunc(s.sessionEvents(v, x), func(e proto.WorkEvent) bool { return stored[e.ID] })...)
	}
	events, cursor, err := page(events, r, func(e proto.WorkEvent) pageEnd {
		rank := 1
		if stored[e.ID] {
			rank = 0
		}
		return pageEnd{e.At, rank, e.ID}
	})
	return proto.NewWorkActivity(r.ID, r.BotID, r.TaskID, events, cursor), err
}

// sessionEvents are the steps, commands, files and questions run r's session recorded for v.
func (s *Tasks) sessionEvents(v *view, r *Run) []proto.WorkEvent {
	if r.Session == "" {
		return nil
	}
	type span struct{ from, until int64 }
	spans := []span{{r.StartedAt, cmp.Or(r.EndedAt, math.MaxInt64)}}
	if r.Worker == "" || r.Kind == proto.WorkRunHandoff {
		if spans[0].until < math.MaxInt64 {
			// The last item of a turn can land after its status says it ended.
			spans[0].until += resultShown.Milliseconds()
		}
	}
	if s.store.IsHome(r.Session) {
		spans = nil
		refs := []string{v.ID}
		for _, d := range v.workers {
			refs = append(refs, d.TaskID)
		}
		after := s.store.TurnAt(r.Session, r.StartedAt-1)
		prompted, _, _ := s.store.Prompted(r.Session, refs, after-1, s.now())
		turns, _ := s.store.TurnsAfter(r.Session, after-1)
		for _, t := range turns {
			if _, yes := prompted[t.ID]; (yes || t.ID == r.Turn) && (r.EndedAt == 0 || t.StartedAt <= r.EndedAt) {
				spans = append(spans, span{t.StartedAt, cmp.Or(t.EndedAt, math.MaxInt64)})
			}
		}
	}
	var out []proto.WorkEvent
	for _, x := range spans {
		got, err := s.store.WorkEvents(r.Session, "", x.from, x.until)
		if err != nil {
			continue
		}
		for _, e := range got {
			if e.Kind == proto.EventTool {
				if e.Title = stepText(e.Title); e.Title == "" {
					continue
				}
			}
			if e.Kind == proto.EventAnswer && e.Result == proto.AnswerGone {
				continue
			}
			out = append(out, workEvent(r, e))
		}
	}
	return out
}

// toolEvent is the id in the activity of a tool call run r's session recorded.
func toolEvent(r *Run, item string) string { return r.ID + ":tool:" + item }

// stepText words a tool call as the chat does, "" for one whose doing the task has an event of its own for.
func stepText(tool string) string {
	server, name, mcp := strings.Cut(strings.TrimPrefix(tool, "mcp__"), "__")
	if mcp = mcp && strings.HasPrefix(tool, "mcp__"); !mcp {
		server, name, _ = strings.Cut(tool, ".")
	}
	switch {
	case tool == "AskUserQuestion", server == "zoes" && (name == "delegate_task" || strings.HasPrefix(name, "bot_task_")):
		return ""
	case mcp:
		return server + " · " + name
	}
	return tool
}

func workEvent(r *Run, e orch.WorkEvent) proto.WorkEvent {
	w := proto.WorkEvent{ID: r.ID + ":" + e.ID, At: e.Time, Kind: proto.WorkEventStep, Actor: r.by(), RunID: r.ID, Round: r.Round, Text: e.Title, File: e.File, Result: e.Result, RequestID: e.RequestID}
	switch e.Kind {
	case proto.EventQuestion:
		w.Kind = proto.WorkEventQuestion
	case proto.EventPermission:
		w.Kind = proto.WorkEventPermission
	case proto.EventAnswer:
		w.Kind, w.Actor, w.Text = proto.WorkEventAnswered, byOwner, cmp.Or(e.Text, e.Title)
	case proto.EventTool:
		switch e.Tool {
		case "shell":
			w.Kind, w.Text = proto.WorkEventCommand, clip(e.Command, 600)
		case "edit", "write":
			w.Kind = proto.WorkEventFile
		}
	}
	return w
}

func (s *Tasks) Comments(r proto.BotTaskRequest) (proto.WorkComments, error) {
	v, err := s.mine(r)
	if err != nil {
		return proto.WorkComments{}, err
	}
	cs, err := comments(s.store.DB(), v.ID, `1`)
	if err != nil {
		return proto.WorkComments{}, err
	}
	out := make([]proto.WorkComment, len(cs))
	for i, c := range cs {
		out[i] = c.WorkComment
		out[i].Name = "You"
		if c.Author != proto.WorkActorOwner {
			out[i].Name = v.bot.Name
		}
	}
	out, cursor, err := page(out, r, func(c proto.WorkComment) pageEnd { return pageEnd{At: c.At, ID: c.ID} })
	return proto.NewWorkComments(r.ID, r.BotID, r.TaskID, out, cursor), err
}
