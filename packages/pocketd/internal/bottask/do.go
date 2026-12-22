package bottask

import (
	"context"
	"crypto/sha256"
	"database/sql"
	"encoding/hex"
	"encoding/json"
	"errors"
	"log"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/launch"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// requestsKept is how long a request id answers with what it did.
const requestsKept = 7 * 24 * time.Hour

// Do runs r once per bot and RequestID: the check of what it was decided on, its change and its answer are one write.
func (s *Tasks) Do(ctx context.Context, r proto.BotTaskRequest) (proto.WorkDone, error) {
	b, err := s.botFor(r.BotID)
	if err != nil {
		return proto.WorkDone{}, err
	}
	if r.RequestID == "" {
		return proto.WorkDone{}, refuse(orch.CodeInvalid, "A change needs a request id")
	}
	if away := []string{"bottask.close", "bottask.reopen", "bottask.approve", "bottask.delete"}; b.RunsOn != "" && !slices.Contains(away, r.Type) {
		return proto.WorkDone{}, refuse(orch.CodeUnavailable, "This bot runs on another computer now. Start new work there")
	}
	hash := hashOf(r)
	if done, ok, err := answered(s.store.DB(), r, hash); ok || err != nil {
		return done, err
	}
	if r.Type == "bottask.create" {
		return s.create(b, r, hash)
	}
	for range 5 {
		done, err := s.change(ctx, r, hash)
		if !errors.Is(err, errMoved) {
			return done, err
		}
	}
	return proto.WorkDone{}, refuse(orch.CodeConflict, "This task keeps changing. Try again")
}

// bot is bot id with its queue's hold as its pause: on a host it runs on for another computer, that is its owner's pause.
func (s *Tasks) bot(id string) (botstore.Bot, error) {
	b, err := s.bots.Bot(id)
	b.Paused = b.Paused || b.QueueHeld
	return b, err
}

func (s *Tasks) botFor(id string) (botstore.Bot, error) {
	b, err := s.bot(id)
	if errors.Is(err, botstore.ErrUnknown) {
		return b, refuse(botstore.CodeUnknownBot, "This bot no longer exists")
	}
	return b, err
}

func hashOf(r proto.BotTaskRequest) string {
	r.ID = ""
	body, _ := json.Marshal(r)
	sum := sha256.Sum256(body)
	return hex.EncodeToString(sum[:])
}

func answered(q querier, r proto.BotTaskRequest, hash string) (done proto.WorkDone, ok bool, err error) {
	var was, result string
	err = q.QueryRow(`SELECT hash, result FROM bot_task_requests WHERE bot_id = ? AND id = ?`, r.BotID, r.RequestID).Scan(&was, &result)
	switch {
	case errors.Is(err, sql.ErrNoRows):
		return done, false, nil
	case err != nil:
		return done, false, err
	case was != hash:
		return done, false, refuse(orch.CodeInvalid, "This request id was already used with a different request")
	}
	err = json.Unmarshal([]byte(result), &done)
	done.ID = r.ID
	return done, err == nil, err
}

func (s *Tasks) answer(tx *orch.Tx, r proto.BotTaskRequest, hash string, done proto.WorkDone) error {
	now := s.now().UnixMilli()
	if _, err := tx.Exec(`DELETE FROM bot_task_requests WHERE at < ?`, now-requestsKept.Milliseconds()); err != nil {
		return err
	}
	_, err := tx.Exec(`INSERT INTO bot_task_requests (bot_id, id, hash, result, at) VALUES (?, ?, ?, ?, ?)`, r.BotID, r.RequestID, hash, asJSON(done), now)
	return err
}

// projectFor is the id of the project a task of b is for, given by its path as delegations have it, or b's own for "".
func (s *Tasks) projectFor(b botstore.Bot, path string) (string, error) {
	id := b.Project
	if path != "" {
		id = s.projectAt(path)
	}
	switch {
	case path != "" && id == "":
		return "", refuse(orch.CodeInvalid, "This project is no longer in Zoes")
	case id != "" && len(b.Projects) > 0 && !slices.Contains(b.Projects, id):
		return "", refuse(orch.CodeInvalid, b.Name+" doesn't work in this project")
	}
	return id, nil
}

func (s *Tasks) create(b botstore.Bot, r proto.BotTaskRequest, hash string) (proto.WorkDone, error) {
	project, err := s.projectFor(b, r.Project)
	if err != nil {
		return proto.WorkDone{}, err
	}
	t := Task{ID: newID("bt_"), BotID: b.ID, Title: titleOf(r.Text), Request: strings.TrimSpace(r.Text), Project: project, Origin: proto.WorkOriginOwner}
	if r.SuggestionID != "" {
		t.Origin, t.OriginID = proto.WorkOriginSuggestion, r.SuggestionID
	}
	for _, id := range r.FileIDs {
		path, err := s.bots.FilePath(b.ID, id)
		if err != nil {
			return proto.WorkDone{}, refuse(orch.CodeInvalid, "A file of this task didn't arrive. Add it again")
		}
		t.Files = append(t.Files, proto.WorkFile{FileID: id, Name: filepath.Base(path), Path: path})
	}
	now := s.now().UnixMilli()
	t = Opened(t, b.Paused, false, now)
	var done proto.WorkDone
	fresh := false
	err = s.store.Tx(func(tx *orch.Tx) error {
		was, ok, err := answered(tx, r, hash)
		if done = was; ok || err != nil {
			return err
		}
		fresh = true
		if err := tx.QueryRow(`SELECT COALESCE(MAX(queue_ord), 0) + 1 FROM bot_tasks WHERE bot_id = ?`, b.ID).Scan(&t.QueueOrd); err != nil {
			return err
		}
		if err := putNew(tx, &t, r.Criteria, byOwner); err != nil {
			return err
		}
		if err := logEvent(tx, t, proto.WorkEvent{Kind: proto.WorkEventQueued, Actor: byZoes, At: now}); err != nil {
			return err
		}
		row, err := s.rowIn(tx, t)
		if err != nil {
			return err
		}
		done = proto.NewWorkDone(r.ID, b.ID, t.ID, &row)
		return s.answer(tx, r, hash, done)
	})
	if err != nil || !fresh {
		return done, err
	}
	if r.SuggestionID != "" {
		if err := s.bots.DismissSuggestion(b.ID, r.SuggestionID); err != nil {
			log.Printf("bottask: suggestion %s: %v", r.SuggestionID, err)
		}
	}
	s.notify(b.ID, "", proto.WorkSectionList)
	s.pump(b.ID)
	return done, nil
}

// putNew writes a task just opened, with a goal beneath it for its criteria.
func putNew(tx *orch.Tx, t *Task, criteria []string, by proto.WorkActor) error {
	if len(criteria) > 0 && t.GoalID == "" {
		g := orch.Goal{ID: "goal_" + t.ID, Owner: t.BotID, Text: t.Title, State: orch.GoalOpen, Attempts: []orch.Attempt{}, History: []orch.GoalEvent{}, CreatedAt: t.CreatedAt, UpdatedAt: t.CreatedAt}
		for i, c := range criteria {
			g.Criteria = append(g.Criteria, orch.Criterion{ID: criterionID(i), Text: strings.TrimSpace(c)})
		}
		if err := tx.PutGoal(g); err != nil {
			return err
		}
		t.GoalID = g.ID
	}
	if err := putTask(tx, *t); err != nil {
		return err
	}
	return logEvent(tx, *t, proto.WorkEvent{Kind: proto.WorkEventOpened, Actor: by, At: t.CreatedAt, Text: clip(t.Request, 600)})
}

// titleOf is the first line of what was asked, cut to a title.
func titleOf(text string) string {
	line, _, _ := strings.Cut(strings.TrimSpace(text), "\n")
	return clip(line, 120)
}

// change runs every verb but create on the task as it is now.
func (s *Tasks) change(ctx context.Context, r proto.BotTaskRequest, hash string) (proto.WorkDone, error) {
	v, err := s.read(r.TaskID)
	if err != nil {
		return proto.WorkDone{}, err
	}
	if v.BotID != r.BotID {
		return proto.WorkDone{}, errNoTask
	}
	s.logRuns(v)
	warned := r.RunsRevision != "" && (r.Type == "bottask.stop" || r.Type == "bottask.close")
	if r.Revision != "" && r.Revision != s.revision(v) || warned && r.RunsRevision != s.runsNow(ctx, v) {
		return proto.WorkDone{}, refuse(proto.CodeStale, "This task changed since you read it. Look at it again, then decide")
	}
	after, err := s.verb(ctx, v, r)
	if err != nil {
		return proto.WorkDone{}, err
	}
	var done proto.WorkDone
	var files []string
	replayed := false
	err = s.store.Tx(func(tx *orch.Tx) error {
		was, ok, err := answered(tx, r, hash)
		if done, replayed = was, ok; ok || err != nil {
			return err
		}
		if files, err = v.write(tx); err != nil {
			return err
		}
		if after != nil {
			if err := after(tx); err != nil {
				return err
			}
		}
		done = proto.NewWorkDone(r.ID, r.BotID, v.ID, nil)
		if r.Type != "bottask.delete" {
			now, err := taskOf(tx, v.ID)
			if err != nil {
				return err
			}
			row, err := s.rowIn(tx, now)
			if err != nil {
				return err
			}
			done.Row = &row
		}
		return s.answer(tx, r, hash, done)
	})
	if err != nil || replayed {
		return done, err
	}
	for _, f := range files {
		s.bots.DropFile(v.BotID, f)
	}
	if r.Type == "bottask.move" || r.Type == "bottask.delete" {
		s.notify(v.BotID, "", proto.WorkSectionList)
	}
	s.changed(v)
	s.touch(v.ID)
	return done, nil
}

// verb steps v as r asks. after is what else goes in the same write, nil for nothing.
func (s *Tasks) verb(ctx context.Context, v *view, r proto.BotTaskRequest) (after func(*orch.Tx) error, err error) {
	say := func(kind, text string) { v.log(kind, byOwner, proto.WorkEvent{Text: clip(text, 600)}) }
	switch r.Type {
	case "bottask.start":
		if err := v.step(Event{Kind: evStart}); err != nil {
			return nil, err
		}
		say(proto.WorkEventStarted, "")
	case "bottask.move":
		if err := v.step(Event{Kind: evMove}); err != nil {
			return nil, err
		}
		return func(tx *orch.Tx) error { return move(tx, v.Task, *r.Before) }, nil
	case "bottask.approve":
		if err := v.step(Event{Kind: evApprove}); err != nil {
			return nil, err
		}
		say(proto.WorkEventApproved, "")
	case "bottask.sendback":
		return s.sendBack(v, r)
	case "bottask.comment":
		if err := v.step(Event{Kind: evComment}); err != nil {
			return nil, err
		}
		v.comments = append(v.comments, Comment{TaskID: v.ID, WorkComment: proto.WorkComment{ID: r.RequestID, Round: v.Round, Kind: proto.WorkCommentPlain, Author: proto.WorkActorOwner, At: v.now, Text: r.Text}})
		say(proto.WorkEventCommented, r.Text)
	case "bottask.stop":
		if err := v.step(Event{Kind: evStop, Active: v.busy()}); err != nil {
			return nil, err
		}
		say(proto.WorkEventStopped, "")
	case "bottask.close":
		if err := v.step(Event{Kind: evClose}); err != nil {
			return nil, err
		}
		say(proto.WorkEventClosed, "")
	case "bottask.reopen":
		h := v.handed()
		if err := v.step(Event{Kind: evReopen, Handed: h != nil}); err != nil {
			return nil, err
		}
		if h != nil && h.Facts == nil {
			h.Facts = s.facts(v)
			h.Checks = s.vouch(v, h.Checks)
		}
		say(proto.WorkEventReopened, "")
	case "bottask.retry":
		if err := v.step(Event{Kind: evRetry}); err != nil {
			return nil, err
		}
		say(proto.WorkEventStarted, "")
	case "bottask.delete":
		return nil, v.step(Event{Kind: evDelete})
	case "bottask.review":
		b := v.branch(r.BranchID)
		if b == nil {
			return nil, refuse(orch.CodeNotFound, "This branch is none of the task's")
		}
		if !launch.CanRunBots(r.Agent) {
			return nil, refuse(orch.CodeInvalid, "This agent can't give a second opinion")
		}
		if err := v.step(Event{Kind: evReview, Diff: changed(*b)}); err != nil {
			return nil, err
		}
		v.runs = append(v.runs, &Run{ID: newID("br_"), TaskID: v.ID, Round: v.Round, Kind: proto.WorkRunReview, Actor: r.Agent, ActorName: "Second opinion", Agent: r.Agent, BranchID: b.ID,
			State: proto.WorkRunStarting, StartedAt: v.now})
		s.logRuns(v)
	case "bottask.merge":
		return nil, s.merge(ctx, v, r)
	default:
		return nil, refuse(orch.CodeInvalid, "Unknown request "+r.Type)
	}
	return nil, nil
}

func (s *Tasks) sendBack(v *view, r proto.BotTaskRequest) (after func(*orch.Tx) error, err error) {
	for _, n := range r.Notes {
		if v.branch(n.BranchID) == nil {
			return nil, refuse(orch.CodeInvalid, "A note is on a branch that is none of the task's")
		}
	}
	round := v.Round
	if err := v.step(Event{Kind: evSendback}); err != nil {
		return nil, err
	}
	for _, b := range v.branches {
		if p, ok := placeOf(*b); ok {
			b.Returned = p.head
		}
	}
	v.comments = append(v.comments, Comment{TaskID: v.ID, WorkComment: proto.WorkComment{ID: r.RequestID, Round: round, Kind: proto.WorkCommentSendback, Author: proto.WorkActorOwner, At: v.now, Text: r.Text, Notes: r.Notes}})
	text := r.Text
	if strings.TrimSpace(text) == "" {
		text = r.Notes[0].Text
	}
	v.log(proto.WorkEventSentBack, byOwner, proto.WorkEvent{Round: round, Text: clip(text, 600)})
	if v.State != proto.WorkStatePlanned {
		return nil, nil
	}
	return func(tx *orch.Tx) error {
		line, err := queue(tx, v.BotID)
		if err != nil {
			return err
		}
		return requeue(tx, append([]string{v.ID}, line...))
	}, nil
}

// queue is the bot's planned tasks that wait their turn, in order.
func queue(q querier, bot string) ([]string, error) {
	return all(q, func(row scanner) (id string, err error) { return id, row.Scan(&id) },
		`SELECT id FROM bot_tasks WHERE bot_id = ? AND state = ? AND queue_ord IS NOT NULL ORDER BY queue_ord, id`, bot, proto.WorkStatePlanned)
}

func requeue(tx *orch.Tx, ids []string) error {
	for i, id := range ids {
		if _, err := tx.Exec(`UPDATE bot_tasks SET queue_ord = ? WHERE id = ?`, i+1, id); err != nil {
			return err
		}
	}
	return nil
}

func move(tx *orch.Tx, t Task, before string) error {
	ids, err := queue(tx, t.BotID)
	if err != nil {
		return err
	}
	ids = slices.DeleteFunc(ids, func(id string) bool { return id == t.ID })
	at := len(ids)
	if before != "" {
		if at = slices.Index(ids, before); at < 0 {
			return refuse(orch.CodeConflict, "The task to go before isn't waiting any more")
		}
	}
	return requeue(tx, slices.Insert(ids, at, t.ID))
}

// revision names what an owner decides on: v's round, state and last hand-in, and where its branches are.
func (s *Tasks) revision(v *view) string {
	h := sha256.New()
	id := ""
	if last := v.lastHandin(); last != nil {
		id = last.ID
	}
	parts := []string{v.State, id, strconv.Itoa(v.Round)}
	var heads []string
	for _, b := range v.branches {
		p, _ := placeOf(*b)
		heads = append(heads, b.ID+" "+p.head)
	}
	slices.Sort(heads)
	h.Write([]byte(strings.Join(append(parts, heads...), "\x00")))
	return hex.EncodeToString(h.Sum(nil))
}

// unlanded is how many commits of b the mainline lacks, as its owner is told.
func unlanded(b Branch, pr *proto.WorkPRState) int {
	if pr != nil && pr.State == "MERGED" { // git can't tell a squash merge
		return 0
	}
	return unmerged(b)
}

// runsRevision names what Stop and Close warn about: the active runs, and left, each branch's unlanded commits.
func runsRevision(v *view, left map[string]int) string {
	var parts []string
	for _, r := range v.runs {
		if r.Active() {
			parts = append(parts, r.ID)
		}
	}
	for id, n := range left {
		if n > 0 {
			parts = append(parts, id+" "+strconv.Itoa(n))
		}
	}
	slices.Sort(parts)
	sum := sha256.Sum256([]byte(strings.Join(parts, "\x00")))
	return hex.EncodeToString(sum[:])
}

func (s *Tasks) runsNow(ctx context.Context, v *view) string {
	left := map[string]int{}
	for _, b := range v.branches {
		left[b.ID] = unlanded(*b, s.prOf(ctx, *b))
	}
	return runsRevision(v, left)
}

// merge merges a branch's pull request as its owner saw it. One merged by an attempt that died before it was written
// down counts as merged now.
func (s *Tasks) merge(ctx context.Context, v *view, r proto.BotTaskRequest) error {
	b := v.branch(r.BranchID)
	if b == nil {
		return refuse(orch.CodeNotFound, "This branch is none of the task's")
	}
	if _, err := ruleFor(v.Task, Event{Kind: evMerge, OpenPR: true}); err != nil {
		return err
	}
	p, err := s.host.Prove(ctx, v.bot, b.Tree, b.Name)
	if err != nil {
		return err
	}
	if p.PR == nil || p.PR.Number != r.Number {
		return refuse(orch.CodeConflict, "This branch has no such pull request")
	}
	if !p.Merged {
		switch {
		case p.Problem != "" || p.Gate != "ready":
			return refuse(orch.CodeConflict, "This pull request can't be merged now")
		case p.Revision != r.ProofRevision:
			return refuse(proto.CodeStale, "The pull request changed since you checked it. Check it again, then merge")
		}
		if err := s.host.Merge(ctx, b.Tree, p.PR.PRRef, p.Commit); err != nil {
			return refuse(orch.CodeUnavailable, err.Error())
		}
	}
	b.PR = p.PR.PRRef
	if err := v.step(Event{Kind: evMerge, OpenPR: true}); err != nil {
		return err
	}
	v.log(proto.WorkEventMerged, byOwner, proto.WorkEvent{Text: p.PR.URL})
	return nil
}
