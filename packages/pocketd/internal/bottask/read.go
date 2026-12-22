package bottask

import (
	"cmp"
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"math"
	"os"
	"regexp"
	"slices"
	"strconv"
	"strings"

	"pocketd/internal/botstore"
	"pocketd/internal/gitview"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

func criterionID(i int) string { return "c" + strconv.Itoa(i+1) }

// project is project id with its name and path; empty for one that is gone.
func (s *Tasks) project(id string) Project {
	ps := s.host.ProjectList()
	if i := slices.IndexFunc(ps, func(p Project) bool { return p.ID == id }); id != "" && i >= 0 {
		return ps[i]
	}
	return Project{}
}

// rowIn is t's row but for a preview that is read from its sessions, as inside a write.
func (s *Tasks) rowIn(q querier, t Task) (proto.WorkRow, error) {
	r := proto.WorkRow{BotID: t.BotID, TaskID: t.ID, Title: t.Title, State: t.State, Reason: t.Reason, ReasonText: t.ReasonText, ReasonBranch: t.ReasonBranch, StateAt: t.StateAt, CreatedAt: t.CreatedAt,
		Origin: t.Origin, OriginName: t.OriginName, Project: t.Project, ProjectName: s.project(t.Project).Name, Round: t.Round, ChangedSince: t.ChangedSince, Quiet: t.quiet()}
	if t.State == proto.WorkStatePlanned {
		ids, err := queue(q, t.BotID)
		if err != nil {
			return r, err
		}
		if i := slices.Index(ids, t.ID); i >= 0 {
			r.Queue = &proto.WorkQueue{Position: i + 1, Of: len(ids)}
		}
	}
	r.Preview = cmp.Or(t.ReasonText, t.LastReply)
	if r.Preview == "" {
		if hs, err := handins(q, t.ID); err != nil {
			return r, err
		} else if len(hs) > 0 && t.State != proto.WorkStateWorking {
			r.Preview = hs[len(hs)-1].Summary
		}
	}
	if r.Preview == "" && t.State != proto.WorkStateWorking {
		r.Preview = t.Request
	}
	r.Preview = clip(strings.Join(strings.Fields(r.Preview), " "), proto.MaxWorkPreview-len("…"))
	return r, nil
}

func (s *Tasks) row(t Task) (proto.WorkRow, error) {
	r, err := s.rowIn(s.store.DB(), t)
	if err == nil && t.State == proto.WorkStateWorking {
		rs, err := runs(s.store.DB(), t.ID)
		if err != nil {
			return r, err
		}
		if l := s.latest(rs); l != nil {
			r.Preview = l.Text
		}
	}
	return r, err
}

func (t Task) quiet() bool {
	return t.State == proto.WorkStateClosed && t.Reason == proto.WorkReasonNothing
}

// latest is the newest step any run took.
func (s *Tasks) latest(rs []Run) *proto.WorkLatest {
	var out *proto.WorkLatest
	for _, r := range rs {
		if r.Session == "" {
			continue
		}
		if text, at := s.store.LastStep(r.Session, r.StartedAt, stepText); text != "" && (out == nil || at > out.At) {
			out = &proto.WorkLatest{Text: text, At: at}
		}
	}
	return out
}

var stateOrder = []string{proto.WorkStateNeeds, proto.WorkStateReview, proto.WorkStateWorking, proto.WorkStatePlanned, proto.WorkStateApproved, proto.WorkStateClosed}

// SortRows puts rows in the list's order; oneBot says they are a single bot's, whose planned tasks go as they will run.
func SortRows(rows []proto.WorkRow, oneBot bool) {
	slices.SortFunc(rows, func(a, b proto.WorkRow) int { return compareRows(a, b, oneBot) })
}

func compareRows(a, b proto.WorkRow, oneBot bool) int {
	if c := cmp.Compare(slices.Index(stateOrder, a.State), slices.Index(stateOrder, b.State)); c != 0 {
		return c
	}
	c := cmp.Compare(b.StateAt, a.StateAt)
	switch {
	case a.State == proto.WorkStateNeeds || a.State == proto.WorkStateReview:
		c = -c
	case a.State == proto.WorkStatePlanned && oneBot:
		// One that waits for Start has no place, and comes after those that do.
		place := func(r proto.WorkRow) int {
			if r.Queue == nil {
				return math.MaxInt
			}
			return r.Queue.Position
		}
		c = cmp.Or(cmp.Compare(place(a), place(b)), c)
	}
	return cmp.Or(c, strings.Compare(a.TaskID, b.TaskID))
}

// List pages the tasks r asks for. A negative Limit is no limit, for a caller that adds other hosts' rows.
func (s *Tasks) List(r proto.BotTaskRequest) (proto.WorkList, error) {
	var none proto.WorkList
	ts, err := tasks(s.store.DB(), `1`)
	if err != nil {
		return none, err
	}
	in := func(l []string, x string) bool { return len(l) == 0 || slices.Contains(l, x) }
	query := strings.ToLower(strings.TrimSpace(r.Query))
	quiet := len(r.States) == 1 && r.States[0] == proto.WorkStateClosed
	var counts proto.WorkCounts
	var rows []proto.WorkRow
	byID := map[string]Task{}
	places := map[string][]string{}
	for _, t := range ts {
		if !in(r.BotIDs, t.BotID) || !in(r.Projects, t.Project) || len(r.TaskIDs) == 0 && t.quiet() && !quiet ||
			query != "" && !strings.Contains(strings.ToLower(t.Title+"\n"+t.Request), query) {
			continue
		}
		counts.Add(t.State)
		if r.CountOnly || !in(r.States, t.State) || !in(r.TaskIDs, t.ID) {
			continue
		}
		row := proto.WorkRow{BotID: t.BotID, TaskID: t.ID, State: t.State, StateAt: t.StateAt}
		if t.State == proto.WorkStatePlanned {
			ids, ok := places[t.BotID]
			if !ok {
				if ids, err = queue(s.store.DB(), t.BotID); err != nil {
					return none, err
				}
				places[t.BotID] = ids
			}
			if i := slices.Index(ids, t.ID); i >= 0 {
				row.Queue = &proto.WorkQueue{Position: i + 1, Of: len(ids)}
			}
		}
		rows, byID[t.ID] = append(rows, row), t
	}
	oneBot := len(r.BotIDs) == 1
	SortRows(rows, oneBot)
	rows, cursor, err := PageRows(rows, r, oneBot)
	if err != nil {
		return none, err
	}
	for i := range rows {
		if rows[i], err = s.row(byID[rows[i].TaskID]); err != nil {
			return none, err
		}
	}
	return proto.NewWorkList(r.ID, rows, counts, nil, cursor), nil
}

// PageRows is the page of sorted rows r asks for, and the cursor of the next, "" for none.
func PageRows(rows []proto.WorkRow, r proto.BotTaskRequest, oneBot bool) ([]proto.WorkRow, string, error) {
	if r.Cursor != "" {
		var last proto.WorkRow
		if err := readCursor(r.Cursor, &last); err != nil {
			return nil, "", err
		}
		rows = slices.DeleteFunc(rows, func(x proto.WorkRow) bool { return compareRows(x, last, oneBot) <= 0 })
	}
	limit := cmp.Or(r.Limit, proto.MaxWorkRows)
	if limit < 0 || len(rows) <= limit {
		return rows, "", nil
	}
	last := rows[limit-1]
	return rows[:limit], cursorOf(proto.WorkRow{TaskID: last.TaskID, State: last.State, StateAt: last.StateAt, Queue: last.Queue}), nil
}

func cursorOf(v any) string {
	b, _ := json.Marshal(v)
	return base64.RawURLEncoding.EncodeToString(b)
}

func readCursor(raw string, v any) error {
	b, err := base64.RawURLEncoding.DecodeString(raw)
	if err != nil || json.Unmarshal(b, v) != nil {
		return refuse(orch.CodeInvalid, "This page is out of date; load the list again")
	}
	return nil
}

// Attention is what the bot list marks the bot for.
func (s *Tasks) Attention(botID string) string {
	for _, state := range []string{proto.WorkStateNeeds, proto.WorkStateReview} {
		var one int
		if s.store.DB().QueryRow(`SELECT 1 FROM bot_tasks WHERE bot_id = ? AND state = ? LIMIT 1`, botID, state).Scan(&one) == nil {
			return state
		}
	}
	return ""
}

// mine loads the task r names, of the bot it names.
func (s *Tasks) mine(r proto.BotTaskRequest) (*view, error) {
	v, err := load(s.store.DB(), r.TaskID, s.now().UnixMilli())
	if err != nil {
		return nil, err
	}
	if v.BotID != r.BotID {
		return nil, errNoTask
	}
	v.bot, err = s.botFor(v.BotID)
	return v, err
}

var (
	speaksOfPR = regexp.MustCompile(`(?i)\bpull request\b|\bPR\b`)
	// deniesPR is a mention that says there is none, as "I opened no PR" or "didn't open a pull request" do.
	deniesPR = regexp.MustCompile(`(?i)(?:\b(?:no|not|never|without)|n['’]t)(?:\s+[^\s.,;:!?]+){0,2}\s+(?:pull request|PR)\b`)
)

func claimsPR(summary string) bool {
	return speaksOfPR.MatchString(deniesPR.ReplaceAllString(summary, ""))
}

func (s *Tasks) Get(ctx context.Context, r proto.BotTaskRequest) (proto.WorkGet, error) {
	var g proto.WorkGet
	v, err := s.mine(r)
	if err != nil {
		return g, err
	}
	if err := s.observe(v); err != nil {
		return g, err
	}
	now := v.Task
	if g.Row, err = s.row(now); err != nil {
		return g, err
	}
	g.Request = proto.WorkBrief{Text: v.Request, Files: v.Files}
	criteria := s.criteria(v)
	for _, c := range criteria {
		g.Request.Criteria = append(g.Request.Criteria, proto.WorkCriterion{ID: c.ID, Text: c.Text})
	}
	for _, h := range v.handins {
		g.Rounds = append(g.Rounds, proto.WorkRound{Round: h.Round, HandinID: h.ID, At: h.CreatedAt, By: v.bot.Name})
	}
	h := v.lastHandin()
	if r.Round > 0 {
		h = nil
		for _, x := range v.handins {
			if x.Round == r.Round {
				h = x
			}
		}
	}
	if h != nil {
		g.Handin = &proto.WorkHandin{ID: h.ID, Round: h.Round, At: h.CreatedAt, By: v.bot.Name, Summary: h.Summary, Decisions: h.Decisions, Open: h.Open,
			ClaimedPR: claimsPR(h.Summary), Checks: s.checks(v, h, criteria)}
	}
	ps, err := proofs(s.store.DB(), v.ID)
	if err != nil {
		return g, err
	}
	for _, p := range ps {
		if r.Round > 0 && p.Round == r.Round || r.Round == 0 && (h == nil || p.Round >= h.Round) {
			g.Proof = append(g.Proof, p.WorkProof)
		}
	}
	for _, a := range v.asks {
		kind := proto.WorkEventPermission
		if a.Kind == "question" {
			kind = proto.WorkEventQuestion
		}
		g.Asks = append(g.Asks, proto.WorkOpenAsk{RequestID: a.ID, AgentID: a.Session, Actor: a.run.ActorName, Kind: kind, At: a.CreatedAt})
	}
	s.putRuns(v, &g)
	fs, err := findings(s.store.DB(), v.ID)
	if err != nil {
		return g, err
	}
	diff, openPR := false, false
	left := map[string]int{}
	for _, b := range v.branches {
		p, ok := placeOf(*b)
		for i := range fs {
			if fs[i].BranchID == b.ID {
				fs[i].Outdated = !ok || fs[i].Head != p.head
			}
		}
		diff = diff || changed(*b)
		pr := s.prOf(ctx, *b)
		openPR = openPR || pr != nil && pr.State == "OPEN"
		left[b.ID] = unlanded(*b, pr)
		g.Unmerged += left[b.ID]
		if left[b.ID] > 0 {
			g.UnmergedBranches = append(g.UnmergedBranches, proto.WorkUnmerged{Branch: b.Name, Unmerged: left[b.ID]})
		}
	}
	for _, f := range fs {
		g.Findings = append(g.Findings, f.WorkFinding)
	}
	if g.Memory, err = s.memory(v); err != nil {
		return g, err
	}
	g.Latest = s.latest(values(v.runs))
	g.LastReply, g.Skipped, g.Decision, g.UpdatedAt = v.LastReply, v.Skipped, v.Decision, v.UpdatedAt
	if err := s.store.DB().QueryRow(`SELECT COUNT(*) FROM bot_task_comments WHERE task_id = ?`, v.ID).Scan(&g.CommentCount); err != nil {
		return g, err
	}
	g.Revision = s.revision(v)
	g.RunsRevision = runsRevision(v, left)
	g.Actions = Actions(now, Event{Paused: v.bot.Paused, Active: v.busy(), Diff: diff, OpenPR: openPR})
	return proto.NewWorkGet(r.ID, g), nil
}

func values(rs []*Run) []Run {
	out := make([]Run, len(rs))
	for i, r := range rs {
		out[i] = *r
	}
	return out
}

// checks are h's results with a row for every criterion, said or not.
func (s *Tasks) checks(v *view, h *Handin, criteria []orch.Criterion) []proto.WorkCheck {
	said := slices.Clone(h.Checks)
	var out []proto.WorkCheck
	for _, c := range criteria {
		k := proto.WorkCheck{Criterion: c.ID, Text: c.Text, Status: proto.WorkCheckUnchecked}
		if i := slices.IndexFunc(said, func(x proto.WorkCheck) bool { return x.Criterion == c.ID }); i >= 0 {
			k = said[i]
			said = slices.Delete(said, i, i+1)
		}
		out = append(out, k)
	}
	out = append(out, said...)
	moved := v.ChangedSince
	var heads []string
	for _, b := range v.branches {
		if p, ok := placeOf(*b); ok {
			heads = append(heads, p.head)
			i := -1
			if h.Facts != nil {
				i = slices.IndexFunc(h.Facts.Branches, func(w proto.WorkBranch) bool { return w.ID == b.ID })
			}
			moved = moved || i >= 0 && h.Facts.Branches[i].Head != p.head
		}
	}
	for i := range out {
		k := &out[i]
		if k.Status == proto.WorkCheckUnchecked {
			continue
		}
		k.Outdated = moved || k.Commit != "" && len(heads) > 0 && !slices.ContainsFunc(heads, func(h string) bool { return strings.HasPrefix(h, k.Commit) })
	}
	return out
}

func (s *Tasks) putRuns(v *view, g *proto.WorkGet) {
	for _, r := range v.runs {
		w := proto.WorkRun{ID: r.ID, Kind: r.Kind, Name: r.ActorName, Agent: r.Agent, State: r.State, Round: r.Round, SessionID: r.Session, WorkerID: r.Worker, StartedAt: r.StartedAt, EndedAt: r.EndedAt,
			WorkedMs: r.WorkedMs, Usage: r.Usage, Report: r.Report, Error: r.Error, Continued: r.Continued}
		if r.Kind == proto.WorkRunOwn || r.Kind == proto.WorkRunHandoff {
			w.Actor = r.Actor
		}
		if b := v.branch(r.BranchID); b != nil {
			w.Branch = b.Name
		}
		if r.Session != "" {
			w.SessionOpen = s.host.SessionOpen(r.Session)
			x, err := s.store.Session(r.Session)
			w.LogGone = err == nil && x == nil
			if x != nil {
				w.Tree = x.Cwd
				_, err := os.Stat(x.Cwd)
				w.TreeOpen = x.Cwd != "" && err == nil
			}
			if t := s.store.LastTurn(r.Session); r.Active() && t.ID > r.LastTurn && t.EndedAt == 0 && t.StartedAt > 0 {
				w.WorkedMs += v.now - t.StartedAt - s.store.Waited(r.Session, t.StartedAt, v.now)
			}
		}
		g.Runs = append(g.Runs, w)
		g.Totals.Runs++
		g.Totals.WorkedMs += w.WorkedMs
		if r.Usage != nil {
			g.Totals.Reported++
			g.Totals.Usage = plus(g.Totals.Usage, r.Usage)
		}
	}
}

func (s *Tasks) memory(v *view) ([]proto.WorkMemory, error) {
	drafts, err := s.bots.Drafts(v.now)
	var out []proto.WorkMemory
	for _, d := range drafts {
		if d.Kind != botstore.DraftMemory || d.Status != botstore.DraftOpen || d.Proposer != v.BotID {
			continue
		}
		var m botstore.MemoryDraft
		if json.Unmarshal(d.Body, &m) == nil && m.BotTask == v.ID {
			out = append(out, proto.WorkMemory{ID: d.ID, Quote: m.Quote, Text: m.Text, Project: m.Project})
		}
	}
	return out, err
}

// prOf is the pull request of b, as GitHub last said; nil for none.
func (s *Tasks) prOf(ctx context.Context, b Branch) *proto.WorkPRState {
	if checkedOut(b.Tree) != "" {
		if pr := s.host.PR(ctx, b.Tree); pr != nil {
			return &proto.WorkPRState{Repo: cmp.Or(repoOf(pr.URL), b.PR.Repo), Number: pr.Number, URL: pr.URL, State: pr.State, Draft: pr.Draft, Runs: pr.Runs}
		}
	}
	if b.PR.Number == 0 {
		return nil
	}
	return &proto.WorkPRState{Repo: b.PR.Repo, Number: b.PR.Number, URL: "https://github.com/" + b.PR.Repo + "/pull/" + strconv.Itoa(b.PR.Number), Problem: "failed"}
}

// repoOf is owner/name of a pull request's address.
func repoOf(url string) string {
	_, rest, _ := strings.Cut(url, "://")
	if parts := strings.Split(rest, "/"); len(parts) >= 3 {
		return parts[1] + "/" + parts[2]
	}
	return ""
}

// branchNow reads b where it can still be read: its worktree, the branch itself, its pull request, or what the last
// hand-in saved.
func (s *Tasks) branchNow(ctx context.Context, v *view, b Branch, scope string) (w proto.WorkBranch, rewritten, ok bool) {
	pr := s.prOf(ctx, b)
	if p, found := placeOf(b); found {
		if w, rewritten, err := readBranch(s.git, p, b, scope); err == nil {
			w.PR = pr
			return w, rewritten, true
		}
	}
	if pr != nil {
		if fs, err := s.host.PRFiles(ctx, b.Project, proto.PRRef{Repo: pr.Repo, Number: pr.Number}); err == nil {
			w = proto.WorkBranch{ID: b.ID, Branch: b.Name, Base: b.Base, Source: proto.WorkFromPR, PR: pr}
			for _, f := range fs {
				w.Files = append(w.Files, proto.WorkFileChange{Path: f.Name, Status: letter(f.Status), Added: f.Additions, Removed: f.Deletions})
			}
			return w, false, true
		}
	}
	if f := v.newestFacts(); f != nil {
		if i := slices.IndexFunc(f.Branches, func(w proto.WorkBranch) bool { return w.ID == b.ID }); i >= 0 {
			return kept(f.Branches[i], pr), false, true
		}
	}
	return w, false, false
}

// kept is a branch as a hand-in saved it.
func kept(w proto.WorkBranch, pr *proto.WorkPRState) proto.WorkBranch {
	w.Source, w.Uncommitted = proto.WorkFromSaved, nil
	if pr != nil {
		w.PR = pr
	}
	return w
}

// letter is git's letter for GitHub's word.
func letter(status string) string {
	switch status {
	case "added":
		return "A"
	case "removed":
		return "D"
	case "renamed":
		return "R"
	}
	return "M"
}

func (s *Tasks) Changes(ctx context.Context, r proto.BotTaskRequest) (proto.WorkChanges, error) {
	c := proto.WorkChanges{BotID: r.BotID, TaskID: r.TaskID, Scope: r.Scope}
	v, err := s.mine(r)
	if err != nil {
		return c, err
	}
	h := v.lastHandin()
	if r.Round > 0 {
		h = nil
		for _, x := range v.handins {
			if x.Round == r.Round && x.Facts != nil {
				h = x
			}
		}
		if h != nil {
			for _, w := range h.Facts.Branches {
				c.Branches = append(c.Branches, kept(w, nil))
			}
		}
	} else {
		for _, b := range v.branches {
			if name := checkedOut(b.Tree); name != "" {
				b.Name = name
			}
			w, rewritten, ok := s.branchNow(ctx, v, *b, r.Scope)
			if ok && (len(w.Files) > 0 || len(w.Commits) > 0 || len(w.Uncommitted) > 0 || w.PR != nil) {
				c.Branches = append(c.Branches, w)
				c.Rewritten = c.Rewritten || rewritten
			}
		}
	}
	pr := false
	for _, w := range c.Branches {
		pr = pr || w.PR != nil
		for _, f := range w.Files {
			c.Added += f.Added
			c.Removed += f.Removed
		}
	}
	c.NoPR = h != nil && claimsPR(h.Summary) && !pr
	return proto.NewWorkChanges(r.ID, c), nil
}

func (s *Tasks) Diff(ctx context.Context, r proto.BotTaskRequest) (proto.WorkPatch, error) {
	v, err := s.mine(r)
	if err != nil {
		return proto.WorkPatch{}, err
	}
	b := v.branch(r.BranchID)
	if b == nil {
		return proto.WorkPatch{}, refuse(orch.CodeNotFound, "This branch is none of the task's")
	}
	if name := checkedOut(b.Tree); name != "" {
		b.Name = name
	}
	if p, ok := placeOf(*b); ok {
		d, err := readDiff(s.git, p, *b, r.Scope, r.Path, r.Uncommitted)
		if err != nil {
			return proto.WorkPatch{}, refuse(orch.CodeNotFound, err.Error())
		}
		return proto.NewWorkPatch(r.ID, r.BotID, r.TaskID, b.ID, d), nil
	}
	if pr := s.prOf(ctx, *b); pr != nil {
		fs, err := s.host.PRFiles(ctx, b.Project, proto.PRRef{Repo: pr.Repo, Number: pr.Number})
		if i := slices.IndexFunc(fs, func(f proto.ProofFile) bool { return f.Name == r.Path }); err == nil && i >= 0 {
			return proto.NewWorkPatch(r.ID, r.BotID, r.TaskID, b.ID, gitview.OfPatch(r.Path, fs[i].Patch)), nil
		}
	}
	return proto.WorkPatch{}, refuse(orch.CodeNotFound, "The diff is no longer available")
}

// File reads a file of the task's: one it came with, or one attached as proof.
func (s *Tasks) File(r proto.BotTaskRequest) (proto.WorkBlob, error) {
	v, err := s.mine(r)
	if err != nil {
		return proto.WorkBlob{}, err
	}
	ps, err := proofs(s.store.DB(), v.ID)
	if err != nil {
		return proto.WorkBlob{}, err
	}
	if !slices.ContainsFunc(ps, func(p Proof) bool { return p.FileID == r.FileID }) && !slices.ContainsFunc(v.Files, func(f proto.WorkFile) bool { return f.FileID == r.FileID }) {
		return proto.WorkBlob{}, refuse(orch.CodeNotFound, "This file is none of the task's")
	}
	name, data, err := s.bots.SentFile(r.BotID, r.FileID)
	if errors.Is(err, botstore.ErrNoFile) {
		return proto.WorkBlob{}, refuse(orch.CodeNotFound, err.Error())
	}
	return proto.NewWorkBlob(r.ID, r.BotID, r.TaskID, r.FileID, name, data), err
}

func (s *Tasks) PR(ctx context.Context, r proto.BotTaskRequest) (proto.WorkPR, error) {
	v, err := s.mine(r)
	if err != nil {
		return proto.WorkPR{}, err
	}
	b := v.branch(r.BranchID)
	if b == nil {
		return proto.WorkPR{}, refuse(orch.CodeNotFound, "This branch is none of the task's")
	}
	p, err := s.host.Prove(ctx, v.bot, b.Tree, b.Name)
	return proto.NewWorkPR(r.ID, r.BotID, r.TaskID, b.ID, p), err
}
