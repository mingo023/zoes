package bottask

import (
	"cmp"
	"errors"
	"fmt"
	"path/filepath"
	"slices"
	"strings"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// What bots and their workers do to tasks through their tools. session is the caller's.

// caller is who calls: a bot's run, with the open tasks its session is on now.
type caller struct {
	botstore.Run
	session string
	turn    int64
	home    bool
	tasks   []string
}

func (s *Tasks) caller(session string) (caller, error) {
	run, err := s.bots.RunOfAgent(session)
	if err != nil {
		return caller{}, refuse(orch.CodeForbidden, "Only a bot or its worker has tasks")
	}
	c := caller{Run: run, session: session, turn: s.store.LastTurn(session).ID, home: s.store.IsHome(session)}
	const open = `t.state NOT IN ('approved', 'closed') AND `
	add := func(where string, args ...any) {
		ids, err := all(s.store.DB(), func(row scanner) (id string, err error) { return id, row.Scan(&id) },
			`SELECT t.id FROM bot_tasks t WHERE `+where, args...)
		for _, id := range ids {
			if err == nil && !slices.Contains(c.tasks, id) {
				c.tasks = append(c.tasks, id)
			}
		}
	}
	switch {
	case run.Kind == botstore.KindWorker:
		add(open+`t.id = (SELECT bot_task FROM delegations WHERE child_id = ? AND bot_task != '' ORDER BY created_at DESC, rowid DESC LIMIT 1)`, session)
	case run.Kind == botstore.KindReview:
		// What it finds counts though its owner approved meanwhile.
		add(`t.state != 'closed' AND t.id IN (SELECT task_id FROM bot_task_runs WHERE session_id = ? OR id = ?)`, session, run.Automation)
	case !c.home:
		add(open+`t.id IN (SELECT task_id FROM bot_task_runs WHERE session_id = ? OR id = ?)`, session, run.Automation)
	default:
		add(open+`t.id IN (SELECT task_id FROM bot_task_runs WHERE session_id = ? AND turn = ? AND turn != 0)`, session, c.turn)
		prompted, _, err := s.store.Prompted(session, nil, c.turn-1, s.now())
		if err != nil {
			return c, err
		}
		for _, ref := range prompted[c.turn] {
			add(open+`(t.id = ? OR t.id = (SELECT bot_task FROM delegations WHERE task_id = ?))`, ref, ref)
		}
	}
	return c, nil
}

// pick is the task a call is about: the one it names, else the only one its session is on.
func (s *Tasks) pick(c caller, id string) (*view, error) {
	switch {
	case id == "" && len(c.tasks) == 0:
		return nil, refuse(orch.CodeNotFound, "You are on no task here. Name one with task, or open one with bot_task_open")
	case id == "" && len(c.tasks) > 1:
		return nil, refuse(orch.CodeInvalid, "Say which task with task: "+strings.Join(c.tasks, ", "))
	}
	v, err := s.read(cmp.Or(id, append(c.tasks, "")[0]))
	if err != nil {
		return nil, err
	}
	if v.BotID != c.BotID && !slices.Contains(c.tasks, v.ID) || (c.Kind == botstore.KindWorker || c.Kind == botstore.KindReview) && !slices.Contains(c.tasks, v.ID) {
		return nil, errNoTask
	}
	return v, nil
}

// run is the caller's run on v. One just opened can call before launch has written down its session, so its key counts.
func (c caller) run(v *view) *Run {
	return v.newest(func(r *Run) bool { return r.Session == c.session || !c.home && r.ID == c.Automation })
}

// answers refuses a caller that isn't the bot v is up to.
func (c caller) answers(v *view) error {
	if c.Kind == botstore.KindWorker || c.BotID != v.BotID {
		return refuse(orch.CodeForbidden, "Only the bot that answers for this task does that. End your turn with your report, and it hears of it")
	}
	return c.notReviewing()
}

func (c caller) notReviewing() error {
	if c.Kind == botstore.KindReview {
		return refuse(orch.CodeForbidden, "You give a second opinion. Record what you found with bot_task_findings, then end your turn")
	}
	return nil
}

// on is the caller's run on v, made for a Home chat's turn that has none.
func (s *Tasks) on(v *view, c caller) *Run {
	r := c.run(v)
	if r != nil && (!c.home || r.Round == v.Round) {
		r.Session = c.session
		if c.home && r.Worker == "" && !r.Active() {
			r.Turn, r.State, r.EndedAt = c.turn, proto.WorkRunWorking, 0
		}
		return r
	}
	r = v.ownRun()
	t := s.store.LastTurn(c.session)
	r.Session, r.State, r.Turn, r.LastTurn = c.session, proto.WorkRunWorking, c.turn, max(c.turn-1, 0)
	r.StartedAt = min(cmp.Or(t.StartedAt, v.now), v.now)
	if x, err := s.store.Session(c.session); err == nil && x != nil && x.Agent != "" {
		r.Agent = x.Agent
	}
	return r
}

// alter runs f on the task a call picks, again when the task moved under it.
func (s *Tasks) alter(session, id string, f func(*view, caller) error) (Task, error) {
	c, err := s.caller(session)
	if err != nil {
		return Task{}, err
	}
	for range 5 {
		v, err := s.pick(c, id)
		if err != nil {
			return Task{}, err
		}
		s.logRuns(v)
		if err := f(v, c); err != nil {
			return Task{}, err
		}
		if err := s.commit(v); err == nil {
			s.touch(v.ID)
			return v.Task, nil
		} else if !errors.Is(err, errMoved) {
			return Task{}, err
		}
	}
	return Task{}, refuse(orch.CodeConflict, "This task keeps changing. Try again")
}

// NewTask is a task a bot opens.
type NewTask struct {
	Title, Request string
	Criteria       []string
	Project        string // a path, "" for the bot's own
	GoalID         string // the goal it was opened with, "" to make one of Criteria
	RequestID      string // opens once
	HandOff        bool   // the work goes to another bot, which waits for no Start
}

// Open opens a task for work the caller's bot takes on in this turn.
func (s *Tasks) Open(session string, n NewTask) (Task, error) {
	c, err := s.caller(session)
	if err != nil {
		return Task{}, err
	}
	if c.Kind == botstore.KindWorker {
		return Task{}, refuse(orch.CodeForbidden, "A worker works on its bot's task and opens none")
	}
	if err := c.notReviewing(); err != nil {
		return Task{}, err
	}
	if !c.home && len(c.tasks) > 0 {
		return Task{}, refuse(orch.CodeConflict, "This session is for task "+c.tasks[0]+". Do the work as part of it")
	}
	if s.store.ForTicket(c.session) {
		return Task{}, refuse(orch.CodeConflict, "This turn is about a ticket, which opens no task. Do the work without one")
	}
	b, err := s.botFor(c.BotID)
	if err != nil {
		return Task{}, err
	}
	if n.Project, err = s.projectFor(b, n.Project); err != nil {
		return Task{}, err
	}
	return s.open(c, b, n, b.NewWork == botstore.NewWorkAsk)
}

// open opens a task of n, whose Project is an id by now.
func (s *Tasks) open(c caller, b botstore.Bot, n NewTask, asks bool) (Task, error) {
	n.Request = strings.TrimSpace(n.Request)
	if n.Request == "" {
		return Task{}, refuse(orch.CodeInvalid, "A task needs its request: what your owner asked for, in their words")
	}
	if len(n.Criteria) > proto.MaxWorkCriteria || slices.ContainsFunc(n.Criteria, func(c string) bool { return strings.TrimSpace(c) == "" }) {
		return Task{}, refuse(orch.CodeInvalid, fmt.Sprintf("criteria are at most %d, none empty", proto.MaxWorkCriteria))
	}
	now := s.now().UnixMilli()
	t := Opened(Task{ID: newID("bt_"), BotID: b.ID, Title: titleOf(cmp.Or(n.Title, n.Request)), Request: clip(n.Request, proto.MaxWorkText), Project: n.Project, GoalID: n.GoalID, Origin: proto.WorkOriginBot},
		b.Paused, asks, now)
	v := &view{Task: t, bot: b, now: now}
	run := s.on(v, c)
	opened := true
	err := s.store.Tx(func(tx *orch.Tx) error {
		r := proto.BotTaskRequest{BotID: b.ID, RequestID: "open_" + n.RequestID}
		if n.RequestID != "" {
			done, ok, err := answered(tx, r, "")
			if err != nil {
				return err
			}
			if ok {
				opened = false
				t, err = taskOf(tx, done.TaskID)
				return err
			}
		}
		if err := putNew(tx, &t, n.Criteria, v.byBot()); err != nil {
			return err
		}
		if err := putRun(tx, *run); err != nil {
			return err
		}
		if n.RequestID == "" {
			return nil
		}
		return s.answer(tx, r, "", proto.WorkDone{TaskID: t.ID})
	})
	if err == nil && opened {
		s.notify(b.ID, t.ID, proto.WorkSectionList)
		s.touch(t.ID)
	}
	return t, err
}

// ForWork is the task work the caller starts belongs to: the one it names, the one its session is on, or a new one of n.
// opened says it is new, for Drop when the work is refused. held says its owner still has to say Start.
func (s *Tasks) ForWork(session, id string, n NewTask) (t Task, opened, held bool, err error) {
	s.opening.Lock()
	defer s.opening.Unlock()
	c, err := s.caller(session)
	if err != nil {
		return t, false, false, err
	}
	if err := c.notReviewing(); err != nil {
		return t, false, false, err
	}
	if id != "" || len(c.tasks) == 1 {
		v, err := s.pick(c, id)
		if err != nil {
			return t, false, false, err
		}
		if !v.Open() {
			return t, false, false, refuse(orch.CodeConflict, "This task is "+v.State+". Open a new one, or leave botTask out")
		}
		return v.Task, false, v.State == proto.WorkStatePlanned, nil
	}
	if len(c.tasks) > 1 {
		// Workers of one turn that name no task are one piece of work, and the last opened is this turn's.
		v, err := s.read(c.tasks[len(c.tasks)-1])
		if err != nil {
			return t, false, false, err
		}
		return v.Task, false, v.State == proto.WorkStatePlanned, nil
	}
	if s.store.ForTicket(c.session) {
		return t, false, false, nil
	}
	b, err := s.botFor(c.BotID)
	if err != nil {
		return t, false, false, err
	}
	n.RequestID = ""
	// Where the work may run is orch's to say, and a hand-off names the other bot's project.
	if n.Project != "" && !n.HandOff {
		n.Project = s.projectAt(n.Project)
	} else {
		n.Project = b.Project
	}
	asks := b.NewWork == botstore.NewWorkAsk && !n.HandOff
	t, err = s.open(c, b, n, asks)
	return t, err == nil, asks, err
}

// OfGoal is the task goal is the criteria of, "" for none.
func (s *Tasks) OfGoal(goal string) (id string) {
	s.store.DB().QueryRow(`SELECT id FROM bot_tasks WHERE goal_id = ? AND goal_id != ''`, goal).Scan(&id)
	return id
}

// Drop takes back a task opened for work that was then refused.
func (s *Tasks) Drop(id string) error {
	err := s.store.Tx(func(tx *orch.Tx) error {
		t, err := taskOf(tx, id)
		if err != nil {
			return err
		}
		t.GoalID = "" // the goal was there before the task
		_, err = dropTask(tx, t)
		return err
	})
	if err == nil {
		s.notify("", "", proto.WorkSectionList)
	}
	return err
}

// Attach adds proof to the round under way. p has its Caption and either Name with data, URL, or Command and Output.
func (s *Tasks) Attach(session, id string, p proto.WorkProof, data []byte) (Task, error) {
	var kept string
	t, err := s.alter(session, id, func(v *view, c caller) error {
		if !v.Open() || v.State == proto.WorkStatePlanned {
			return refuse(orch.CodeConflict, "This task is "+v.State+", so it takes no proof")
		}
		if p.Name != "" && kept == "" {
			var err error
			if kept, err = s.bots.KeepFile(v.BotID, filepath.Base(p.Name), data); err != nil {
				return err
			}
			p.FileID, p.Size = kept, int64(len(data))
		}
		run := s.on(v, c)
		p.ID, p.Round, p.At = newID("bp_"), v.Round, v.now
		v.proofs = append(v.proofs, Proof{WorkProof: p, TaskID: v.ID, RunID: run.ID})
		return nil
	})
	if err != nil && kept != "" {
		s.bots.DropFile(s.botOf(session), kept)
	}
	return t, err
}

func (s *Tasks) botOf(session string) string {
	run, _ := s.bots.RunOfAgent(session)
	return run.BotID
}

// Submit hands a task in. It is To review once the caller's turn ends.
func (s *Tasks) Submit(session, id string, h Handin) (Task, error) {
	h.Summary = strings.TrimSpace(h.Summary)
	if h.Summary == "" {
		return Task{}, refuse(orch.CodeInvalid, "A hand-in needs a summary: what changed and why")
	}
	return s.alter(session, id, func(v *view, c caller) error {
		if err := c.answers(v); err != nil {
			return err
		}
		run := s.on(v, c)
		checks, err := s.sorted(v, h.Checks)
		if err != nil {
			return err
		}
		others := slices.ContainsFunc(v.active(), func(r *Run) bool { return r != run })
		if err := v.step(Event{Kind: evHandin, Active: others}); err != nil {
			return err
		}
		in := h
		in.ID, in.TaskID, in.Round, in.RunID, in.Checks, in.CreatedAt = newID("bh_"), v.ID, v.Round, run.ID, checks, v.now
		v.handins = append(v.handins, &in)
		return nil
	})
}

// sorted are a hand-in's checks tied to v's criteria, which it may name by id or by text.
func (s *Tasks) sorted(v *view, checks []proto.WorkCheck) ([]proto.WorkCheck, error) {
	criteria := s.criteria(v)
	out := slices.Clone(checks)
	for i := range out {
		k := &out[i]
		if k.Status != proto.WorkCheckPassed && k.Status != proto.WorkCheckFailed && k.Status != proto.WorkCheckUnchecked {
			return nil, refuse(orch.CodeInvalid, "A check's status is passed, failed or unchecked")
		}
		named := cmp.Or(k.Criterion, k.Text)
		k.Criterion, k.Text = "", named
		for _, c := range criteria {
			if c.ID == named || c.Text == named {
				k.Criterion, k.Text = c.ID, c.Text
			}
		}
		if k.Text == "" {
			return nil, refuse(orch.CodeInvalid, "A check names its criterion")
		}
	}
	return out, nil
}

// Nothing ends a task that came to nothing its owner needs to see.
func (s *Tasks) Nothing(session, id, reason string) (Task, error) {
	reason = strings.TrimSpace(reason)
	if reason == "" {
		return Task{}, refuse(orch.CodeInvalid, "Say why there is nothing to look at (reason)")
	}
	return s.alter(session, id, func(v *view, c caller) error {
		if err := c.answers(v); err != nil {
			return err
		}
		run := s.on(v, c)
		if slices.ContainsFunc(v.active(), func(r *Run) bool { return r != run }) {
			return refuse(orch.CodeConflict, "Another run of this task still works. End it once that is done")
		}
		return s.endQuietly(v, reason)
	})
}

func (s *Tasks) endQuietly(v *view, reason string) error {
	touched, err := s.touched(s.store.DB(), v)
	if err != nil {
		return err
	}
	if err := v.step(Event{Kind: evNothing, Text: clip(reason, 600), Touched: touched}); err != nil {
		return err
	}
	v.log(proto.WorkEventClosed, v.byBot(), proto.WorkEvent{Text: clip(reason, 600)})
	return nil
}

// Findings keeps what a second opinion found on the branch it reads.
func (s *Tasks) Findings(session string, fs []proto.WorkFinding) (Task, error) {
	return s.alter(session, "", func(v *view, c caller) error {
		run := c.run(v)
		if run == nil || run.Kind != proto.WorkRunReview {
			return refuse(orch.CodeForbidden, "Only a second opinion records findings")
		}
		b := v.branch(run.BranchID)
		if b == nil {
			return errNoTask
		}
		p, _ := placeOf(*b)
		for _, f := range fs {
			if f.Path == "" || f.Line < 1 || strings.TrimSpace(f.Text) == "" || f.Side != "old" && f.Side != "new" {
				return refuse(orch.CodeInvalid, "A finding has its path, its line from 1, its side (old or new) and its text")
			}
			f.ID, f.RunID, f.BranchID = newID("bf_"), run.ID, b.ID
			v.findings = append(v.findings, Finding{WorkFinding: f, TaskID: v.ID, Head: p.head, CreatedAt: v.now})
		}
		return nil
	})
}

// Read is a task as its bot or worker reads it.
func (s *Tasks) Read(session, id string) (string, error) {
	c, err := s.caller(session)
	if err != nil {
		return "", err
	}
	v, err := s.pick(c, id)
	if err != nil {
		return "", err
	}
	var b strings.Builder
	fmt.Fprintf(&b, "Task %s, “%s”, is %s, round %d.\n\n%s", v.ID, v.Title, Says(v.Task), v.Round, s.brief(v))
	if h := v.lastHandin(); h != nil {
		fmt.Fprintf(&b, "\n\nHanded in for round %d:\n%s", h.Round, h.Summary)
	}
	cs, err := comments(s.store.DB(), v.ID, `1 ORDER BY created_at, rowid`)
	if err != nil {
		return "", err
	}
	for _, x := range cs {
		who := map[string]string{proto.WorkCommentPlain: "Your owner commented", proto.WorkCommentSendback: "Your owner sent it back", proto.WorkCommentReply: "You answered"}[x.Kind]
		fmt.Fprintf(&b, "\n\n%s in round %d:\n%s", who, x.Round, x.Text)
		for _, n := range x.Notes {
			fmt.Fprintf(&b, "\n%s:%d %s", n.Path, n.Line, n.Text)
		}
	}
	return b.String(), nil
}

// Comment adds what the bot says on a task, once per id.
func (s *Tasks) Comment(session, task, id, text string) (Task, error) {
	if text = strings.TrimSpace(text); text == "" || len(text) > proto.MaxWorkText {
		return Task{}, refuse(orch.CodeInvalid, fmt.Sprintf("A comment has 1 to %d bytes", proto.MaxWorkText))
	}
	return s.alter(session, task, func(v *view, c caller) error {
		if err := c.answers(v); err != nil {
			return err
		}
		v.comments = append(v.comments, Comment{TaskID: v.ID, SentAt: v.now, WorkComment: proto.WorkComment{ID: cmp.Or(id, newID("said_")), Round: v.Round, Kind: proto.WorkCommentReply, Author: v.BotID, At: v.now, Text: text}})
		return nil
	})
}

// Said is the bot's quote of its owner's words on the task its turn is for: the task's id when one of them holds quote.
func (s *Tasks) Said(session, quote string) string {
	c, err := s.caller(session)
	if err != nil {
		return ""
	}
	flat := func(text string) string { return strings.ToLower(strings.Join(strings.Fields(text), " ")) }
	quote = flat(quote)
	for _, id := range c.tasks {
		cs, err := comments(s.store.DB(), id, `kind != ?`, proto.WorkCommentReply)
		if err != nil {
			continue
		}
		for _, x := range cs {
			words := x.Text
			for _, n := range x.Notes {
				words += "\n" + n.Text
			}
			if strings.Contains(flat(words), quote) {
				return id
			}
		}
	}
	return ""
}

// Workspace is the worktree of the caller's run, whose files it may attach; "" for none.
func (s *Tasks) Workspace(session string) string {
	if run, err := s.bots.RunOfAgent(session); err != nil || run.Kind != botstore.KindWorker {
		return ""
	}
	x, err := s.store.Session(session)
	if err != nil || x == nil {
		return ""
	}
	return x.Cwd
}
