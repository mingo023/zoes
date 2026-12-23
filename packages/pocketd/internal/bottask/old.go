package bottask

import (
	"cmp"
	"database/sql"
	"errors"
	"slices"
	"strings"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

const oldWorkers = "old_workers"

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
		taskOfSession := map[string]string{}
		last := map[string]orch.Delegation{}
		fired := map[string]bool{}
		noTask := func(d orch.Delegation) error {
			_, err := tx.Exec(`UPDATE delegations SET bot_task = ? WHERE task_id = ?`, orch.NoTask, d.TaskID)
			return err
		}
		for _, d := range ds {
			if orch.IsWorker(d) {
				last[cmp.Or(d.ChildID, d.TaskID)] = d
			}
		}
		for _, d := range ds {
			if !orch.IsWorker(d) {
				continue
			}
			id, follows := taskOfSession[d.ChildID]
			if !follows || d.ChildID == "" {
				id = "bt_w_" + d.TaskID
				if of, err := s.ofAutomation(tx, d, fired); err != nil {
					return err
				} else if of {
					id = orch.NoTask
				}
				taskOfSession[d.ChildID] = id
			}
			if id == orch.NoTask {
				fired[d.TaskID] = true
				if err := noTask(d); err != nil {
					return err
				}
				continue
			}
			if err := s.adoptOne(tx, d, id, before(last[cmp.Or(d.ChildID, d.TaskID)]), follows && d.ChildID != ""); err != nil {
				return err
			}
		}
		for _, d := range open {
			if !slices.ContainsFunc(ds, func(x orch.Delegation) bool { return x.TaskID == d.TaskID }) {
				if err := noTask(d); err != nil {
					return err
				}
			}
		}
		return mark(tx, oldWorkers, s.now().UnixMilli())
	})
}

// Whether the prompt d was started on is an automation's, or the report of a worker in fired.
func (s *Tasks) ofAutomation(tx *orch.Tx, d orch.Delegation, fired map[string]bool) (bool, error) {
	var asked string
	// The call that started d, or its report, names it. A prompt's time can be later than its turn's calls.
	err := tx.QueryRow(`SELECT text FROM items WHERE session_id = ?1 AND kind = 'user' AND parent_tool = '' AND seq < COALESCE(
			(SELECT MIN(seq) FROM items WHERE session_id = ?1 AND instr(body, ?2) > 0),
			(SELECT MAX(seq) + 1 FROM items WHERE session_id = ?1 AND ts <= ?3)) ORDER BY seq DESC LIMIT 1`, d.ParentID, d.TaskID, d.CreatedAt).Scan(&asked)
	if errors.Is(err, sql.ErrNoRows) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	for id := range fired {
		if strings.Contains(asked, id) {
			return true, nil
		}
	}
	if s.Automated == nil {
		return false, nil
	}
	return slices.ContainsFunc(s.Automated(d.ParentID), func(p string) bool { return slices.Equal(strings.Fields(p), strings.Fields(asked)) }), nil
}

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

// A client's bot.task.create, or a pocketd that died between opening a task and starting its worker, leaves workers on
// no task.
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

// One that got a task since d was read keeps it.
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
		t.CreatedAt, t.UpdatedAt = d.CreatedAt, max(d.CreatedAt, d.SettledAt, t.StateAt)
		if taken == 0 {
			t.GoalID = d.Goal
		}
		if err := putNew(tx, &t, nil, proto.WorkActor{Kind: proto.WorkActorBot}); err != nil {
			return err
		}
	}
	r := Run{ID: newID("br_"), TaskID: id, Round: 1, Kind: proto.WorkRunWorker, Actor: d.Title, ActorName: d.Title, Agent: d.Agent, Session: d.ChildID, DelegationID: d.TaskID, State: proto.WorkRunStarting,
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
