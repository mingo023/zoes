package bottask

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"log"
	"slices"
	"strconv"
	"strings"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// saved makes what v holds the ground its next write is compared to.
func (v *view) saved() {
	v.was, v.fx, v.events, v.comments, v.sections = v.Task, nil, nil, nil, nil
	v.proofs, v.findings = nil, nil
	v.wasRuns, v.wasTrees, v.wasHands = nil, nil, nil
	for _, r := range v.runs {
		v.wasRuns = append(v.wasRuns, *r)
	}
	for _, b := range v.branches {
		v.wasTrees = append(v.wasTrees, *b)
	}
	for _, h := range v.handins {
		v.wasHands = append(v.wasHands, *h)
	}
}

// pay does what v's steps left to do. Everything it sends has an id made from what it is owed for, so doing it again
// after a crash sends nothing twice.
func (s *Tasks) pay(v *view) {
	v.saved()
	what, key := v.owed()
	var err error
	if what == string(fxAgain) {
		at, rest, _ := strings.Cut(key, "_")
		failed, _ := strconv.ParseInt(at, 10, 64)
		if wait := failed + s.wait.StartRetry.Milliseconds() - v.now; wait > 0 {
			s.touchIn(time.Duration(wait+1)*time.Millisecond, v.ID)
			what = ""
		} else {
			what, key = string(fxStart), rest
		}
	}
	switch what {
	case string(fxStart):
		err = s.begin(v, key)
	case string(fxRemind):
		err = s.remind(v, key)
	case string(fxStop):
		s.halt(v)
	}
	if what != "" && what != owesTell {
		v.Owes = ""
		s.refused(v, err)
		if err := s.commit(v); err != nil {
			if errors.Is(err, errMoved) {
				s.touchIn(50*time.Millisecond, v.ID)
			} else if !errors.Is(err, errNoTask) {
				log.Printf("bottask: %s: %v", v.ID, err)
			}
			return
		}
		if v.Owes != "" {
			s.touchIn(s.wait.StartRetry, v.ID)
		}
	}
	for _, r := range v.runs {
		if (r.Kind == proto.WorkRunReview && r.EndedAt != 0 && r.Session != "" || r.deaf()) && s.host.SessionOpen(r.Session) {
			s.host.CloseSession(r.Session)
		}
	}
	if v.State == proto.WorkStateClosed {
		return
	}
	s.launch(v)
	s.report(v)
	s.sendComments(v)
}

// blocked is why no worker can go on with a branch.
type blocked struct{ reason, text, branch string }

func (b *blocked) Error() string { return b.text }

func (s *Tasks) refused(v *view, err error) {
	if err == nil {
		return
	}
	log.Printf("bottask: starting %s: %v", v.ID, err)
	e := Event{Kind: evStartFailed, Text: err.Error()}
	if b := (*blocked)(nil); errors.As(err, &b) {
		e = Event{Kind: evBlocked, Reason: b.reason, Text: b.text, Branch: b.branch}
	}
	if v.step(e) == nil {
		v.log(proto.WorkEventFailed, byZoes, proto.WorkEvent{Text: e.Text})
	}
}

func (s *Tasks) dispatch(id, kind, session string, payload any) error {
	_, err := s.engine.Dispatch(orch.NewCommand(id, kind, session, payload))
	return err
}

// tell queues text in one of the bot's own sessions, for v.
func (s *Tasks) tell(v *view, id, session, text string, refs ...string) error {
	return s.dispatch(id, orch.CmdMessageSend, session, orch.SendPayload{Text: text, Mode: "queue", Origin: orch.OriginTask, Refs: append([]string{v.ID}, refs...)})
}

// tellWorker queues text in a worker's session. The turn it starts is a follow-up of the worker's delegation, so its
// end wakes the bot.
func (s *Tasks) tellWorker(v *view, id, session, text string, refs ...string) error {
	return s.dispatch(id, orch.CmdMessageSend, session, orch.SendPayload{Text: text, Mode: "queue", Origin: orch.OriginContext, Refs: append([]string{v.ID, orch.RefFollowUp}, refs...)})
}

// seat is the session the bot goes on with v in: the last of its own that is open, else its Home chat, else, when that
// one doesn't come up, a new one of its own.
func (s *Tasks) seat(v *view) (string, error) {
	if r := v.newest(func(r *Run) bool {
		return r.Kind == proto.WorkRunOwn && r.Session != "" && s.host.SessionOpen(r.Session)
	}); r != nil {
		return r.Session, nil
	}
	if home, err := s.host.Home(v.BotID); err == nil {
		return home, nil
	}
	session, err := s.host.StartSession(context.Background(), Start{Bot: v.bot, Key: fmt.Sprintf("seat_%s_%d", v.ID, v.Round), Project: v.Project})
	if err != nil {
		return "", err
	}
	// It has done nothing yet: the turn that comes makes it one at work.
	r := v.ownRun()
	r.Session, r.State, r.EndedAt, r.Counted = session, proto.WorkRunDone, v.now, true
	v.wasRuns = append(v.wasRuns, *r)
	return session, s.store.Tx(func(tx *orch.Tx) error { return putRun(tx, *r) })
}

func (v *view) ownRun() *Run {
	r := &Run{ID: newID("br_"), TaskID: v.ID, Round: v.Round, Kind: proto.WorkRunOwn, Actor: v.BotID, ActorName: v.bot.Name, Agent: v.bot.Harness(), State: proto.WorkRunStarting, StartedAt: v.now}
	v.runs = append(v.runs, r)
	return r
}

// line is a worker's work so far: the newest worker of one branch, or one that never had a branch.
type line struct {
	run    *Run
	branch *Branch
	notes  []proto.WorkNote

	open              bool // the worker's session still takes prompts
	worktree, renewed string
}

func (v *view) lines() []*line {
	var out []*line
	for _, r := range v.runs {
		if r.Kind != proto.WorkRunWorker {
			continue
		}
		i := slices.IndexFunc(out, func(l *line) bool { return r.BranchID != "" && l.run.BranchID == r.BranchID })
		if i < 0 {
			i, out = len(out), append(out, &line{branch: v.branch(r.BranchID)})
		}
		out[i].run = r
	}
	return out
}

// begin gives v's round to whoever does it: a session of its own the first time, and after that those who did the last.
func (s *Tasks) begin(v *view, key string) error {
	if held := slices.DeleteFunc(slices.Clone(v.workers), func(d orch.Delegation) bool { return !d.AwaitsStart || d.Terminal() }); len(held) > 0 {
		for _, d := range held {
			if err := s.dispatch("bt_start_"+key+"_"+d.TaskID, orch.CmdDelegateStart, d.ParentID, orch.TaskPayload{TaskID: d.TaskID}); err != nil {
				return err
			}
		}
		return nil
	}
	back, err := s.back(v)
	if err != nil {
		return err
	}
	lines := s.goesOn(v, back)
	if len(lines) > 0 {
		if err := s.resume(v, key, back, lines); err != nil {
			return err
		}
		return s.sent(back)
	}
	worked := slices.ContainsFunc(v.runs, func(r *Run) bool { return r.Kind != proto.WorkRunReview && r.Session != "" && !r.deaf() })
	if !worked || v.Queued() && !s.seated(v) {
		// Its first prompt says everything, what was sent back too.
		v.ownRun()
		return nil
	}
	session, err := s.seat(v)
	if err != nil {
		return err
	}
	text := s.backText(v, back, back.notes())
	switch {
	case back == nil && len(v.wasRuns) == 0, back == nil && v.Origin == proto.WorkOriginBot && !slices.ContainsFunc(v.runs, func(r *Run) bool { return r.State == proto.WorkRunFailed }):
		text = startText(v.Task)
	case back == nil:
		text = retryText(v)
	}
	if err := s.tell(v, "bt_tell_"+key, session, text); err != nil {
		return err
	}
	return s.sent(back)
}

// seated says a session of the bot's own on v still takes prompts.
func (s *Tasks) seated(v *view) bool {
	return slices.ContainsFunc(v.runs, func(r *Run) bool {
		return r.Kind == proto.WorkRunOwn && r.Session != "" && s.host.SessionOpen(r.Session)
	})
}

// goesOn are the workers that take up what was sent back, or on a retry the ones that failed.
func (s *Tasks) goesOn(v *view, back *Comment) []*line {
	lines := v.lines()
	for _, l := range lines {
		if l.branch != nil && v.barren(*l.branch) {
			l.branch = nil
		}
	}
	if back == nil {
		last := v.newest(func(r *Run) bool { return r.State == proto.WorkRunFailed })
		return slices.DeleteFunc(lines, func(l *line) bool { return last == nil || l.run != last })
	}
	branched := slices.DeleteFunc(slices.Clone(lines), func(l *line) bool { return l.branch == nil })
	if len(branched) > 0 {
		lines = branched
	} else {
		lines = lines[max(0, len(lines)-1):]
	}
	for _, l := range lines {
		for _, n := range back.Notes {
			if l.branch != nil && n.BranchID == l.branch.ID {
				l.notes = append(l.notes, n)
			}
		}
	}
	if strings.TrimSpace(back.Text) == "" {
		lines = slices.DeleteFunc(lines, func(l *line) bool { return len(l.notes) == 0 })
	}
	return lines
}

// barren says b is gone and nothing handed in was on it: pocketd removes the empty branch of a worker that died.
func (v *view) barren(b Branch) bool {
	if _, ok := placeOf(b); ok {
		return false
	}
	return !slices.ContainsFunc(v.handins, func(h *Handin) bool {
		return h.Facts != nil && slices.ContainsFunc(h.Facts.Branches, func(w proto.WorkBranch) bool { return w.ID == b.ID && len(w.Commits) > 0 })
	})
}

// resume has each line go on: in its worker's session, else by a new worker in its worktree or on its branch. None
// starts while one of them can't.
func (s *Tasks) resume(v *view, key string, back *Comment, lines []*line) error {
	for _, l := range lines {
		if l.open = l.run.Session != "" && s.host.SessionOpen(l.run.Session); l.open || l.branch == nil {
			continue
		}
		tree, branch, elsewhere, err := resumeAt(*l.branch)
		switch {
		case err != nil:
			return &blocked{proto.WorkReasonBranchGone, l.branch.Name, l.branch.Name}
		case elsewhere != "":
			return &blocked{proto.WorkReasonBranchElsewhere, elsewhere, l.branch.Name}
		}
		l.worktree, l.renewed = tree, branch
	}
	for _, l := range lines {
		id := key + "_" + l.run.ID
		if l.open {
			text := retryText(v)
			if back != nil {
				text = s.backText(v, back, l.notes)
			}
			if err := s.tellWorker(v, "bt_tell_"+id, l.run.Session, text); err != nil {
				return err
			}
			continue
		}
		if err := s.replace(v, id, back, l); err != nil {
			return err
		}
	}
	return nil
}

// replace starts a new worker where l's left off.
func (s *Tasks) replace(v *view, id string, back *Comment, l *line) error {
	parent, err := s.seat(v)
	if err != nil {
		return err
	}
	p := orch.DelegatePayload{OwnerThread: true, Agent: l.run.Agent, Title: l.run.ActorName, ClientRequestID: continuePrefix + id, Goal: v.GoalID, BotTask: v.ID, Started: true,
		Worktree: l.worktree, Branch: l.renewed}
	if d := delegationOf(v, l.run.Worker); d != nil {
		p.Model, p.Effort, p.Project, p.Brief = d.Model, d.Effort, d.HostProject, d.Brief
	}
	if hs := v.bot.WorkerHarnesses(); !slices.Contains(hs, p.Agent) {
		p.Agent, p.Model, p.Effort = hs[0], "", ""
	}
	if l.branch != nil {
		p.Project = cmp.Or(l.branch.Project, p.Project)
		p.Brief = s.continueText(v, back, l)
	} else {
		p.ClientRequestID = "bt_again_" + id
		if back != nil {
			p.Brief += "\n\n" + s.backText(v, back, back.Notes)
		}
	}
	return s.dispatch("bt_worker_"+id, orch.CmdDelegate, parent, p)
}

// back is what the owner sent back that hasn't gone out, nil for none.
func (s *Tasks) back(v *view) (*Comment, error) {
	cs, err := comments(s.store.DB(), v.ID, `kind = ? AND sent_at = 0 ORDER BY created_at DESC LIMIT 1`, proto.WorkCommentSendback)
	if err != nil || len(cs) == 0 {
		return nil, err
	}
	return &cs[0], nil
}

func (c *Comment) notes() []proto.WorkNote {
	if c == nil {
		return nil
	}
	return c.Notes
}

func (s *Tasks) sent(cs ...*Comment) error {
	return s.store.Tx(func(tx *orch.Tx) error {
		for _, c := range cs {
			if c == nil {
				continue
			}
			if _, err := tx.Exec(`UPDATE bot_task_comments SET sent_at = ? WHERE task_id = ? AND id = ?`, s.now().UnixMilli(), c.TaskID, c.ID); err != nil {
				return err
			}
		}
		return nil
	})
}

func (s *Tasks) remind(v *view, key string) error {
	session, err := s.seat(v)
	if err != nil {
		return err
	}
	return s.tell(v, "bt_remind_"+key, session, remindText(v.Task))
}

// halt ends v's active runs. A Home chat goes on: only the turn that is for v is stopped there.
func (s *Tasks) halt(v *view) {
	for _, r := range v.runs {
		if !r.Active() {
			continue
		}
		var err error
		switch {
		case r.Worker != "":
			if d := delegationOf(v, r.Worker); d != nil {
				err = s.dispatch("", orch.CmdDelegateCancel, d.ParentID, orch.TaskPayload{TaskID: d.TaskID})
			}
		case r.Session == "":
			r.State, r.EndedAt = proto.WorkRunStopped, v.now
		case s.store.IsHome(r.Session):
			err = s.dispatch("", orch.CmdTurnInterrupt, r.Session, orch.StopPayload{By: proto.StoppedByOwner})
		default:
			err = s.dispatch("", orch.CmdSessionStop, r.Session, orch.StopPayload{By: proto.StoppedByOwner})
		}
		if err != nil && orch.AsFailure(err).Code != orch.CodeConflict {
			log.Printf("bottask: stopping a run of %s: %v", v.ID, err)
		}
	}
	for _, session := range s.sessions(v) {
		if err := s.dispatch("", orch.CmdQueueCancelRefs, session, orch.EntryPayload{Ref: v.ID}); err != nil {
			log.Printf("bottask: withdrawing prompts of %s: %v", v.ID, err)
		}
	}
}

// launch opens the sessions of v's runs that have none: a run is written first, so one whose session opens as pocketd
// dies is found again by its key.
func (s *Tasks) launch(v *view) {
	for _, r := range v.runs {
		if r.State != proto.WorkRunStarting || r.Worker != "" || r.Session != "" {
			continue
		}
		start := Start{Bot: v.bot, Key: r.ID, Project: v.Project}
		var back *Comment
		var err error
		if r.Kind == proto.WorkRunReview {
			b := v.branch(r.BranchID)
			p, ok := placeOf(*b)
			if !ok {
				err = errBranchGone
			}
			start.Agent, start.ReviewOf, start.Project = r.Agent, p.head, b.Project
			start.Prompt = reviewText(v, *b, p)
		} else if back, err = s.back(v); err == nil {
			start.Prompt = s.firstText(v, back)
		}
		session := ""
		if err == nil {
			session, err = s.host.StartSession(context.Background(), start)
		}
		if err == nil {
			err = s.sent(back)
		}
		s.bind(v, r.ID, session, err)
	}
}

// bind gives a run the session it got, or what kept it from one, whatever became of its task meanwhile.
func (s *Tasks) bind(v *view, run, session string, failed error) {
	stopped := false
	err := s.store.Tx(func(tx *orch.Tx) error {
		rs, err := runs(tx, v.ID)
		if err != nil {
			return err
		}
		i := slices.IndexFunc(rs, func(r Run) bool { return r.ID == run })
		if i < 0 {
			stopped = true
			return nil
		}
		r := rs[i]
		stopped = r.State != proto.WorkRunStarting && r.Session == ""
		r.Session = session
		if failed != nil && !stopped {
			r.State, r.Error, r.EndedAt = proto.WorkRunFailed, failed.Error(), s.now().UnixMilli()
		}
		return putRun(tx, r)
	})
	if err != nil {
		log.Printf("bottask: a run of %s: %v", v.ID, err)
	}
	if stopped && session != "" {
		s.dispatch("", orch.CmdSessionStop, session, orch.StopPayload{By: proto.StoppedByOwner})
	}
	s.touch(v.ID)
}

// report tells the bot how a worker ended when the session that started it closed before it could.
func (s *Tasks) report(v *view) {
	if v.State != proto.WorkStateWorking && v.State != proto.WorkStateNeeds || v.pending {
		return
	}
	for _, r := range v.untold() {
		d := delegationOf(v, r.Worker)
		if d == nil || s.host.SessionOpen(d.ParentID) {
			continue
		}
		since := d.SettledAt
		if p, err := s.store.Session(d.ParentID); err == nil && p != nil {
			since = max(since, p.ClosedAt)
		}
		if wait := since + movedShown.Milliseconds() - v.now; wait > 0 {
			s.touchIn(time.Duration(wait+1)*time.Millisecond, v.ID)
			continue
		}
		session, err := s.seat(v)
		if err == nil {
			err = s.tell(v, "bt_report_"+d.TaskID, session, orch.WakeText([]orch.Delegation{*d}))
		}
		if err == nil {
			err = s.store.Tx(func(tx *orch.Tx) error {
				_, err := tx.Exec(`UPDATE bot_task_runs SET told = 1 WHERE id = ?`, r.ID)
				return err
			})
		}
		if err != nil {
			log.Printf("bottask: the report of %s for %s: %v", d.TaskID, v.ID, err)
		}
	}
}

// sendComments gives the bot what its owner wrote on v once the first of it is old enough, all in one turn. An idle
// task's go at once: others may wait for its place.
func (s *Tasks) sendComments(v *view) {
	cs, err := comments(s.store.DB(), v.ID, `kind = ? AND sent_at = 0 ORDER BY created_at, rowid`, proto.WorkCommentPlain)
	// One from before a Stop waits for the next: it must not start the work again.
	if err != nil || len(cs) == 0 || v.Reason == proto.WorkReasonStopped && cs[len(cs)-1].At < v.StateAt {
		return
	}
	if wait := cs[0].At + s.wait.Comments.Milliseconds() - v.now; wait > 0 && !v.idle {
		s.touchIn(time.Duration(wait+1)*time.Millisecond, v.ID)
		return
	}
	var at *Run
	if on := slices.DeleteFunc(v.active(), func(r *Run) bool { return r.Session == "" || !s.host.SessionOpen(r.Session) }); len(on) > 0 {
		at = on[len(on)-1]
	}
	if at == nil && v.bot.Paused {
		return
	}
	id, text := "bt_comment_"+v.ID+"_"+cs[0].ID, commentText(v.Task, cs)
	switch {
	case at != nil && at.Kind == proto.WorkRunWorker:
		err = s.tellWorker(v, id, at.Session, text, refComment)
	case at != nil && at.Kind == proto.WorkRunOwn:
		err = s.tell(v, id, at.Session, text, refComment)
	default:
		var session string
		if session, err = s.seat(v); err == nil {
			err = s.tell(v, id, session, text, refComment)
		}
	}
	if err == nil {
		ps := make([]*Comment, len(cs))
		for i := range cs {
			ps[i] = &cs[i]
		}
		err = s.sent(ps...)
	}
	if err != nil {
		log.Printf("bottask: comments on %s: %v", v.ID, err)
	}
}

// Front is what a turn of session, one of a bot's own, starts with: the approvals the bot hasn't heard of. It is read once.
func (s *Tasks) Front(session string) string {
	run, err := s.bots.RunOfAgent(session)
	if err != nil || run.Kind == botstore.KindWorker || run.Kind == botstore.KindReview {
		return ""
	}
	var lines []string
	err = s.store.Tx(func(tx *orch.Tx) error {
		ts, err := tasks(tx, `bot_id = ? AND owes LIKE ?`, run.BotID, owesTell+" %")
		for _, t := range ts {
			lines = append(lines, fmt.Sprintf("[Your owner approved your task %s, “%s”. Nothing is left to do on it.]", t.ID, t.Title))
			t.Owes = ""
			if err := putTask(tx, t); err != nil {
				return err
			}
		}
		return err
	})
	if err != nil {
		log.Printf("bottask: approvals for %s: %v", session, err)
		return ""
	}
	return strings.Join(lines, "\n")
}
