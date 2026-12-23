package bottask

import (
	"slices"
	"strings"

	"pocketd/internal/automation"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

type Firing struct {
	BotID, AutomationID, Name string
	Webhook                   bool
	Request                   string
	Project                   string // its folder, or a project's id
}

// While the automation's last task is unfinished, skipped is true and t is that task.
func (s *Tasks) Fire(f Firing, start func(Task) (session string, err error)) (t Task, skipped bool, err error) {
	b, err := s.botFor(f.BotID)
	if err != nil {
		return t, false, err
	}
	now := s.now().UnixMilli()
	t = Task{ID: newID("bt_"), BotID: b.ID, Title: titleOf(f.Name), Request: clip(f.Request, proto.MaxWorkText), Origin: proto.WorkOriginSchedule, OriginID: f.AutomationID, OriginName: f.Name}
	if f.Webhook {
		t.Origin = proto.WorkOriginWebhook
	}
	for _, p := range s.host.ProjectList() {
		if f.Project != "" && (p.ID == f.Project || p.Path == f.Project) {
			t.ProjectID = p.ID
		}
	}
	t = Opened(t, b.Paused, false, now)
	v := &view{Task: t, bot: b, now: now}
	run := v.ownRun()
	// A look would open the run's session itself, so none may come before start has.
	defer s.hold(t.ID)()
	var last Task
	err = s.store.Tx(func(tx *orch.Tx) error {
		was, err := tasks(tx, `bot_id = ? AND origin_id = ? AND origin IN (?, ?) ORDER BY created_at DESC, rowid DESC LIMIT 1`, b.ID, f.AutomationID, proto.WorkOriginSchedule, proto.WorkOriginWebhook)
		if err != nil {
			return err
		}
		if len(was) > 0 {
			last = was[0]
			if last.unfinished() {
				skipped = true
				last.Skipped++
				last.UpdatedAt = now
				if err := putTask(tx, last); err != nil {
					return err
				}
				return logEvent(tx, last, proto.WorkEvent{Kind: proto.WorkEventSkipped, Actor: byZoes, At: now})
			}
			if err := s.replaceOld(tx, last, now); err != nil {
				return err
			}
		}
		if err := putNew(tx, &t, nil, byZoes); err != nil {
			return err
		}
		return putRun(tx, *run)
	})
	if err != nil {
		return Task{}, false, err
	}
	if last.ID != "" {
		s.notify(b.ID, last.ID, proto.WorkSectionList, proto.WorkSectionGet, proto.WorkSectionActivity)
	}
	if skipped {
		return last, true, nil
	}
	s.notify(b.ID, t.ID, proto.WorkSectionList)
	session, err := start(t)
	s.bind(v, run.ID, session, err)
	return t, false, err
}

func (t Task) unfinished() bool {
	return t.State == proto.WorkStatePlanned || t.State == proto.WorkStateWorking || asking.holds(t) || t.State == proto.WorkStateNeeds && t.Reason == proto.WorkReasonStopped
}

func (s *Tasks) replaceOld(tx *orch.Tx, t Task, now int64) error {
	v, err := load(tx, t.ID, now)
	if err != nil {
		return err
	}
	touched, err := s.touched(tx, v)
	if err != nil {
		return err
	}
	if err := v.step(Event{Kind: evReplace, Touched: touched}); err != nil {
		return nil
	}
	v.log(proto.WorkEventClosed, byZoes, proto.WorkEvent{Text: "The next run took its place"})
	_, err = v.write(tx)
	return err
}

func (s *Tasks) endQuiet(v *view, reply string) bool {
	if v.Origin != proto.WorkOriginSchedule && v.Origin != proto.WorkOriginWebhook {
		return false
	}
	quiet, reason := automation.Quiet(reply)
	return quiet && s.endQuietly(v, strings.TrimSpace(reason)) == nil
}

func (s *Tasks) hold(id string) func() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.held = append(s.held, id)
	return func() {
		s.mu.Lock()
		s.held = slices.DeleteFunc(s.held, func(h string) bool { return h == id })
		s.mu.Unlock()
		s.touch(id)
	}
}
