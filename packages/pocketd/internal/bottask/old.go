package bottask

import (
	"slices"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

const oldWorkers = "old_workers"

// adoptOld makes tasks of the workers bots' Home chats started before there were any, once.
func (s *Tasks) adoptOld() error {
	if marked(s.store.DB(), oldWorkers) {
		return nil
	}
	ds, err := s.store.Delegations(`bot_task = '' AND parent_id IN (SELECT id FROM sessions WHERE bot_id != '') ORDER BY created_at, rowid`)
	if err != nil {
		return err
	}
	open, err := s.store.Delegations(`status IN ('queued', 'starting', 'working')`)
	if err != nil {
		return err
	}
	return s.store.Tx(func(tx *orch.Tx) error {
		first := map[string]string{} // the task of each worker's session, which its follow-ups join
		for _, d := range ds {
			if !orch.IsWorker(d) {
				continue
			}
			id, follows := first[d.ChildID]
			if !follows || d.ChildID == "" {
				id = "bt_w_" + d.TaskID
				first[d.ChildID] = id
			}
			if err := s.adoptOne(tx, d, id, before(d), follows && d.ChildID != ""); err != nil {
				return err
			}
		}
		// What another kind of chat left going keeps none.
		for _, d := range open {
			if !slices.ContainsFunc(ds, func(x orch.Delegation) bool { return x.TaskID == d.TaskID }) {
				if _, err := tx.Exec(`UPDATE delegations SET bot_task = ? WHERE task_id = ?`, orch.NoTask, d.TaskID); err != nil {
					return err
				}
			}
		}
		return mark(tx, oldWorkers, s.now().UnixMilli())
	})
}

// before is the state of a task for a worker from before tasks: closed with how it ended, or as it is.
func before(d orch.Delegation) Task {
	t := Task{State: proto.WorkStateClosed, Reason: proto.WorkReasonBefore, StateAt: d.SettledAt}
	switch {
	case d.Status == orch.TaskCompleted:
		t.ReasonText = "Done"
	case d.Status == orch.TaskFailed:
		t.ReasonText = "Failed: " + d.Error
	case d.Status == orch.TaskCancelled:
		t.ReasonText = "Stopped"
	default:
		t = atStart(d)
	}
	return t
}

func atStart(d orch.Delegation) Task {
	if d.AwaitsStart {
		return Task{State: proto.WorkStatePlanned, Reason: proto.WorkReasonStart, StateAt: d.CreatedAt}
	}
	return Task{State: proto.WorkStateWorking, Reason: proto.WorkReasonRunning, StateAt: d.CreatedAt}
}

// adopt makes tasks of the workers and hand-offs a bot's own session started without one, as a client's
// bot.task.create does, or a pocketd that died between opening a task and starting its worker.
func (s *Tasks) adopt(where string, args ...any) error {
	if !marked(s.store.DB(), oldWorkers) {
		return nil
	}
	ds, err := s.store.Delegations(where+` ORDER BY created_at, rowid`, args...)
	if err != nil {
		return err
	}
	for _, d := range ds {
		run, err := s.bots.RunOfAgent(d.ParentID)
		if err != nil || run.Kind == botstore.KindWorker || s.store.DelegatedForTicket(d) {
			continue
		}
		id := "bt_w_" + d.TaskID
		if in := s.tasksIn(d.ParentID); len(in) == 1 {
			id = in[0]
		}
		if err := s.store.Tx(func(tx *orch.Tx) error { return s.adoptOne(tx, d, id, atStart(d), id != "bt_w_"+d.TaskID) }); err != nil {
			return err
		}
		s.touch(id)
	}
	return nil
}

// tasksIn are the open tasks a session that is no Home chat is for.
func (s *Tasks) tasksIn(session string) []string {
	if s.store.IsHome(session) {
		return nil
	}
	c, err := s.caller(session)
	if err != nil {
		return nil
	}
	return c.tasks
}

// adoptOne ties d to task id, made as state says unless it joins one. One that got a task since d was read keeps it.
func (s *Tasks) adoptOne(tx *orch.Tx, d orch.Delegation, id string, state Task, joins bool) error {
	var has string
	if err := tx.QueryRow(`SELECT bot_task FROM delegations WHERE task_id = ?`, d.TaskID).Scan(&has); err != nil || has != "" {
		return err
	}
	if !joins {
		bot := ""
		if err := tx.QueryRow(`SELECT bot_id FROM sessions WHERE id = ?`, d.ParentID).Scan(&bot); err != nil || bot == "" {
			run, err := s.bots.RunOfAgent(d.ParentID)
			if err != nil {
				return nil
			}
			bot = run.BotID
		}
		var taken int
		tx.QueryRow(`SELECT COUNT(*) FROM bot_tasks WHERE goal_id = ? AND goal_id != ''`, d.Goal).Scan(&taken)
		t := state
		t.ID, t.BotID, t.Title, t.Request, t.Origin, t.Round = id, bot, titleOf(d.Title), clip(d.Brief, proto.MaxWorkText), proto.WorkOriginBot, 1
		t.CreatedAt, t.UpdatedAt = d.CreatedAt, max(d.CreatedAt, d.SettledAt)
		if taken == 0 {
			t.GoalID = d.Goal
		}
		if err := putNew(tx, &t, nil, proto.WorkActor{Kind: proto.WorkActorBot}); err != nil {
			return err
		}
	}
	r := Run{ID: newID("br_"), TaskID: id, Round: 1, Kind: proto.WorkRunWorker, Actor: d.Title, ActorName: d.Title, Agent: d.Agent, Session: d.ChildID, Worker: d.TaskID, State: proto.WorkRunStarting,
		Told: d.Terminal(), StartedAt: d.CreatedAt}
	if d.Terminal() {
		r.State = map[string]string{orch.TaskCompleted: proto.WorkRunDone, orch.TaskFailed: proto.WorkRunFailed, orch.TaskCancelled: proto.WorkRunStopped}[d.Status]
		r.Report, r.Error, r.EndedAt = d.Summary, d.Error, d.SettledAt
	}
	if d.Home() {
		r.Kind, r.Actor = proto.WorkRunHandoff, d.BotID
	}
	if err := putRun(tx, r); err != nil {
		return err
	}
	_, err := tx.Exec(`UPDATE delegations SET bot_task = ? WHERE task_id = ?`, id, d.TaskID)
	return err
}
