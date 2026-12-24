package daemon

import (
	"log"
	"time"

	"pocketd/internal/agent"
	"pocketd/internal/state"
	"pocketd/internal/terminal"
	"pocketd/internal/timeline"
)

// ReviveWait is how long a chat that must last stays down before its agent is started again, doubled up to
// reviveWaitMax each time that one ends within revivedFor.
var ReviveWait = time.Second

const (
	reviveWaitMax = 5 * time.Minute
	revivedFor    = time.Minute
)

type revival struct {
	wait time.Duration
	at   time.Time // when its agent was last started again
}

// next is the revival after r for an agent that ended at now.
func (r revival) next(now time.Time) revival {
	wait := ReviveWait
	if r.wait > 0 && now.Sub(r.at) <= revivedFor {
		wait = min(r.wait*2, reviveWaitMax)
	}
	return revival{wait, now.Add(wait)}
}

func (d *Daemon) lasts(agentID string) bool { return d.Lasts != nil && d.Lasts(agentID) }

// left is why a, whose process is gone, takes no prompt.
func (d *Daemon) left(a *agent.Agent) error {
	if d.lasts(a.ID()) {
		return agent.ErrResuming
	}
	return errNotForeground
}

// lasting is e for a chat that must last: with the access it had, and as a new conversation when it had none to resume.
func lasting(e state.Terminal) state.Terminal {
	e.KeepAccess = true
	if e.ConversationID == "" || !kindOf[e.Provider].resumable(e) {
		e.ConversationID, e.TranscriptPath, e.Fresh = newSessionID(), "", true
	}
	return e
}

// revive starts a, which must last and whose agent is gone, again under its own ids. It refuses prompts as a
// restored one does until then.
func (d *Daemon) revive(a *agent.Agent, e state.Terminal) {
	h := &hint{a: a, saved: e, started: time.Now(), moved: true, revival: true}
	d.mu.Lock()
	r := d.revivals[a.ID()].next(time.Now())
	if d.revivals == nil {
		d.revivals = map[string]revival{}
	}
	d.revivals[a.ID()] = r
	if d.restoring == nil {
		d.restoring = map[string]*hint{}
	}
	d.restoring[e.TerminalID] = h
	d.mu.Unlock()
	log.Printf("agent %s ended and must last: starting it again in %s", a.ID(), r.wait)
	a.EndRunning()
	// The turn it died in won't end by itself.
	if midTurn(a.Turn()) {
		a.Record(timeline.Event{Kind: "result", Error: "The agent stopped during this turn"})
		a.TurnEnded(true)
	}
	a.Clear()
	a.SetDriver(d.waiting(h))
	time.AfterFunc(r.wait, func() { d.relaunch(h) })
}

func (d *Daemon) relaunch(h *hint) {
	e := lasting(h.saved)
	d.mu.Lock()
	listed := d.restoring[e.TerminalID] == h && !d.stopping
	if listed {
		h.saved = e
	}
	d.mu.Unlock()
	switch {
	case !listed:
		return
	case !d.lasts(h.a.ID()):
		d.drop(h)
		return
	}
	cmd, args, reason := d.Relaunch(e)
	if reason != "" {
		d.finish(h, reason)
		return
	}
	d.mu.Lock()
	d.wait(h)
	d.mu.Unlock()
	spec := terminal.Spec{ID: e.TerminalID, Cmd: cmd, Args: args, Cwd: e.LaunchDir, Env: d.agentEnv(e.Provider), Cols: e.Cols, Rows: e.Rows, Origin: h.a.Summary().Origin}
	t := d.Terminals.Get(e.TerminalID)
	if t == nil || t.Replace(cmd, args, d.terminalEnv(spec), spec.Origin) != nil {
		var err error
		if t, err = d.spawn(spec); err != nil {
			log.Printf("starting agent %s again: %v", h.a.ID(), err)
			d.finish(h, "resume_not_accepted")
			return
		}
	}
	h.a.SetTerminal(e.TerminalID)
	go func() {
		<-t.Done()
		d.ended(h, t)
	}()
}

// again revives h, which failed, unless something else brought its agent back meanwhile.
func (d *Daemon) again(h *hint) {
	retry := func() {
		d.mu.Lock()
		listed := d.restoring[h.saved.TerminalID] == h
		d.mu.Unlock()
		if listed {
			d.revive(h.a, h.saved)
		}
	}
	if h.saved.SwitchingProvider {
		// The handoff that failed brings the agent it left back itself.
		time.AfterFunc(RestoreWait, retry)
		return
	}
	go retry()
}

// Stopping keeps agents that end from now on ended: pocketd is ending them.
func (d *Daemon) Stopping() {
	d.mu.Lock()
	d.stopping = true
	d.mu.Unlock()
}

// noted is text as the agent of pr is sent it, with what it should know ahead of a turn; told notes that it was sent.
func (d *Daemon) noted(pr *presence, text string) (sent string, told func()) {
	if _, _, command := slashCommand(text); command || d.Note == nil || midTurn(pr.a.Turn()) {
		return text, func() {}
	}
	note, told := d.Note(pr.a.ID())
	if note == "" {
		return text, told
	}
	return timeline.Noted(note, text), told
}
