package bottask

import (
	"cmp"
	"errors"
	"reflect"
	"slices"
	"strconv"
	"strings"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// view is a task with its rows, and what a look or a verb adds to them before they are written in one go.
type view struct {
	Task
	bot      botstore.Bot
	now      int64
	runs     []*Run
	branches []*Branch
	handins  []*Handin

	workers []orch.Delegation
	asks    []ask
	// pending says a prompt about the task is on its way to a session, so its turn is still to come.
	pending bool
	// fresh says a run took up work since the task got to its state, and freshWork that a run of the task had it do so.
	fresh, freshWork bool
	// again is how long until a look can tell more; 0 for not needed.
	again time.Duration
	// idle says nothing runs for the task and only a comment that hasn't gone out keeps it, and its place, at work.
	idle bool

	was      Task
	wasRuns  []Run
	wasTrees []Branch
	wasHands []Handin
	fx       []Effect
	events   []proto.WorkEvent
	comments []Comment
	proofs   []Proof
	findings []Finding
	sections []string
}

type ask struct {
	run *Run
	orch.Request
}

// errMoved says the task changed between its read and the write.
var errMoved = errors.New("the task changed meanwhile")

func load(q querier, id string, now int64) (*view, error) {
	t, err := taskOf(q, id)
	if err != nil {
		return nil, err
	}
	v := &view{Task: t, was: t, now: now}
	if v.wasRuns, err = runs(q, id); err != nil {
		return nil, err
	}
	if v.wasTrees, err = branches(q, id); err != nil {
		return nil, err
	}
	if v.wasHands, err = handins(q, id); err != nil {
		return nil, err
	}
	for _, r := range v.wasRuns {
		v.runs = append(v.runs, &r)
	}
	for _, b := range v.wasTrees {
		v.branches = append(v.branches, &b)
	}
	for _, h := range v.wasHands {
		v.handins = append(v.handins, &h)
	}
	return v, nil
}

// write commits what v became, unless its task moved since v was read.
func (v *view) write(tx *orch.Tx) (files []string, err error) {
	now, err := load(tx, v.ID, 0)
	if err != nil {
		return nil, err
	}
	if !reflect.DeepEqual([]any{now.was, now.wasRuns, now.wasTrees, now.wasHands}, []any{v.was, v.wasRuns, v.wasTrees, v.wasHands}) {
		return nil, errMoved
	}
	if err := v.follow(tx); err != nil {
		return nil, err
	}
	if slices.Contains(v.fx, fxDrop) {
		return dropTask(tx, v.Task)
	}
	for _, r := range v.runs {
		if i := slices.IndexFunc(v.wasRuns, func(w Run) bool { return w.ID == r.ID }); i < 0 || !reflect.DeepEqual(v.wasRuns[i], *r) {
			if err := putRun(tx, *r); err != nil {
				return nil, err
			}
			v.touch(proto.WorkSectionGet)
		}
	}
	for _, b := range v.branches {
		if i := slices.IndexFunc(v.wasTrees, func(w Branch) bool { return w.ID == b.ID }); i < 0 || v.wasTrees[i] != *b {
			if err := putBranch(tx, *b); err != nil {
				return nil, err
			}
			v.touch(proto.WorkSectionGet, proto.WorkSectionChanges)
		}
	}
	for i, h := range v.handins {
		if i >= len(v.wasHands) || !reflect.DeepEqual(v.wasHands[i], *h) {
			if err := putHandin(tx, *h); err != nil {
				return nil, err
			}
			v.touch(proto.WorkSectionGet, proto.WorkSectionChanges)
		}
	}
	for _, c := range v.comments {
		if err := putComment(tx, c); err != nil {
			return nil, err
		}
		v.touch(proto.WorkSectionGet, proto.WorkSectionComments, proto.WorkSectionActivity)
	}
	for _, p := range v.proofs {
		if err := putProof(tx, p); err != nil {
			return nil, err
		}
		v.touch(proto.WorkSectionGet)
	}
	for _, f := range v.findings {
		if err := putFinding(tx, f); err != nil {
			return nil, err
		}
		v.touch(proto.WorkSectionGet)
	}
	for _, e := range v.events {
		if err := logEvent(tx, v.Task, e); err != nil {
			return nil, err
		}
		v.touch(proto.WorkSectionGet, proto.WorkSectionActivity)
	}
	if !reflect.DeepEqual(v.Task, v.was) {
		v.touch(proto.WorkSectionList, proto.WorkSectionGet)
		return nil, putTask(tx, v.Task)
	}
	return nil, nil
}

func (v *view) touch(sections ...string) {
	for _, s := range sections {
		if !slices.Contains(v.sections, s) {
			v.sections = append(v.sections, s)
		}
	}
}

// follow turns the effects of v's steps into what the task owes, and moves the goal beneath with it.
func (v *view) follow(tx *orch.Tx) error {
	key := newID("")
	goal := ""
	for _, fx := range v.fx {
		switch fx {
		case fxStart, fxRemind, fxStop:
			v.Owes = string(fx) + " " + key
		case fxAgain:
			v.Owes = string(fx) + " " + strconv.FormatInt(v.now, 10) + "_" + key
		case fxGoalDone:
			v.Owes, goal = owesTell+" "+key, orch.GoalDone
		case fxGoalShut:
			goal = orch.GoalClosed
		case fxGoalOpen:
			goal = orch.GoalOpen
			if what, _ := v.owed(); what == owesTell {
				v.Owes = ""
			}
		}
	}
	if goal == "" || v.GoalID == "" {
		return nil
	}
	g, err := tx.Goal(v.GoalID)
	if err != nil || g == nil || g.State == goal {
		return err
	}
	g.State, g.UpdatedAt = goal, v.now
	if goal == orch.GoalDone {
		g.Blocker, g.NeedsYou, g.Next = "", "", ""
	}
	return tx.PutGoal(*g)
}

// owesTell is an approval the bot's next turn starts with.
const owesTell = "tell"

func (t Task) owed() (what, key string) {
	what, key, _ = strings.Cut(t.Owes, " ")
	return what, key
}

// step takes e, and says whether the rules allow it.
func (v *view) step(e Event) error {
	e.At = v.now
	e.Paused = v.bot.Paused
	next, fx, err := Step(v.Task, e)
	if err != nil {
		return err
	}
	v.Task = next
	v.fx = append(v.fx, fx...)
	return nil
}

func (v *view) log(kind string, actor proto.WorkActor, e proto.WorkEvent) {
	e.Kind, e.Actor, e.At = kind, actor, cmp.Or(e.At, v.now)
	v.events = append(v.events, e)
}

var (
	byOwner = proto.WorkActor{Kind: proto.WorkActorOwner, Name: "You"}
	byZoes  = proto.WorkActor{Kind: proto.WorkActorZoes, Name: "Zoes"}
)

func (v *view) byBot() proto.WorkActor {
	return proto.WorkActor{Kind: proto.WorkActorBot, Name: v.bot.Name}
}

func (r *Run) by() proto.WorkActor {
	kind := proto.WorkActorBot
	if r.Kind == proto.WorkRunWorker || r.Kind == proto.WorkRunReview {
		kind = proto.WorkActorWorker
	}
	return proto.WorkActor{Kind: kind, Name: r.ActorName}
}

// active are the runs at work on the task itself.
func (v *view) active() []*Run {
	return slices.DeleteFunc(slices.Clone(v.runs), func(r *Run) bool { return r.Kind == proto.WorkRunReview || !r.Active() })
}

// busy says something runs for the task, a second opinion or a comment's turn too.
func (v *view) busy() bool {
	return v.pending || slices.ContainsFunc(v.runs, func(r *Run) bool { return r.Active() })
}

// handed is this round's hand-in, nil for none.
func (v *view) handed() *Handin {
	if n := len(v.handins); n > 0 && v.handins[n-1].Round == v.Round {
		return v.handins[n-1]
	}
	return nil
}

func (v *view) run(id string) *Run {
	for _, r := range v.runs {
		if r.ID == id {
			return r
		}
	}
	return nil
}

func (v *view) branch(id string) *Branch {
	for _, b := range v.branches {
		if b.ID == id {
			return b
		}
	}
	return nil
}

// newest is the last run that is, nil for none.
func (v *view) newest(is func(*Run) bool) *Run {
	for _, r := range slices.Backward(v.runs) {
		if is(r) {
			return r
		}
	}
	return nil
}
