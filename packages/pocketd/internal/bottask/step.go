package bottask

import (
	"slices"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// The events a task takes.
const (
	evTurn        = "turn"  // its turn in the queue came
	evStart       = "start" // the owner said Start
	evPause       = "pause"
	evResume      = "resume"
	evAsk         = "ask"      // Text is a question or permission, Reason which
	evAnswered    = "answered" // the last open request settled
	evHandin      = "handin"
	evHandedIn    = "handed_in" // the turn that handed in ended; Text is its crash
	evIdle        = "idle"      // no run is active and none handed in
	evFailed      = "failed"    // a run crashed
	evStartFailed = "start_failed"
	evNothing     = "nothing"
	evRetry       = "retry"
	evStop        = "stop"
	evWork        = "work"   // a worker started, or the owner prompted a run's session
	evCommit      = "commit" // a branch gained a commit since the hand-in
	evComment     = "comment"
	evSendback    = "sendback"
	evApprove     = "approve"
	evMerge       = "merge"
	evClose       = "close"
	evReopen      = "reopen"
	evDelete      = "delete"
	evReview      = "review" // a second opinion
	evReplace     = "replace"
	evMove        = "move"
	evBlocked     = "blocked" // no worker can go on; Reason is branch_gone or branch_elsewhere
)

// Event is what happened to a task, with what of the world its rules read.
type Event struct {
	Kind         string
	Reason, Text string
	// Branch is evBlocked's: the one no worker can go on with.
	Branch string
	At     int64
	// Paused: its bot is. Active: a run works; for answered, the hand-in's turn does. Touched: it has commits, uncommitted edits, a pull request, proof or an
	// open request. Handed: this round has a hand-in. Diff: a branch changed something. OpenPR: a
	// branch's pull request can be merged.
	Paused, Active, Touched, Handed, Diff, OpenPR bool
}

// Effect is what a step leaves the service to do.
type Effect string

const (
	fxStart    Effect = "start"    // give the bot, or whoever goes on with the round, its turn
	fxAgain    Effect = "again"    // start once more, a while later
	fxRemind   Effect = "remind"   // ask for a hand-in
	fxStop     Effect = "stop"     // end the active runs and withdraw their requests
	fxGoalDone Effect = "goalDone" // the goal beneath follows the task
	fxGoalShut Effect = "goalShut"
	fxGoalOpen Effect = "goalOpen"
	fxDrop     Effect = "drop" // remove the task and its files
)

// at is a state with, when it matters, the reasons a rule holds for.
type at struct {
	state   string
	reasons []string
	not     []string
}

func (a at) holds(t Task) bool {
	return t.State == a.state && (a.reasons == nil || slices.Contains(a.reasons, t.Reason)) && !slices.Contains(a.not, t.Reason)
}

var (
	planned  = at{state: proto.WorkStatePlanned}
	working  = at{state: proto.WorkStateWorking}
	handing  = at{state: proto.WorkStateWorking, reasons: []string{proto.WorkReasonHandingIn}}
	atWork   = at{state: proto.WorkStateWorking, not: []string{proto.WorkReasonHandingIn}}
	needs    = at{state: proto.WorkStateNeeds}
	asking   = at{state: proto.WorkStateNeeds, reasons: []string{proto.WorkReasonQuestion, proto.WorkReasonPermission}}
	stuck    = at{state: proto.WorkStateNeeds, not: []string{proto.WorkReasonQuestion, proto.WorkReasonPermission}}
	retrying = at{state: proto.WorkStateNeeds, reasons: []string{proto.WorkReasonFailed, proto.WorkReasonStartFailed, proto.WorkReasonBranchGone, proto.WorkReasonBranchElsewhere}}
	missed   = at{state: proto.WorkStateNeeds, reasons: []string{proto.WorkReasonFailed, proto.WorkReasonStartFailed, proto.WorkReasonNotHandedIn}}
	halted   = at{state: proto.WorkStateNeeds, reasons: []string{proto.WorkReasonStopped}}
	inReview = at{state: proto.WorkStateReview}
	approved = at{state: proto.WorkStateApproved}
	closed   = at{state: proto.WorkStateClosed}
)

// rule is a row of the contract's table: from, on event, unless refused, to.
type rule struct {
	on   string
	from []at
	// unless refuses the event where the rule would hold; nil never does.
	unless func(Task, Event) error
	to     func(*Task, Event) []Effect
}

func pausedBot(_ Task, e Event) error {
	if e.Paused {
		return refuse(proto.CodeBotPaused, "This bot is paused. Resume it to start work")
	}
	return nil
}

var rules = []rule{
	{on: evTurn, from: []at{{state: proto.WorkStatePlanned, reasons: []string{proto.WorkReasonQueued}}}, unless: pausedBot, to: start},
	{on: evStart, from: []at{planned}, unless: pausedBot, to: start},
	{on: evPause, from: []at{{state: proto.WorkStatePlanned, reasons: []string{proto.WorkReasonQueued}}}, to: planAs(proto.WorkReasonPaused)},
	{on: evResume, from: []at{{state: proto.WorkStatePlanned, reasons: []string{proto.WorkReasonPaused}}}, to: func(t *Task, e Event) []Effect {
		// Sent back while its bot was paused: that round has had its turn in the queue.
		if t.Round > 1 {
			return start(t, e)
		}
		t.enter(proto.WorkStatePlanned, proto.WorkReasonQueued, "", e.At)
		return nil
	}},
	{on: evMove, from: []at{planned}, unless: func(t Task, _ Event) error {
		if !t.Queued() {
			return refuse(orch.CodeConflict, "Only tasks you gave the bot have a place in its queue")
		}
		return nil
	}, to: stay},

	{on: evAsk, from: []at{working, inReview, {state: proto.WorkStateNeeds, not: halted.reasons}}, to: func(t *Task, e Event) []Effect {
		t.enter(proto.WorkStateNeeds, e.Reason, e.Text, e.At)
		return nil
	}},
	{on: evAnswered, from: []at{asking}, to: func(t *Task, e Event) []Effect {
		switch {
		case t.Standing && !e.Active:
			t.enter(proto.WorkStateReview, "", "", e.At)
		case t.Standing:
			t.enter(proto.WorkStateWorking, proto.WorkReasonHandingIn, "", e.At)
		case t.Reminded == t.Round:
			t.enter(proto.WorkStateWorking, proto.WorkReasonReminded, "", e.At)
		default:
			t.enter(proto.WorkStateWorking, proto.WorkReasonRunning, "", e.At)
		}
		return nil
	}},
	{on: evHandin, from: []at{working, stuck}, unless: func(_ Task, e Event) error {
		if e.Active {
			return refuse(orch.CodeConflict, "Another run of this task still works. Hand in once it is done")
		}
		return nil
	}, to: func(t *Task, e Event) []Effect {
		t.enter(proto.WorkStateWorking, proto.WorkReasonHandingIn, "", e.At)
		t.Standing = true
		return nil
	}},
	{on: evHandedIn, from: []at{handing}, to: func(t *Task, e Event) []Effect {
		t.enter(proto.WorkStateReview, "", "", e.At)
		t.ChangedSince = false
		return nil
	}},
	{on: evIdle, from: []at{atWork}, to: func(t *Task, e Event) []Effect {
		if t.Reminded < t.Round {
			t.Reminded = t.Round
			t.enter(proto.WorkStateWorking, proto.WorkReasonReminded, "", e.At)
			return []Effect{fxRemind}
		}
		t.enter(proto.WorkStateNeeds, proto.WorkReasonNotHandedIn, "", e.At)
		t.LastReply = e.Text
		return nil
	}},
	{on: evFailed, from: []at{atWork}, to: func(t *Task, e Event) []Effect {
		t.enter(proto.WorkStateNeeds, proto.WorkReasonFailed, e.Text, e.At)
		return nil
	}},
	{on: evStartFailed, from: []at{atWork}, to: func(t *Task, e Event) []Effect {
		if t.StartFails++; t.StartFails == 1 {
			return []Effect{fxAgain}
		}
		t.enter(proto.WorkStateNeeds, proto.WorkReasonStartFailed, e.Text, e.At)
		return nil
	}},
	{on: evBlocked, from: []at{atWork}, to: func(t *Task, e Event) []Effect {
		t.enter(proto.WorkStateNeeds, e.Reason, e.Text, e.At)
		t.ReasonBranch = e.Branch
		return nil
	}},
	{on: evNothing, from: []at{atWork}, unless: func(t Task, e Event) error {
		switch {
		case t.Queued():
			return refuse(orch.CodeConflict, "Your owner gave you this task, so it can't end quietly. Hand it in with bot_task_submit")
		case e.Touched:
			return refuse(orch.CodeConflict, "This task has work to look at: commits, edits, a pull request, proof or an open question. Hand it in with bot_task_submit")
		}
		return nil
	}, to: func(t *Task, e Event) []Effect {
		t.enter(proto.WorkStateClosed, proto.WorkReasonNothing, e.Text, e.At)
		return []Effect{fxGoalShut}
	}},

	{on: evRetry, from: []at{retrying}, unless: pausedBot, to: start},
	{on: evStop, from: []at{atWork}, to: stop},
	{on: evStop, from: []at{handing, asking}, to: func(t *Task, e Event) []Effect {
		// What it handed in before stands: the task goes to review once its runs have ended.
		if t.Standing {
			return []Effect{fxStop}
		}
		return stop(t, e)
	}},
	{on: evStop, from: []at{inReview, stuck}, unless: func(_ Task, e Event) error {
		if !e.Active {
			return refuse(orch.CodeConflict, "Nothing runs on this task")
		}
		return nil
	}, to: func(t *Task, e Event) []Effect {
		if t.State == proto.WorkStateReview {
			return []Effect{fxStop}
		}
		return stop(t, e)
	}},
	// A worker held for its owner's Start starts the task it was opened for.
	{on: evWork, from: []at{stuck, inReview, {state: proto.WorkStatePlanned, reasons: []string{proto.WorkReasonStart}}}, to: goOn},
	{on: evWork, from: []at{handing}, to: goOn},
	{on: evWork, from: []at{asking}, to: unstand},
	{on: evCommit, from: []at{inReview, asking}, to: func(t *Task, e Event) []Effect {
		switch {
		case e.Active && t.State == proto.WorkStateNeeds:
			return unstand(t, e)
		case e.Active:
			return goOn(t, e)
		}
		t.ChangedSince = true
		return nil
	}},
	{on: evComment, from: []at{working, needs, inReview}, to: stay},
	{on: evSendback, from: []at{inReview, stuck}, to: func(t *Task, e Event) []Effect {
		t.decide(proto.WorkActionSendback, e.At)
		t.Round++
		t.ChangedSince, t.LastReply, t.Standing = false, "", false
		if e.Paused {
			t.enter(proto.WorkStatePlanned, proto.WorkReasonPaused, "", e.At)
			return nil
		}
		return start(t, e)
	}},
	{on: evApprove, from: []at{inReview}, to: approve(proto.WorkActionApprove)},
	{on: evMerge, from: []at{inReview, approved}, unless: func(_ Task, e Event) error {
		if !e.OpenPR {
			return refuse(orch.CodeConflict, "This task has no open pull request to merge")
		}
		return nil
	}, to: approve(proto.WorkActionMerge)},
	{on: evReview, from: []at{inReview}, unless: func(_ Task, e Event) error {
		if !e.Diff {
			return refuse(orch.CodeConflict, "This task changed nothing to review")
		}
		return nil
	}, to: stay},
	{on: evClose, from: []at{planned, working, needs, inReview, approved}, to: func(t *Task, e Event) []Effect {
		t.decide(proto.WorkActionClose, e.At)
		t.enter(proto.WorkStateClosed, proto.WorkReasonOwner, "", e.At)
		return []Effect{fxStop, fxGoalShut}
	}},
	{on: evReopen, from: []at{approved, closed}, to: func(t *Task, e Event) []Effect {
		t.decide(proto.WorkActionReopen, e.At)
		t.Standing = e.Handed
		if e.Handed {
			t.enter(proto.WorkStateReview, "", "", e.At)
		} else {
			t.enter(proto.WorkStateNeeds, proto.WorkReasonReopened, "", e.At)
		}
		return []Effect{fxGoalOpen}
	}},
	{on: evDelete, from: []at{approved, closed}, to: func(*Task, Event) []Effect { return []Effect{fxDrop} }},
	{on: evReplace, from: []at{missed}, unless: func(_ Task, e Event) error {
		if e.Touched {
			return refuse(orch.CodeConflict, "This task has work to look at")
		}
		return nil
	}, to: func(t *Task, e Event) []Effect {
		t.enter(proto.WorkStateClosed, proto.WorkReasonReplaced, "", e.At)
		return []Effect{fxGoalShut}
	}},
}

func (t *Task) enter(state, reason, text string, now int64) {
	// A second question, or a round that goes on, is no new wait of its state.
	if t.State != state {
		t.StateAt = now
	}
	t.State, t.Reason, t.ReasonText, t.ReasonBranch = state, reason, text, ""
	if state != proto.WorkStatePlanned {
		t.QueueOrd = 0
	}
}

func (t *Task) decide(kind string, now int64) {
	t.Decision = &proto.WorkDecision{Kind: kind, Round: t.Round, At: now}
}

func start(t *Task, e Event) []Effect {
	t.StartFails = 0
	t.enter(proto.WorkStateWorking, proto.WorkReasonRunning, "", e.At)
	return []Effect{fxStart}
}

func goOn(t *Task, e Event) []Effect {
	t.Standing = false
	t.enter(proto.WorkStateWorking, proto.WorkReasonRunning, "", e.At)
	return nil
}

// unstand is work that goes on while a question waits: what was handed in no longer stands.
func unstand(t *Task, _ Event) []Effect {
	t.Standing = false
	return nil
}

func stay(*Task, Event) []Effect { return nil }

func planAs(reason string) func(*Task, Event) []Effect {
	return func(t *Task, e Event) []Effect {
		t.enter(proto.WorkStatePlanned, reason, "", e.At)
		return nil
	}
}

func stop(t *Task, e Event) []Effect {
	t.decide(proto.WorkActionStop, e.At)
	t.enter(proto.WorkStateNeeds, proto.WorkReasonStopped, "", e.At)
	return []Effect{fxStop}
}

func approve(kind string) func(*Task, Event) []Effect {
	return func(t *Task, e Event) []Effect {
		t.decide(kind, e.At)
		t.enter(proto.WorkStateApproved, "", "", e.At)
		return []Effect{fxGoalDone}
	}
}

// Step is what e makes of t. What the rules don't list is refused and changes nothing.
func Step(t Task, e Event) (Task, []Effect, error) {
	r, err := ruleFor(t, e)
	if err != nil {
		return t, nil, err
	}
	next := t
	fx := r.to(&next, e)
	next.UpdatedAt = e.At
	return next, fx, nil
}

func ruleFor(t Task, e Event) (rule, error) {
	for _, r := range rules {
		if r.on != e.Kind || !slices.ContainsFunc(r.from, func(a at) bool { return a.holds(t) }) {
			continue
		}
		if r.unless != nil {
			if err := r.unless(t, e); err != nil {
				return rule{}, err
			}
		}
		return r, nil
	}
	return rule{}, refuse(orch.CodeConflict, "This task is "+Says(t)+", so that can't be done now")
}

// offers is what a client may offer, by the event each needs, in the order clients show them.
var offers = []struct{ action, on string }{
	{proto.WorkActionStart, evStart}, {proto.WorkActionMove, evMove}, {proto.WorkActionReopen, evReopen},
	{proto.WorkActionRetry, evRetry}, {proto.WorkActionApprove, evApprove}, {proto.WorkActionSendback, evSendback},
	{proto.WorkActionComment, evComment}, {proto.WorkActionStop, evStop}, {proto.WorkActionClose, evClose},
	{proto.WorkActionDelete, evDelete}, {proto.WorkActionReview, evReview}, {proto.WorkActionMerge, evMerge},
}

// Actions are what the owner can do with t now.
func Actions(t Task, now Event) []string {
	out := []string{}
	for _, o := range offers {
		now.Kind = o.on
		if _, err := ruleFor(t, now); err == nil {
			out = append(out, o.action)
		}
	}
	return out
}

// Says is t's state in words, for a refusal.
func Says(t Task) string {
	switch {
	case t.State == proto.WorkStateReview:
		return "waiting for review"
	case t.State == proto.WorkStateNeeds:
		return "waiting for its owner"
	}
	return t.State
}

// Opened is a new task as origin and the bot's settings start it.
func Opened(t Task, paused, asks bool, now int64) Task {
	t.Round, t.CreatedAt, t.UpdatedAt = 1, now, now
	switch {
	case t.Queued() && paused:
		t.enter(proto.WorkStatePlanned, proto.WorkReasonPaused, "", now)
	case t.Queued():
		t.enter(proto.WorkStatePlanned, proto.WorkReasonQueued, "", now)
	case t.Origin == proto.WorkOriginBot && asks:
		t.enter(proto.WorkStatePlanned, proto.WorkReasonStart, "", now)
	default:
		t.enter(proto.WorkStateWorking, proto.WorkReasonRunning, "", now)
	}
	return t
}
