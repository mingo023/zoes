package bottask

import (
	"cmp"
	"context"
	"errors"
	"log"
	"slices"
	"strings"
	"sync"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/gitview"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// Options are what the tasks are built on; every one but Now is needed.
type Options struct {
	Engine *orch.Engine
	Bots   *botstore.Store
	Git    *gitview.Service
	Host   Host
	Now    func() time.Time // nil is time.Now
	Timing Timing
}

// Timing are the waits of the tasks; zero is each one's default.
type Timing struct {
	// Sweep is how often tasks are looked at though nothing was heard of them.
	Sweep time.Duration
	// Lost is how long a session may go without taking its first prompt.
	Lost time.Duration
	// Comments is how long the first comment waits for others to go with it.
	Comments time.Duration
	// StartRetry is how long after a failed start the next one comes.
	StartRetry time.Duration
}

// notifyWait gathers what changed on a task into one push.
const notifyWait = 150 * time.Millisecond

// Tasks is the Service.
type Tasks struct {
	// Notify hears what of a task to read again, at most once in notifyWait for each; an empty id means everything. Set
	// it before Run.
	Notify func(botID, taskID string, sections ...string)

	store  *orch.Store
	engine *orch.Engine
	bots   *botstore.Store
	git    *gitview.Service
	host   Host
	now    func() time.Time
	wait   Timing

	mu      sync.Mutex
	done    bool
	looks   map[string]bool // each task being looked at, and whether to look again
	held    []string        // tasks no look may touch now
	merges  map[string]*mergeClaim
	pushes  map[[2]string][]string
	pumping sync.Mutex
	// opening has the workers of one turn see the task the first of them opened.
	opening sync.Mutex
}

var _ Service = (*Tasks)(nil)

func New(o Options) *Tasks {
	if o.Now == nil {
		o.Now = time.Now
	}
	wait := Timing{Sweep: cmp.Or(o.Timing.Sweep, 20*time.Second), Lost: cmp.Or(o.Timing.Lost, time.Minute), Comments: cmp.Or(o.Timing.Comments, 10*time.Second), StartRetry: cmp.Or(o.Timing.StartRetry, 5*time.Second)}
	return &Tasks{wait: wait, store: o.Engine.Store(), engine: o.Engine, bots: o.Bots, git: o.Git, host: o.Host, now: o.Now, looks: map[string]bool{}, merges: map[string]*mergeClaim{}, pushes: map[[2]string][]string{}}
}

func (s *Tasks) notify(bot, task string, sections ...string) {
	if s.Notify == nil {
		return
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	key := [2]string{bot, task}
	was, waits := s.pushes[key]
	for _, x := range sections {
		if !slices.Contains(was, x) {
			was = append(was, x)
		}
	}
	s.pushes[key] = was
	if !waits {
		time.AfterFunc(notifyWait, func() {
			s.mu.Lock()
			sections := s.pushes[key]
			delete(s.pushes, key)
			s.mu.Unlock()
			s.Notify(bot, task, sections...)
		})
	}
}

// Run follows the tasks until ctx ends.
func (s *Tasks) Run(ctx context.Context) {
	if err := s.adoptOld(); err != nil {
		log.Printf("bottask: tasks for the workers from before: %v", err)
	}
	if err := s.dropOrphans(); err != nil {
		log.Printf("bottask: tasks of deleted bots: %v", err)
	}
	tick := time.NewTicker(s.wait.Sweep)
	defer tick.Stop()
	for {
		s.sweep()
		select {
		case <-ctx.Done():
			s.mu.Lock()
			s.done = true
			s.mu.Unlock()
			return
		case <-tick.C:
		}
	}
}

// sweep looks at every task that may have missed something, and at those in review whose branch moved.
func (s *Tasks) sweep() {
	if err := s.adopt(`bot_task = '' AND created_at > (SELECT COALESCE(MAX(at), 0) FROM bot_task_marks WHERE name = ?)`, oldWorkers); err != nil {
		log.Printf("bottask: workers with no task: %v", err)
	}
	ts, err := tasks(s.store.DB(), `state IN (?, ?) OR owes != '' AND owes NOT LIKE ? OR state = ? AND EXISTS (SELECT 1 FROM bot_task_comments c WHERE c.task_id = bot_tasks.id AND c.sent_at = 0)
		OR EXISTS (SELECT 1 FROM bot_task_runs r WHERE r.task_id = bot_tasks.id AND r.ended_at = 0 AND bot_tasks.state NOT IN (?, ?))`,
		proto.WorkStateWorking, proto.WorkStateNeeds, owesTell+" %", proto.WorkStateReview, proto.WorkStateApproved, proto.WorkStateClosed)
	if err != nil {
		log.Printf("bottask: sweep: %v", err)
		return
	}
	left, err := s.unsettled()
	if err != nil {
		log.Printf("bottask: sweep: %v", err)
	}
	bots := map[string]bool{}
	for _, t := range append(ts, left...) {
		s.touch(t.ID)
	}
	planned, _ := tasks(s.store.DB(), `state = ?`, proto.WorkStatePlanned)
	for _, t := range planned {
		if !bots[t.BotID] {
			bots[t.BotID] = true
			s.pump(t.BotID)
		}
	}
	s.touch(s.movedInReview()...)
}

// answerWait is how long an approved task waits for the answer to a comment that went out: its turn may bring none.
const answerWait = 24 * time.Hour

// leftOver picks the decided tasks with a second opinion that hasn't ended, or a comment to send or to hear the answer
// of. It takes the time a comment had to go out since.
const leftOver = `(state IN ('approved', 'closed') AND EXISTS (SELECT 1 FROM bot_task_runs r WHERE r.task_id = bot_tasks.id AND r.kind = 'review' AND r.ended_at = 0)
	OR state = 'approved' AND EXISTS (SELECT 1 FROM bot_task_comments c WHERE c.task_id = bot_tasks.id AND c.kind = 'comment' AND (c.sent_at = 0
		OR c.sent_at > ? AND NOT EXISTS (SELECT 1 FROM bot_task_comments a WHERE a.task_id = c.task_id AND a.kind = 'reply' AND a.created_at >= c.sent_at))))`

func (s *Tasks) unsettled() ([]Task, error) {
	return tasks(s.store.DB(), leftOver, s.answersSince())
}

func (s *Tasks) answersSince() int64 { return s.now().Add(-answerWait).UnixMilli() }

// movedInReview are the tasks in review with a branch that isn't where its hand-in left it. It asks git once a project.
func (s *Tasks) movedInReview() []string {
	ts, err := tasks(s.store.DB(), `state = ? AND changed_since = 0`, proto.WorkStateReview)
	if err != nil {
		return nil
	}
	heads := map[string]string{} // project's refs as git lists them
	var out []string
	for _, t := range ts {
		v, err := load(s.store.DB(), t.ID, 0)
		if err != nil {
			continue
		}
		f := v.newestFacts()
		for _, b := range v.branches {
			refs, read := heads[b.Project]
			if !read {
				refs, _ = gitText(b.Project, "for-each-ref", "--format=%(refname) %(objectname)", "refs/heads")
				heads[b.Project] = refs
			}
			_, at, found := strings.Cut("\n"+refs, "\nrefs/heads/"+b.Name+" ")
			at, _, _ = strings.Cut(at, "\n")
			if f != nil && found && !slices.ContainsFunc(f.Branches, func(w proto.WorkBranch) bool { return w.ID == b.ID && w.Head == at }) {
				out = append(out, t.ID)
				break
			}
		}
	}
	return out
}

// Turn, Worked and Changed are called where nothing may wait, so the reads go elsewhere.

func (s *Tasks) Turn(c orch.TurnChange) {
	if !c.Restarted {
		go s.heard(c.Session)
	}
}

func (s *Tasks) Worked(session string) {
	go func() {
		for _, t := range s.tasksOf(session, true) {
			s.notify(t.BotID, t.ID, proto.WorkSectionList, proto.WorkSectionGet, proto.WorkSectionActivity)
		}
	}()
}

func (s *Tasks) Changed(c orch.Change) {
	var adopt bool
	for _, d := range c.Delegations {
		if d.BotTask != "" && d.BotTask != orch.NoTask {
			s.touch(d.BotTask)
		}
		adopt = adopt || d.BotTask == ""
	}
	if adopt {
		go func() {
			for _, d := range c.Delegations {
				if d.BotTask == "" {
					if err := s.adopt(`bot_task = '' AND task_id = ? AND created_at > (SELECT at FROM bot_task_marks WHERE name = ?)`, d.TaskID, oldWorkers); err != nil {
						log.Printf("bottask: a task for %s: %v", d.TaskID, err)
					}
				}
			}
		}()
	}
	for _, session := range c.Requests {
		go s.heard(session)
	}
}

func (s *Tasks) heard(session string) {
	for _, t := range s.tasksOf(session, false) {
		s.touch(t.ID)
	}
}

// tasksOf are the tasks session may be at work on, or have something left to do for. at leaves out what only its bot's
// Home chat makes possible, unless its running turn is for the task.
func (s *Tasks) tasksOf(session string, at bool) []Task {
	home := s.store.HomeOf(session)
	runs := `id IN (SELECT task_id FROM bot_task_runs WHERE session_id = ?)`
	if home != "" && at {
		runs = `id IN (SELECT task_id FROM bot_task_runs WHERE session_id = ? AND ended_at = 0)`
		home = ""
	}
	ts, err := tasks(s.store.DB(), `(state NOT IN ('planned', 'approved', 'closed') OR `+leftOver+`) AND (`+runs+` OR id IN (SELECT bot_task FROM delegations WHERE bot_task != '' AND (child_id = ? OR parent_id = ? AND ?)) OR bot_id = ? AND ? != '')`,
		s.answersSince(), session, session, session, !at, home, home)
	if err != nil {
		log.Printf("bottask: tasks of %s: %v", session, err)
	}
	return ts
}

// Keep says session is a worker's of an open task.
func (s *Tasks) Keep(session string) bool {
	var one int
	return s.store.DB().QueryRow(`SELECT 1 FROM delegations d JOIN bot_tasks t ON t.id = d.bot_task WHERE d.child_id = ? AND t.state NOT IN ('approved', 'closed') LIMIT 1`, session).Scan(&one) == nil
}

func (s *Tasks) BotChanged(botID string) {
	go func() {
		b, err := s.bot(botID)
		if err != nil {
			return
		}
		kind, reason := evResume, proto.WorkReasonPaused
		if b.Paused {
			kind, reason = evPause, proto.WorkReasonQueued
		}
		ts, err := tasks(s.store.DB(), `bot_id = ? AND state = ? AND reason = ?`, botID, proto.WorkStatePlanned, reason)
		if err != nil {
			log.Printf("bottask: %s: %v", botID, err)
		}
		for _, t := range ts {
			s.move(t.ID, b, Event{Kind: kind})
		}
		s.pump(botID)
		open, _ := tasks(s.store.DB(), `bot_id = ? AND state IN (?, ?, ?)`, botID, proto.WorkStateWorking, proto.WorkStateNeeds, proto.WorkStateReview)
		for _, t := range open {
			s.touch(t.ID)
		}
	}()
}

// move steps task id by e where nothing of its sessions matters.
func (s *Tasks) move(id string, b botstore.Bot, e Event) {
	var v *view
	err := s.store.Tx(func(tx *orch.Tx) (err error) {
		if v, err = load(tx, id, s.now().UnixMilli()); err != nil {
			return err
		}
		v.bot = b
		if err := v.step(e); err != nil {
			return err
		}
		if v.State == proto.WorkStateWorking {
			v.log(proto.WorkEventStarted, byZoes, proto.WorkEvent{})
		}
		_, err = v.write(tx)
		return err
	})
	if err != nil {
		return
	}
	s.notify(v.BotID, v.ID, v.sections...)
	s.requeued(v)
	if v.Owes != "" {
		s.touch(id)
	}
}

// requeued tells clients to read the bot's list again when v joined, left or moved in its queue: that moves the others too.
func (s *Tasks) requeued(v *view) {
	if v.was.QueueOrd != v.QueueOrd || v.was.State != v.State && (v.was.State == proto.WorkStatePlanned || v.State == proto.WorkStatePlanned) {
		s.notify(v.BotID, "", proto.WorkSectionList)
	}
}

// pump starts the bot's planned tasks, in order, as far as it may do at once.
func (s *Tasks) pump(botID string) {
	s.pumping.Lock()
	defer s.pumping.Unlock()
	b, err := s.bot(botID)
	if err != nil || b.Paused || b.RunsOn != "" || s.stopped() {
		return
	}
	var busy int
	if err := s.store.DB().QueryRow(`SELECT COUNT(*) FROM bot_tasks WHERE bot_id = ? AND state = ? AND origin IN (?, ?)`, botID, proto.WorkStateWorking, proto.WorkOriginOwner, proto.WorkOriginSuggestion).Scan(&busy); err != nil {
		log.Printf("bottask: the queue of %s: %v", botID, err)
		return
	}
	ids, err := queue(s.store.DB(), botID)
	if err != nil {
		log.Printf("bottask: the queue of %s: %v", botID, err)
		return
	}
	for _, id := range ids[:min(len(ids), max(0, cmp.Or(b.TasksAtOnce, 1)-busy))] {
		s.move(id, b, Event{Kind: evTurn})
	}
}

// DropBot ends what a bot about to be deleted has running, then forgets its tasks here and as other hosts told them.
func (s *Tasks) DropBot(ctx context.Context, botID string) error {
	ts, err := tasks(s.store.DB(), `bot_id = ?`, botID)
	if err != nil {
		return err
	}
	for _, t := range ts {
		v, err := s.read(t.ID)
		if err != nil {
			if errors.Is(err, errNoTask) {
				continue
			}
			return err
		}
		v.State = proto.WorkStateClosed
		s.halt(v)
		for _, r := range v.runs {
			if r.Worker == "" && r.Session != "" && !s.store.IsHome(r.Session) {
				s.host.CloseSession(r.Session)
			}
		}
	}
	return s.forget(botID)
}

func (s *Tasks) forget(botID string) error {
	var files []string
	err := s.store.Tx(func(tx *orch.Tx) error {
		ts, err := tasks(tx, `bot_id = ?`, botID)
		if err != nil {
			return err
		}
		for _, t := range ts {
			fs, err := dropTask(tx, t)
			if err != nil {
				return err
			}
			files = append(files, fs...)
		}
		return dropMirror(tx, "", botID, "")
	})
	if err != nil {
		return err
	}
	for _, f := range files {
		s.bots.DropFile(botID, f)
	}
	s.notify(botID, "", proto.WorkSectionList)
	return nil
}

func (s *Tasks) dropOrphans() error {
	ids, err := all(s.store.DB(), func(row scanner) (id string, err error) { return id, row.Scan(&id) }, `SELECT DISTINCT bot_id FROM bot_tasks`)
	if err != nil {
		return err
	}
	for _, id := range ids {
		if _, err := s.bots.Bot(id); errors.Is(err, botstore.ErrUnknown) {
			if err := s.forget(id); err != nil {
				return err
			}
		}
	}
	return nil
}
