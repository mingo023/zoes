package bottask

import (
	"cmp"
	"context"
	"regexp"
	"slices"
	"strconv"
	"strings"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// decide steps v for what its sessions came to.
func (s *Tasks) decide(v *view) {
	s.logRuns(v)
	if v.starts() {
		v.step(Event{Kind: evWork})
	}
	h := v.handed()
	pending := v.Standing && h != nil && h.Facts == nil
	if (inReview.holds(v.Task) || asking.holds(v.Task)) && v.Standing && !pending {
		if gained := v.gained(); len(gained) > 0 {
			if ours := s.committed(v, gained); ours || !v.ChangedSince {
				v.step(Event{Kind: evCommit, Active: ours})
			}
		}
	}
	if len(v.asks) > 0 {
		first := slices.MinFunc(v.asks, func(a, b ask) int { return cmp.Compare(a.CreatedAt, b.CreatedAt) })
		reason, text := proto.WorkReasonPermission, orch.AskTitle(first.Request)
		if first.Kind == "question" {
			reason = proto.WorkReasonQuestion
		}
		if v.Reason != reason || v.ReasonText != text {
			v.step(Event{Kind: evAsk, Reason: reason, Text: text})
		}
		return
	}
	if asking.holds(v.Task) {
		v.step(Event{Kind: evAnswered, Active: pending})
	}
	switch {
	case v.again > 0:
		// A turn's end is known before its result; what it came to is not.
	case handing.holds(v.Task):
		if r := v.run(h.RunID); r == nil || !r.Active() {
			s.handIn(v, h, r)
		}
	case atWork.holds(v.Task):
		s.decideWork(v)
	}
	if !atWork.holds(v.Task) {
		for _, r := range v.runs {
			r.Counted = r.Counted || r.EndedAt != 0
		}
	}
}

// starts says work began that brings v back from waiting.
func (v *view) starts() bool {
	switch {
	case v.State == proto.WorkStatePlanned:
		return slices.ContainsFunc(v.workers, func(d orch.Delegation) bool { return !d.AwaitsStart && !d.Terminal() })
	case v.Standing:
		return v.freshWork
	}
	return stuck.holds(v.Task) && v.fresh
}

func (s *Tasks) decideWork(v *view) {
	var stopped *Run
	for _, r := range v.runs {
		if r.Kind == proto.WorkRunReview || r.EndedAt == 0 || r.Counted || r.Round != v.Round {
			continue
		}
		switch r.State {
		case proto.WorkRunFailed:
			r.Counted = true
			kind := evFailed
			// The bot hears of a worker that never started, and may start another. Of its own session nobody would.
			if r.Worker == "" && r.WorkedMs == 0 {
				kind = evStartFailed
			}
			if r.Worker == "" && r.Session == "" { // bind ended it, so logRuns didn't see it end
				v.log(proto.WorkEventFailed, r.by(), proto.WorkEvent{RunID: r.ID, At: r.EndedAt, Round: r.Round, Text: r.Error})
			}
			v.step(Event{Kind: kind, Text: r.Error})
			return
		case proto.WorkRunStopped:
			stopped = r
		default:
			stopped = nil
		}
	}
	what, _ := v.owed()
	if len(v.active()) > 0 || v.pending || what != "" || len(v.untold()) > 0 {
		return
	}
	if stopped != nil {
		v.step(Event{Kind: evStop})
		v.log(proto.WorkEventStopped, byOwner, proto.WorkEvent{RunID: stopped.ID})
		return
	}
	// The reminder waits until its bot takes turns again, and for a comment, which asks for a turn itself.
	if v.bot.Paused {
		return
	}
	if v.idle = s.commented(v); v.idle {
		return
	}
	reply := ""
	if own := v.newest(func(r *Run) bool { return r.Kind == proto.WorkRunOwn }); own != nil {
		reply = own.Report
	}
	if s.endQuiet(v, reply) {
		return
	}
	if v.step(Event{Kind: evIdle, Text: reply}) == nil && v.State == proto.WorkStateWorking {
		v.log(proto.WorkEventReminded, byZoes, proto.WorkEvent{})
	}
}

// commented says a comment on v is about to go to the bot.
func (s *Tasks) commented(v *view) bool {
	cs, err := comments(s.store.DB(), v.ID, `kind = ? AND sent_at = 0 AND created_at > ? LIMIT 1`, proto.WorkCommentPlain, v.now-2*s.wait.Comments.Milliseconds())
	return err == nil && len(cs) > 0
}

// untold are the ended workers whose results haven't reached the bot.
func (v *view) untold() []*Run {
	return slices.DeleteFunc(slices.Clone(v.runs), func(r *Run) bool {
		return r.Worker == "" || r.Told || r.EndedAt == 0 || r.Kind == proto.WorkRunReview
	})
}

// logRuns tells v's activity which runs began and ended, with the questions of those that ended: a session's own record
// of them goes with it.
func (s *Tasks) logRuns(v *view) {
	for _, r := range v.runs {
		if !slices.ContainsFunc(v.wasRuns, func(w Run) bool { return w.ID == r.ID }) && r.Kind != proto.WorkRunOwn {
			v.log(proto.WorkEventStarted, r.by(), proto.WorkEvent{RunID: r.ID, At: r.StartedAt, Text: r.ActorName})
		}
		if !s.ended(v, r) {
			continue
		}
		at := proto.WorkEvent{RunID: r.ID, At: r.EndedAt, Round: r.Round}
		switch {
		case r.State == proto.WorkRunFailed:
			at.Text = r.Error
			v.log(proto.WorkEventFailed, r.by(), at)
		case r.State == proto.WorkRunDone && r.Kind != proto.WorkRunOwn:
			at.Text = clip(r.Report, 600)
			v.log(proto.WorkEventReported, r.by(), at)
		}
		for _, e := range s.sessionEvents(v, r) {
			if e.Kind == proto.WorkEventQuestion || e.Kind == proto.WorkEventPermission || e.Kind == proto.WorkEventAnswered {
				v.events = append(v.events, e)
			}
		}
	}
}

// handIn takes the hand-in as made: its turn is over, so what it left behind is what the owner reviews.
func (s *Tasks) handIn(v *view, h *Handin, by *Run) {
	crash := ""
	if by != nil && by.State == proto.WorkRunFailed {
		crash = by.Error
	}
	h.Facts = s.facts(v)
	h.Checks = s.vouch(v, h.Checks)
	if v.step(Event{Kind: evHandedIn, Text: crash}) != nil {
		h.Facts = nil
		return
	}
	v.log(proto.WorkEventHandedIn, v.byBot(), proto.WorkEvent{Text: clip(h.Summary, 600), RunID: h.RunID})
	if crash != "" {
		v.log(proto.WorkEventCrashed, v.byBot(), proto.WorkEvent{Text: crash, RunID: h.RunID})
	}
}

// facts reads what v's branches hold now.
func (s *Tasks) facts(v *view) *Facts {
	f := &Facts{Branches: []proto.WorkBranch{}}
	for _, b := range v.branches {
		w, _, ok := s.branchNow(context.Background(), v, *b, proto.WorkScopeAll)
		if !ok {
			continue
		}
		if w.PR != nil {
			b.PR = proto.PRRef{Repo: w.PR.Repo, Number: w.PR.Number}
		}
		f.Branches = append(f.Branches, w)
	}
	return f
}

// vouch says of each check whether a Claude or Codex run of v was seen running its command, after the last commit.
func (s *Tasks) vouch(v *view, checks []proto.WorkCheck) []proto.WorkCheck {
	var after int64
	var head string
	for _, b := range v.branches {
		if at := lastCommit(*b); at > after {
			p, _ := placeOf(*b)
			after, head = at, p.head
		}
	}
	out := slices.Clone(checks)
	for i := range out {
		c := &out[i]
		if c.Status == proto.WorkCheckUnchecked {
			c.Source = ""
			continue
		}
		c.Source = proto.WorkSourceWord
		if strings.TrimSpace(c.Command) == "" {
			continue
		}
		for _, r := range slices.Backward(v.runs) {
			if r.Kind == proto.WorkRunReview || r.Agent != "claude" && r.Agent != "codex" || r.Session == "" {
				continue
			}
			if item := s.store.Saw(r.Session, c.Command, max(after, r.StartedAt)); item != "" {
				c.Source, c.RunID, c.ItemID, c.Commit = proto.WorkSourceSeen, r.ID, toolEvent(r, item), cmp.Or(c.Commit, head)
				break
			}
		}
	}
	return out
}

// gain is a branch that is no longer at was, where the hand-in made at at left it.
type gain struct {
	branch string
	place  place
	was    string
	at     int64
}

func (v *view) gained() (out []gain) {
	h := v.newestHandin()
	if h == nil {
		return nil
	}
	for _, b := range v.branches {
		p, ok := placeOf(*b)
		if !ok {
			continue
		}
		was := b.Base
		if i := slices.IndexFunc(h.Facts.Branches, func(w proto.WorkBranch) bool { return w.ID == b.ID }); i >= 0 {
			was = h.Facts.Branches[i].Head
		}
		if was != p.head {
			out = append(out, gain{b.ID, p, was, h.CreatedAt})
		}
	}
	return out
}

// word is one of a shell command's, and commits a command that runs a git command which can make a commit.
const word = `(?:[^\s"';&|]|"[^"]*"|'[^']*')+`

var commits = regexp.MustCompile(`\bgit(?:\s+-[cC]\s+` + word + `|\s+-` + word + `)*\s+(?:commit|merge|rebase|cherry-pick|revert|am|pull)(?:[\s;&|)'"]|$)`)

// committed says a run of v made one of the commits gained: its session had such a command running then. A worker whose
// agent records no commands is taken at its word while it works in the branch's worktree. Any other commit is the owner's.
func (s *Tasks) committed(v *view, gained []gain) bool {
	for _, g := range gained {
		times, _ := gitText(g.place.dir, "log", "--first-parent", "--format=%ct", g.was+".."+g.place.head)
		for t := range strings.FieldsSeq(times) {
			from, _ := strconv.ParseInt(t, 10, 64)
			from *= 1000
			until := from + 999
			for _, r := range v.runs {
				if r.Kind == proto.WorkRunReview || r.Session == "" || r.StartedAt > until || r.EndedAt != 0 && r.EndedAt+resultShown.Milliseconds() < from {
					continue
				}
				if slices.ContainsFunc(s.store.RanAt(r.Session, g.at, from, until), commits.MatchString) {
					return true
				}
				if r.Worker != "" && r.Active() && r.BranchID == g.branch && r.Agent != "claude" && r.Agent != "codex" && !s.store.Ran(r.Session) {
					return true
				}
			}
		}
	}
	return false
}

// newestHandin is the last hand-in that was taken, nil for none.
func (v *view) newestHandin() *Handin {
	for _, h := range slices.Backward(v.handins) {
		if h.Facts != nil {
			return h
		}
	}
	return nil
}

func (v *view) newestFacts() *Facts {
	if h := v.newestHandin(); h != nil {
		return h.Facts
	}
	return nil
}

// touched says v holds something its owner should look at.
func (s *Tasks) touched(q querier, v *view) (bool, error) {
	if len(v.asks) > 0 {
		return true, nil
	}
	ps, err := proofs(q, v.ID)
	if err != nil || len(ps) > 0 {
		return len(ps) > 0, err
	}
	return slices.ContainsFunc(v.branches, func(b *Branch) bool { return b.PR != (proto.PRRef{}) || changed(*b) }), nil
}

// clip is text's first n bytes at most, cut between characters.
func clip(text string, n int) string {
	text = strings.TrimSpace(text)
	if len(text) <= n {
		return text
	}
	return strings.ToValidUTF8(text[:n], "") + "…"
}
