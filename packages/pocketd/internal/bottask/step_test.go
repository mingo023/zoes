package bottask

import (
	"errors"
	"fmt"
	"reflect"
	"slices"
	"strings"
	"testing"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// inState is a task in "state/reason", of round 2, that its bot opened.
func inState(where string) Task {
	state, reason, _ := strings.Cut(where, "/")
	return Task{ID: "bt_1", Origin: proto.WorkOriginBot, State: state, Reason: reason, Round: 2, Reminded: 1, StateAt: 1, QueueOrd: 3}
}

func where(t Task) string {
	if t.Reason == "" {
		return t.State
	}
	return t.State + "/" + t.Reason
}

// everywhere is every state and reason a task can be in.
var everywhere = []string{"planned/queued", "planned/start", "planned/paused", "working/running", "working/handing_in", "working/reminded",
	"needs/question", "needs/permission", "needs/failed", "needs/start_failed", "needs/not_handed_in", "needs/stopped", "needs/branch_gone",
	"needs/branch_elsewhere", "needs/reopened", "review", "approved", "closed/owner", "closed/nothing", "closed/before", "closed/replaced"}

var everyEvent = []string{evTurn, evStart, evPause, evResume, evAsk, evAnswered, evHandin, evHandedIn, evIdle, evFailed, evStartFailed, evNothing,
	evRetry, evStop, evWork, evCommit, evComment, evSendback, evApprove, evMerge, evClose, evReopen, evDelete, evReview, evReplace, evMove, evBlocked}

func TestEveryRowOfTheContractsTableHolds(t *testing.T) {
	queued := func(t *Task) { t.Origin = proto.WorkOriginOwner }
	last := func(t *Task) { t.Reminded = 2 }
	once := func(t *Task) { t.StartFails = 1 }
	first := func(t *Task) { t.Round, t.Reminded = 1, 0 }
	stands := func(t *Task) { t.Standing = true }
	for _, c := range []struct {
		from, to string
		e        Event
		fx       []Effect
		with     func(*Task)
	}{
		{"planned/queued", "working/running", Event{Kind: evTurn}, []Effect{fxStart}, nil},
		{"planned/queued", "working/running", Event{Kind: evStart}, []Effect{fxStart}, nil},
		{"planned/start", "working/running", Event{Kind: evStart}, []Effect{fxStart}, nil},
		{"planned/start", "working/running", Event{Kind: evWork}, nil, nil},
		{"planned/queued", "planned/paused", Event{Kind: evPause}, nil, nil},
		{"planned/paused", "planned/queued", Event{Kind: evResume}, nil, first},
		{"planned/paused", "working/running", Event{Kind: evResume}, []Effect{fxStart}, nil},
		{"planned/queued", "planned/queued", Event{Kind: evMove}, nil, queued},
		{"working/running", "needs/question", Event{Kind: evAsk, Reason: "question"}, nil, nil},
		{"working/running", "needs/permission", Event{Kind: evAsk, Reason: "permission"}, nil, nil},
		{"needs/failed", "needs/question", Event{Kind: evAsk, Reason: "question"}, nil, nil},
		{"review", "needs/permission", Event{Kind: evAsk, Reason: "permission"}, nil, stands},
		{"needs/question", "working/running", Event{Kind: evAnswered, Paused: true}, nil, nil},
		{"needs/question", "working/reminded", Event{Kind: evAnswered}, nil, last},
		{"needs/permission", "working/handing_in", Event{Kind: evAnswered, Active: true}, nil, stands},
		{"needs/permission", "review", Event{Kind: evAnswered}, nil, stands},
		{"working/running", "working/handing_in", Event{Kind: evHandin}, nil, nil},
		{"needs/stopped", "working/handing_in", Event{Kind: evHandin}, nil, nil},
		{"working/handing_in", "review", Event{Kind: evHandedIn}, nil, nil},
		{"working/handing_in", "review", Event{Kind: evHandedIn, Text: "exit 1"}, nil, nil},
		{"working/running", "working/reminded", Event{Kind: evIdle}, []Effect{fxRemind}, nil},
		{"working/reminded", "needs/not_handed_in", Event{Kind: evIdle}, nil, last},
		{"working/running", "needs/failed", Event{Kind: evFailed}, nil, nil},
		{"working/running", "working/running", Event{Kind: evStartFailed}, []Effect{fxAgain}, nil},
		{"working/running", "needs/start_failed", Event{Kind: evStartFailed}, nil, once},
		{"working/running", "needs/branch_gone", Event{Kind: evBlocked, Reason: "branch_gone"}, nil, nil},
		{"working/running", "needs/branch_elsewhere", Event{Kind: evBlocked, Reason: "branch_elsewhere"}, nil, nil},
		{"working/running", "closed/nothing", Event{Kind: evNothing}, []Effect{fxGoalShut}, nil},
		{"needs/failed", "working/running", Event{Kind: evRetry}, []Effect{fxStart}, nil},
		{"needs/start_failed", "working/running", Event{Kind: evRetry}, []Effect{fxStart}, nil},
		{"needs/branch_gone", "working/running", Event{Kind: evRetry}, []Effect{fxStart}, nil},
		{"needs/branch_elsewhere", "working/running", Event{Kind: evRetry}, []Effect{fxStart}, nil},
		{"working/running", "needs/stopped", Event{Kind: evStop}, []Effect{fxStop}, nil},
		{"needs/question", "needs/stopped", Event{Kind: evStop}, []Effect{fxStop}, nil},
		{"needs/question", "needs/question", Event{Kind: evStop}, []Effect{fxStop}, stands},
		{"working/handing_in", "working/handing_in", Event{Kind: evStop}, []Effect{fxStop}, stands},
		{"review", "review", Event{Kind: evStop, Active: true}, []Effect{fxStop}, stands},
		{"needs/failed", "needs/stopped", Event{Kind: evStop, Active: true}, []Effect{fxStop}, nil},
		{"needs/not_handed_in", "working/running", Event{Kind: evWork}, nil, nil},
		{"needs/question", "needs/question", Event{Kind: evComment}, nil, nil},
		{"working/running", "working/running", Event{Kind: evComment}, nil, nil},
		{"review", "review", Event{Kind: evComment}, nil, nil},
		{"review", "working/running", Event{Kind: evWork}, nil, stands},
		{"working/handing_in", "working/running", Event{Kind: evWork}, nil, stands},
		{"needs/question", "needs/question", Event{Kind: evWork}, nil, stands},
		{"review", "working/running", Event{Kind: evCommit, Active: true}, nil, nil},
		{"review", "review", Event{Kind: evCommit}, nil, nil},
		{"review", "working/running", Event{Kind: evSendback}, []Effect{fxStart}, nil},
		{"needs/failed", "working/running", Event{Kind: evSendback}, []Effect{fxStart}, nil},
		{"review", "planned/paused", Event{Kind: evSendback, Paused: true}, nil, nil},
		{"review", "approved", Event{Kind: evApprove}, []Effect{fxGoalDone}, nil},
		{"review", "approved", Event{Kind: evMerge, OpenPR: true}, []Effect{fxGoalDone}, nil},
		{"approved", "approved", Event{Kind: evMerge, OpenPR: true}, []Effect{fxGoalDone}, nil},
		{"review", "review", Event{Kind: evReview, Diff: true}, nil, nil},
		{"planned/queued", "closed/owner", Event{Kind: evClose}, []Effect{fxStop, fxGoalShut}, nil},
		{"working/running", "closed/owner", Event{Kind: evClose}, []Effect{fxStop, fxGoalShut}, nil},
		{"needs/question", "closed/owner", Event{Kind: evClose}, []Effect{fxStop, fxGoalShut}, nil},
		{"review", "closed/owner", Event{Kind: evClose}, []Effect{fxStop, fxGoalShut}, nil},
		{"approved", "closed/owner", Event{Kind: evClose}, []Effect{fxStop, fxGoalShut}, nil},
		{"approved", "review", Event{Kind: evReopen, Handed: true}, []Effect{fxGoalOpen}, nil},
		{"closed/before", "needs/reopened", Event{Kind: evReopen}, []Effect{fxGoalOpen}, nil},
		{"closed/owner", "closed/owner", Event{Kind: evDelete}, []Effect{fxDrop}, nil},
		{"needs/failed", "closed/replaced", Event{Kind: evReplace}, []Effect{fxGoalShut}, nil},
		{"needs/start_failed", "closed/replaced", Event{Kind: evReplace}, []Effect{fxGoalShut}, nil},
		{"needs/not_handed_in", "closed/replaced", Event{Kind: evReplace}, []Effect{fxGoalShut}, nil},
	} {
		from := inState(c.from)
		if c.with != nil {
			c.with(&from)
		}
		c.e.At = 9
		got, fx, err := Step(from, c.e)
		if err != nil || where(got) != c.to || !slices.Equal(fx, c.fx) {
			t.Errorf("%s on %s = %s %v, %v; want %s %v", c.from, c.e.Kind, where(got), fx, err, c.to, c.fx)
			continue
		}
		if moved := got.State != from.State; (got.StateAt == 9) != moved {
			t.Errorf("%s on %s: its state began at %d", c.from, c.e.Kind, got.StateAt)
		}
		if stood := from.Standing && !slices.Contains([]string{evWork, evCommit, evSendback}, c.e.Kind) || slices.Contains([]string{evHandin, evReopen}, c.e.Kind) && c.to != "needs/reopened"; got.Standing != stood {
			t.Errorf("%s on %s: its hand-in stands: %v", c.from, c.e.Kind, got.Standing)
		}
		if want := from.Round + map[bool]int{true: 1}[c.e.Kind == evSendback]; got.Round != want {
			t.Errorf("%s on %s: round %d, want %d", c.from, c.e.Kind, got.Round, want)
		}
	}
}

func TestWhatTheTableDoesNotListIsRefusedAndChangesNothing(t *testing.T) {
	listed := map[string][]string{
		evTurn: {"planned/queued"}, evStart: {"planned/queued", "planned/start", "planned/paused"}, evPause: {"planned/queued"}, evResume: {"planned/paused"},
		evAsk: {"working/running", "working/handing_in", "working/reminded", "needs/question", "needs/permission", "review",
			"needs/failed", "needs/start_failed", "needs/not_handed_in", "needs/branch_gone", "needs/branch_elsewhere", "needs/reopened"},
		evAnswered: {"needs/question", "needs/permission"},
		evHandin: {"working/running", "working/handing_in", "working/reminded", "needs/failed", "needs/start_failed", "needs/not_handed_in", "needs/stopped",
			"needs/branch_gone", "needs/branch_elsewhere", "needs/reopened"},
		evHandedIn: {"working/handing_in"}, evIdle: {"working/running", "working/reminded"}, evFailed: {"working/running", "working/reminded"},
		evStartFailed: {"working/running", "working/reminded"}, evBlocked: {"working/running", "working/reminded"}, evNothing: {"working/running", "working/reminded"},
		evRetry: {"needs/failed", "needs/start_failed", "needs/branch_gone", "needs/branch_elsewhere"},
		evStop: {"working/running", "working/handing_in", "working/reminded", "needs/question", "needs/permission", "needs/failed", "needs/start_failed",
			"needs/branch_gone", "needs/branch_elsewhere", "needs/not_handed_in", "needs/stopped", "needs/reopened", "review"},
		evWork: {"working/handing_in", "needs/question", "needs/permission", "planned/start", "needs/failed", "needs/start_failed", "needs/not_handed_in", "needs/stopped", "needs/branch_gone", "needs/branch_elsewhere",
			"needs/reopened", "review"},
		evCommit: {"review", "needs/question", "needs/permission"}, evReview: {"review"}, evApprove: {"review"}, evMerge: {"review", "approved"},
		evComment: slices.DeleteFunc(slices.Clone(everywhere), func(w string) bool { return !inAny(w, "working", "needs", "review") }),
		evSendback: {"review", "needs/failed", "needs/start_failed", "needs/not_handed_in", "needs/stopped", "needs/branch_gone", "needs/branch_elsewhere",
			"needs/reopened"},
		evClose:  slices.DeleteFunc(slices.Clone(everywhere), func(w string) bool { return inAny(w, "closed") }),
		evReopen: {"approved", "closed/owner", "closed/nothing", "closed/before", "closed/replaced"},
		evDelete: {"approved", "closed/owner", "closed/nothing", "closed/before", "closed/replaced"}, evReplace: {"needs/failed", "needs/start_failed", "needs/not_handed_in"},
		evMove: {"planned/queued", "planned/start", "planned/paused"},
	}
	for _, on := range everyEvent {
		for _, w := range everywhere {
			from := inState(w)
			if on == evMove {
				from.Origin = proto.WorkOriginSuggestion
			}
			e := Event{Kind: on, OpenPR: true, Diff: true, At: 9}
			e.Active = on == evStop
			got, fx, err := Step(from, e)
			if slices.Contains(listed[on], w) {
				if err != nil {
					t.Errorf("%s in %s: %v", on, w, err)
				}
				continue
			}
			if err == nil || orch.AsFailure(err).Code != orch.CodeConflict || !reflect.DeepEqual(got, from) || fx != nil {
				t.Errorf("%s in %s = %s %v, %v; want it refused", on, w, where(got), fx, err)
			}
		}
	}
}

func inAny(where string, states ...string) bool {
	state, _, _ := strings.Cut(where, "/")
	return slices.Contains(states, state)
}

func TestAStepIsRefusedWhereItsRuleSaysSo(t *testing.T) {
	owners := func(where string) Task {
		t := inState(where)
		t.Origin = proto.WorkOriginOwner
		return t
	}
	for name, c := range map[string]struct {
		t    Task
		e    Event
		code string
	}{
		"a paused bot starts nothing":        {inState("planned/start"), Event{Kind: evStart, Paused: true}, proto.CodeBotPaused},
		"a paused bot takes no turn":         {inState("planned/queued"), Event{Kind: evTurn, Paused: true}, proto.CodeBotPaused},
		"a paused bot retries nothing":       {inState("needs/failed"), Event{Kind: evRetry, Paused: true}, proto.CodeBotPaused},
		"another run still works":            {inState("working/running"), Event{Kind: evHandin, Active: true}, orch.CodeConflict},
		"work can't end quietly":             {inState("working/running"), Event{Kind: evNothing, Touched: true}, orch.CodeConflict},
		"the owner's task can't end quietly": {owners("working/running"), Event{Kind: evNothing}, orch.CodeConflict},
		"a failed task with nothing running": {inState("needs/failed"), Event{Kind: evStop}, orch.CodeConflict},
		"a failed firing with work stays":    {inState("needs/failed"), Event{Kind: evReplace, Touched: true}, orch.CodeConflict},
		"no pull request to merge":           {inState("review"), Event{Kind: evMerge}, orch.CodeConflict},
		"no diff for a second opinion":       {inState("review"), Event{Kind: evReview}, orch.CodeConflict},
		"a task the bot opened has no place": {inState("planned/start"), Event{Kind: evMove}, orch.CodeConflict},
	} {
		got, fx, err := Step(c.t, c.e)
		if err == nil || orch.AsFailure(err).Code != c.code || !reflect.DeepEqual(got, c.t) || fx != nil {
			t.Errorf("%s: %s %v, %v", name, where(got), fx, err)
		}
	}
}

func TestTheActionsAreTheContractsForEachState(t *testing.T) {
	owners := func(where string) Task {
		t := inState(where)
		t.Origin = proto.WorkOriginOwner
		return t
	}
	for _, c := range []struct {
		t    Task
		e    Event
		want string
	}{
		{owners("planned/queued"), Event{}, "start move close"},
		{owners("planned/paused"), Event{Paused: true}, "move close"},
		{inState("planned/start"), Event{}, "start close"},
		{inState("working/running"), Event{}, "comment stop close"},
		{inState("needs/question"), Event{Active: true}, "comment stop close"},
		{inState("needs/failed"), Event{}, "retry sendback comment close"},
		{inState("needs/branch_elsewhere"), Event{Active: true}, "retry sendback comment stop close"},
		{inState("needs/stopped"), Event{Active: true}, "sendback comment stop close"},
		{inState("needs/not_handed_in"), Event{}, "sendback comment close"},
		{inState("review"), Event{}, "approve sendback comment close"},
		{inState("review"), Event{Active: true}, "approve sendback comment stop close"},
		{inState("review"), Event{Diff: true, OpenPR: true}, "approve sendback comment close review merge"},
		{inState("approved"), Event{OpenPR: true}, "reopen close delete merge"},
		{inState("closed/nothing"), Event{OpenPR: true}, "reopen delete"},
	} {
		if got := strings.Join(Actions(c.t, c.e), " "); got != c.want {
			t.Errorf("%s: %s, want %s", where(c.t), got, c.want)
		}
	}
}

func TestATaskOpensAsItsOriginAndItsBotSay(t *testing.T) {
	for _, c := range []struct {
		origin       string
		paused, asks bool
		want         string
	}{
		{proto.WorkOriginBot, false, false, "working/running"}, {proto.WorkOriginBot, false, true, "planned/start"},
		{proto.WorkOriginSchedule, true, true, "working/running"}, {proto.WorkOriginWebhook, false, false, "working/running"},
		{proto.WorkOriginOwner, false, true, "planned/queued"}, {proto.WorkOriginOwner, true, false, "planned/paused"},
		{proto.WorkOriginSuggestion, false, false, "planned/queued"},
	} {
		got := Opened(Task{Origin: c.origin}, c.paused, c.asks, 9)
		if where(got) != c.want || got.Round != 1 || got.StateAt != 9 {
			t.Errorf("%s: %+v, want %s", c.origin, got, c.want)
		}
	}
}

// Every event, with and without what its rules ask of the world, from every state a task gets to in up to four events.
func TestNoSequenceOfEventsStrandsATask(t *testing.T) {
	at := map[string]Task{}
	for _, origin := range []string{proto.WorkOriginOwner, proto.WorkOriginBot} {
		for _, asks := range []bool{false, true} {
			task := Opened(Task{Origin: origin}, false, asks, 1)
			at[fmt.Sprintf("%+v", task)] = task
		}
	}
	worlds := []Event{{}, {Text: "exit 1"}, {Active: true}, {Paused: true}, {Handed: true, Diff: true, OpenPR: true}, {Touched: true, Active: true, OpenPR: true}}
	for depth := range 4 {
		next := map[string]Task{}
		for _, from := range at {
			for _, on := range everyEvent {
				for _, e := range worlds {
					e.Kind, e.At = on, 2
					switch on {
					case evAsk:
						e.Reason = proto.WorkReasonQuestion
					case evBlocked:
						e.Reason = proto.WorkReasonBranchGone
					}
					to, _, err := Step(from, e)
					if err != nil {
						continue
					}
					to.Decision = nil
					if err := strands(to); err != nil {
						t.Fatalf("after %d events, %s on %s: %v", depth+1, where(from), on, err)
					}
					next[fmt.Sprintf("%+v", to)] = to
				}
			}
		}
		at = next
	}
}

// strands is why t could stay where it is for good though nothing runs.
func strands(t Task) error {
	if !slices.Contains(everywhere, where(t)) {
		return fmt.Errorf("%s is no state", where(t))
	}
	if t.State == proto.WorkStateReview && !t.Standing {
		return errors.New("in review with no hand-in that stands")
	}
	if asking.holds(t) {
		settled, _, err := Step(t, Event{Kind: evAnswered})
		if err != nil {
			return err
		}
		t = settled
	}
	for range 3 {
		if t.State != proto.WorkStateWorking {
			return nil
		}
		on := evIdle
		if handing.holds(t) {
			on = evHandedIn
		} else if t.Standing {
			return errors.New("works on though its hand-in stands")
		}
		next, _, err := Step(t, Event{Kind: on})
		if err != nil {
			return err
		}
		t = next
	}
	return fmt.Errorf("still %s", where(t))
}
