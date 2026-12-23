package bottask

import (
	"cmp"
	"encoding/json"
	"errors"
	"log"
	"slices"
	"strconv"
	"strings"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

const (
	// resultShown is how long what a session did may still be unread.
	resultShown = 3 * time.Second
	// movedShown is how long a closing chat's queue may take to reach the chat that follows it.
	movedShown = 5 * time.Second

	refComment = "comment"
)

func (s *Tasks) touch(ids ...string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	for _, id := range ids {
		if _, on := s.looks[id]; on || id == "" {
			if on {
				s.looks[id] = true
			}
			continue
		}
		s.looks[id] = false
		go func() {
			for {
				s.look(id)
				s.mu.Lock()
				if !s.looks[id] {
					delete(s.looks, id)
					s.mu.Unlock()
					return
				}
				s.looks[id] = false
				s.mu.Unlock()
			}
		}()
	}
}

func (s *Tasks) touchIn(d time.Duration, id string) {
	time.AfterFunc(d, func() { s.touch(id) })
}

func (s *Tasks) stopped() bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.done
}

func (s *Tasks) skips(id string) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.done || slices.Contains(s.held, id) || s.merges[id] != nil
}

// Decides from what is there now, so a missed or repeated look changes nothing.
func (s *Tasks) look(id string) {
	if s.skips(id) {
		return
	}
	v, err := s.read(id)
	if err != nil {
		if !errors.Is(err, errNoTask) {
			log.Printf("bottask: %s: %v", id, err)
		}
		return
	}
	s.decide(v)
	if err := s.commit(v); err != nil {
		if errors.Is(err, errMoved) {
			s.touchIn(50*time.Millisecond, id)
		} else if !errors.Is(err, errNoTask) {
			log.Printf("bottask: %s: %v", id, err)
		}
		return
	}
	s.pay(v)
	if v.lookAgainIn > 0 {
		s.touchIn(v.lookAgainIn, id)
	}
}

func (s *Tasks) read(id string) (*view, error) {
	v, err := load(s.store.DB(), id, s.now().UnixMilli())
	if err != nil {
		return nil, err
	}
	if v.bot, err = s.bot(v.BotID); err != nil {
		return nil, err
	}
	return v, s.observe(v)
}

func (s *Tasks) commit(v *view) error {
	var files []string
	if err := s.store.Tx(func(tx *orch.Tx) (err error) {
		if s.merging(v.ID) != nil {
			return errMoved
		}
		files, err = v.write(tx)
		return err
	}); err != nil {
		return err
	}
	for _, f := range files {
		s.bots.DropFile(v.BotID, f)
	}
	s.changed(v)
	return nil
}

func (s *Tasks) changed(v *view) {
	if len(v.sections) > 0 {
		s.notify(v.BotID, v.ID, v.sections...)
	}
	s.requeued(v)
	if v.State != v.was.State || v.Reason != v.was.Reason {
		s.pump(v.BotID)
	}
}

func (s *Tasks) observe(v *view) error {
	var err error
	if v.workers, err = s.store.Delegations(ofTask+` ORDER BY created_at, rowid`, v.ID); err != nil {
		return err
	}
	refs := []string{v.ID}
	for _, d := range v.workers {
		refs = append(refs, d.TaskID)
		s.observeWorker(v, d)
	}
	roundAt, err := s.roundAt(v)
	if err != nil {
		return err
	}
	for _, session := range s.sessions(v) {
		if err := s.observeSession(v, session, refs, roundAt); err != nil {
			return err
		}
	}
	for _, r := range v.runs {
		if r.Active() {
			if err := s.observeAsks(v, r); err != nil {
				return err
			}
		}
	}
	for _, r := range v.runs {
		if r.Kind == proto.WorkRunWorker && r.Session != "" && (r.Active() || r.BranchID == "" || s.ended(v, r)) {
			s.observeBranch(v, r)
		}
	}
	return nil
}

func delegationOf(v *view, id string) *orch.Delegation {
	for i := range v.workers {
		if v.workers[i].TaskID == id {
			return &v.workers[i]
		}
	}
	return nil
}

const continuePrefix = "bt_continue_"

func (s *Tasks) observeWorker(v *view, d orch.Delegation) {
	i := slices.IndexFunc(v.runs, func(r *Run) bool { return r.DelegationID == d.TaskID })
	if i < 0 {
		r := &Run{ID: newID("br_"), TaskID: v.ID, Round: v.Round, Kind: proto.WorkRunWorker, Actor: d.Title, ActorName: d.Title, Agent: d.Agent, DelegationID: d.TaskID,
			Continued: strings.HasPrefix(d.ClientRequestID, continuePrefix), StartedAt: d.CreatedAt}
		if !d.AwaitsStart && len(runsIn(v, cmp.Or(d.ChildID, d.TaskID))) == 0 && d.CreatedAt > v.StateAt {
			v.fresh, v.freshWork = true, true
		}
		if d.Home() {
			r.Kind, r.Actor, r.ActorName = proto.WorkRunHandoff, d.BotID, d.BotID
			if b, err := s.bots.Bot(d.BotID); err == nil {
				r.ActorName, r.Agent = b.Name, b.Harness()
			}
		}
		i, v.runs = len(v.runs), append(v.runs, r)
	}
	r := v.runs[i]
	if r.Session == "" && d.ChildID != "" {
		r.LastTurn = s.store.TurnAt(d.ChildID, d.CreatedAt-1)
	}
	r.Session, r.Report, r.Error, r.EndedAt = d.ChildID, d.Summary, d.Error, d.SettledAt
	r.Told = r.Told || d.Terminal() && !d.Undelivered()
	switch d.Status {
	case orch.TaskQueued, orch.TaskStarting:
		r.State = proto.WorkRunStarting
	case orch.TaskWorking:
		r.State = proto.WorkRunWorking
	case orch.TaskCompleted:
		r.State = proto.WorkRunDone
	case orch.TaskFailed:
		r.State = proto.WorkRunFailed
	case orch.TaskCancelled:
		r.State = proto.WorkRunStopped
		if d.Lost {
			r.State, r.Error = proto.WorkRunFailed, cmp.Or(d.Error, "The session was closed")
		}
	}
}

func (s *Tasks) sessions(v *view) []string {
	var out []string
	add := func(id string) {
		if id != "" && !slices.Contains(out, id) {
			out = append(out, id)
		}
	}
	for _, r := range v.runs {
		add(r.Session)
	}
	for _, d := range v.workers {
		add(d.ParentID)
	}
	if v.State != proto.WorkStatePlanned {
		add(s.homeOf(v.BotID))
	}
	return out
}

func (s *Tasks) homeOf(bot string) string {
	chats, err := s.store.HomeChats(bot)
	if err != nil || len(chats) == 0 {
		return ""
	}
	return chats[len(chats)-1].ID
}

func (s *Tasks) roundAt(v *view) (int64, error) {
	if v.Round < 2 {
		return 0, nil
	}
	cs, err := comments(s.store.DB(), v.ID, `kind = ? AND round = ? ORDER BY created_at DESC LIMIT 1`, proto.WorkCommentSendback, v.Round-1)
	if err != nil || len(cs) == 0 {
		return 0, err
	}
	return cs[0].At, nil
}

func runsIn(v *view, session string) []*Run {
	return slices.DeleteFunc(slices.Clone(v.runs), func(r *Run) bool { return r.Session != session })
}

func (s *Tasks) observeSession(v *view, session string, refs []string, roundAt int64) error {
	in := runsIn(v, session)
	home := s.store.HomeOf(session)
	var after int64
	for _, r := range in {
		after = max(after, r.LastTurn)
	}
	if len(in) == 0 {
		if home != v.BotID && !s.botsOwn(v, session) {
			return nil
		}
		after = s.store.TurnAt(session, v.CreatedAt-1)
	}
	// Every prompt to a session of the task's own is about the task; elsewhere only one that names it.
	of := refs
	if home == "" && len(in) > 0 {
		of = nil
	}
	prompted, waiting, err := s.store.Prompted(session, of, after, s.now())
	if err != nil {
		return err
	}
	v.promptPending = v.promptPending || waiting
	turns, err := s.store.TurnsAfter(session, after)
	if err != nil {
		return err
	}
	for _, t := range turns {
		said, sent := prompted[t.ID]
		if of != nil && !sent && !slices.ContainsFunc(in, func(r *Run) bool { return r.Turn == t.ID }) {
			continue
		}
		ours := slices.ContainsFunc(said, func(r string) bool { return r == refComment || slices.Contains(refs, r) })
		if sent && !ours && t.StartedAt > v.StateAt {
			// The owner's own word to a session gets waiting work going; in review only the bot's does.
			v.fresh = true
			v.freshWork = v.freshWork || slices.Contains(said, orch.RefFollowUp)
		}
		s.observeTurn(v, session, t, said, roundAt)
	}
	for _, r := range runsIn(v, session) {
		if r.DelegationID == "" && r.State == proto.WorkRunStarting {
			s.observeStart(v, r, waiting)
		}
	}
	return nil
}

func (s *Tasks) botsOwn(v *view, session string) bool {
	run, err := s.bots.RunOfAgent(session)
	return err == nil && run.BotID == v.BotID && run.Kind != botstore.KindWorker
}

func (s *Tasks) observeTurn(v *view, session string, t orch.Turn, refs []string, roundAt int64) {
	v.StartFailsInARow = 0
	end := cmp.Or(t.EndedAt, v.now)
	var r *Run
	for _, x := range runsIn(v, session) {
		if x.StartedAt <= end || x.Turn == t.ID {
			r = x
		}
	}
	own := r == nil || r.Kind == proto.WorkRunOwn
	if r == nil || own && r.Round < v.Round && t.StartedAt >= roundAt {
		r = &Run{ID: newID("br_"), TaskID: v.ID, Round: v.Round, Kind: proto.WorkRunOwn, Actor: v.BotID, ActorName: v.bot.Name, Agent: v.bot.Harness(), Session: session, StartedAt: t.StartedAt}
		if x, err := s.store.Session(session); err == nil && x != nil && x.Agent != "" {
			r.Agent = x.Agent
		}
		v.runs = append(v.runs, r)
	}
	if t.EndedAt == 0 {
		if r.DelegationID == "" {
			r.State, r.EndedAt = proto.WorkRunWorking, 0
		}
		return
	}
	usage, written := s.store.TurnResult(session, t)
	if !written && v.now-t.EndedAt < resultShown.Milliseconds() {
		v.lookAgainIn = 200 * time.Millisecond
		return
	}
	reply := s.store.TurnReply(session, t.ID)
	if slices.Contains(refs, refComment) && reply != "" {
		v.comments = append(v.comments, Comment{TaskID: v.ID, SentAt: v.now, WorkComment: proto.WorkComment{ID: "reply_" + strconv.FormatInt(t.ID, 10), Round: v.Round,
			Kind: proto.WorkCommentReply, Author: v.BotID, Text: reply, At: t.EndedAt}})
	}
	if r.DelegationID == "" && s.store.Holds(session, s.now()) && s.store.LastTurn(session).ID == t.ID {
		r.State, r.EndedAt = proto.WorkRunWorking, 0
		return
	}
	r.LastTurn = t.ID
	r.WorkedMs += t.EndedAt - t.StartedAt - s.store.Waited(session, t.StartedAt, t.EndedAt)
	r.Usage = plus(r.Usage, usage)
	if r.DelegationID != "" {
		return
	}
	r.Report, r.EndedAt, r.Error, r.State = reply, t.EndedAt, "", proto.WorkRunDone
	switch t.State {
	case "failed":
		r.State, r.Error = proto.WorkRunFailed, cmp.Or(t.Error, "The turn failed")
	case "interrupted":
		r.State = proto.WorkRunStopped
	case "cancelled":
		r.State = proto.WorkRunStopped
		if !s.store.CloseAsked(session) {
			r.State, r.Error = proto.WorkRunFailed, cmp.Or(t.Error, "The session was closed")
		}
	}
}

func plus(a, b *proto.TurnUsage) *proto.TurnUsage {
	switch {
	case b == nil:
		return a
	case a == nil:
		return b
	}
	return &proto.TurnUsage{InputTokens: a.InputTokens + b.InputTokens, OutputTokens: a.OutputTokens + b.OutputTokens, CacheReadTokens: a.CacheReadTokens + b.CacheReadTokens}
}

func (s *Tasks) observeStart(v *view, r *Run, waiting bool) {
	open := r.Session != "" && s.host.SessionOpen(r.Session)
	if waiting || open && v.now-r.StartedAt < s.wait.FirstPromptTimeout.Milliseconds() {
		return
	}
	if held := s.store.Holds(r.Session, s.now()); held {
		return
	}
	r.State, r.EndedAt, r.Error = proto.WorkRunFailed, v.now, "The session never took its prompt"
	if !open {
		r.Error = "The session closed before it started"
	}
}

func (s *Tasks) observeAsks(v *view, r *Run) error {
	if r.Session == "" {
		return nil
	}
	open, err := s.store.Requests(r.Session, "open")
	if err != nil || len(open) == 0 {
		return err
	}
	if r.DelegationID == "" && r.State != proto.WorkRunWorking {
		return nil
	}
	for _, q := range open {
		// A Start card asks about new work, not about the turn it is shown in.
		var about struct{ TaskID string }
		if json.Unmarshal(q.Payload, &about); about.TaskID != "" {
			continue
		}
		r.State = proto.WorkRunAsking
		v.asks = append(v.asks, ask{r, q})
	}
	return nil
}

func (s *Tasks) ended(v *view, r *Run) bool {
	i := slices.IndexFunc(v.wasRuns, func(w Run) bool { return w.ID == r.ID })
	return r.EndedAt != 0 && (i < 0 || v.wasRuns[i].EndedAt != r.EndedAt)
}

// pocketd renames the branch and its worktree once it knows what the work is.
func (s *Tasks) observeBranch(v *view, r *Run) {
	d := delegationOf(v, r.DelegationID)
	if d == nil || d.Isolation != "worktree" {
		return
	}
	x, err := s.store.Session(r.Session)
	if err != nil || x == nil {
		return
	}
	name := checkedOut(x.Cwd)
	if name == "" {
		return
	}
	b := v.branch(r.BranchID)
	project := s.checkoutOf(cmp.Or(d.HostProject, x.Project))
	if b == nil {
		if i := slices.IndexFunc(v.branches, func(b *Branch) bool { return b.Tree == x.Cwd || b.Project == project && b.Name == name }); i >= 0 {
			b = v.branches[i]
		} else {
			b = &Branch{ID: newID("bb_"), TaskID: v.ID, Project: project, Base: startOf(x.Cwd, name)}
			v.branches = append(v.branches, b)
		}
		r.BranchID = b.ID
	}
	b.Tree, b.Name = x.Cwd, name
	if d.PR != (proto.PRRef{}) {
		b.PR = d.PR
	}
	if v.ProjectID == "" {
		v.ProjectID = s.projectAt(project)
	}
}

func (s *Tasks) projectAt(path string) string {
	for _, p := range s.host.ProjectList() {
		if p.Path == path {
			return p.ID
		}
	}
	return ""
}

func (s *Tasks) checkoutOf(project string) string {
	for _, p := range s.host.ProjectList() {
		if p.Path == project || p.Name == project {
			return p.Path
		}
	}
	return project
}
