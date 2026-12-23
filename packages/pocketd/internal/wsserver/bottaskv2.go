package wsserver

import (
	"cmp"
	"context"
	"crypto/rand"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/bottask"
	"pocketd/internal/hosts"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/registry"
	"pocketd/internal/worktree"
)

type BotTasks interface {
	bottask.Service
	hosts.TaskMirror
	NeedsBranch(project, name string) bool
}

const workTimeout = 3 * time.Minute

func (c *conn) botTaskVerb(m proto.ClientMessage) error {
	s := c.s
	if s.BotTasks == nil || s.Bots == nil || !slices.Contains(c.caps, proto.CapBotTasksV2) {
		return proto.ErrMalformed
	}
	r := *m.BotTask
	if r.Type == "bot.starters" {
		c.send(proto.NewBotStarters(r.ID, starterList()))
		return nil
	}
	if !slices.Contains(c.caps, proto.CapBotsHost) {
		r.Automation = nil
	}
	if r.Type == "bottask.list" && r.Unwatch {
		s.workFeeds.Delete(c)
		c.send(proto.NewWorkList(r.ID, nil, proto.WorkCounts{}, nil, ""))
		return nil
	}
	linked := slices.Contains(c.caps, proto.CapBotsHost)
	var theirs []string
	if linked {
		var err error
		if theirs, err = c.scopeToComputer(&r); err != nil {
			c.workDone(r.ID, err)
			return nil
		}
	}
	if r.Type == "bottask.list" {
		// Watched before the read, so a change committed in between is told rather than missed.
		var bots []string
		if linked {
			// A link lists one bot's task again as it changes, and still watches the others.
			watched, _ := s.workFeeds.Load(c)
			had, _ := watched.([]string)
			bots = append(append([]string{}, had...), theirs...)
			slices.Sort(bots)
			bots = slices.Compact(bots)
		}
		c.watchWork(bots)
		if linked && len(r.BotIDs) == 0 {
			c.send(proto.NewWorkList(r.ID, nil, proto.WorkCounts{}, nil, ""))
			return nil
		}
	}
	go func() {
		ctx, cancel := context.WithTimeout(c.ctx, workTimeout)
		defer cancel()
		reply, err := s.work(ctx, r, linked)
		if err != nil {
			c.workDone(r.ID, err)
			return
		}
		c.send(reply)
	}()
	return nil
}

// The link says nothing of which computer it is, so the first bot it names does. watch has as well the bots never
// opened here, whose tasks are told of once they are.
func (c *conn) scopeToComputer(r *proto.BotTaskRequest) (watch []string, err error) {
	named := r.BotIDs
	if r.Type != "bottask.list" {
		named = []string{r.BotID}
	}
	if len(named) == 0 {
		return nil, &orch.Failure{Code: orch.CodeInvalid, Message: "Name the bots"}
	}
	var theirs []string
	for _, id := range named {
		b, err := c.s.Bots.Bot(id)
		switch {
		case errors.Is(err, botstore.ErrUnknown):
			watch = append(watch, id)
			continue
		case err != nil:
			return nil, err
		case b.Host == "" || c.workOwner != "" && b.Host != c.workOwner:
			continue
		}
		c.workOwner = b.Host
		theirs = append(theirs, id)
		watch = append(watch, id)
	}
	if r.Type == "bottask.list" {
		r.BotIDs = theirs
		return watch, nil
	}
	if len(theirs) == 0 {
		return nil, botstore.ErrUnknown
	}
	// Paths are each computer's own, so the other names its project.
	if r.Project != "" {
		f := c.s.registryFile()
		i := slices.IndexFunc(f.Projects, func(p string) bool { return f.Name(p) == r.Project })
		switch {
		case i >= 0:
			r.Project = f.Projects[i]
		case r.Automation != nil && r.Automation.ResultsTo == proto.ResultsHome:
			// The Home chat runs in no project.
			r.Project = ""
		default:
			return nil, &orch.Failure{Code: orch.CodeInvalid, Message: "The bot's computer has no project named " + r.Project}
		}
	}
	return watch, nil
}

func (s *Server) registryFile() registry.File {
	if s.Registry == nil {
		return registry.File{}
	}
	return s.Registry.Load()
}

func (c *conn) watchWork(bots []string) {
	if _, watched := c.s.workFeeds.Swap(c, bots); !watched {
		context.AfterFunc(c.ctx, func() { c.s.workFeeds.Delete(c) })
	}
}

func (s *Server) BotTasksChanged(botID, taskID string, sections ...string) {
	msg := proto.NewWorkChanged(botID, taskID, sections)
	s.workFeeds.Range(func(k, v any) bool {
		if bots := v.([]string); bots == nil || botID == "" || slices.Contains(bots, botID) {
			go k.(*conn).send(msg)
		}
		return true
	})
	if botID == "" || slices.Contains(sections, proto.WorkSectionList) {
		go s.attentionChanged(botID)
	}
}

func (s *Server) attentionChanged(botID string) {
	if s.Bots == nil {
		return
	}
	bots, err := s.Bots.Bots()
	if err != nil {
		log.Printf("bots: tasks: %v", err)
		return
	}
	for _, b := range bots {
		if botID != "" && b.ID != botID {
			continue
		}
		now := s.attention(b)
		if was, _ := s.attentions.Swap(b.ID, now); was != now && (was != nil || now != "") {
			s.Bots.Touch()
		}
	}
}

func (s *Server) attention(b botstore.Bot) string {
	if s.BotTasks == nil {
		return ""
	}
	most := s.BotTasks.Attention(b.ID)
	if b.RunsOn == "" || most == proto.WorkStateNeeds {
		return most
	}
	for _, row := range s.mirrorRows(b.ID) {
		if row.Host != b.RunsOn {
			continue
		}
		switch row.State {
		case proto.WorkStateNeeds:
			return row.State
		case proto.WorkStateReview:
			most = row.State
		}
	}
	return most
}

func (s *Server) mirrorRows(botID string) []proto.WorkRow {
	kept, err := s.BotTasks.MirrorRows(botID)
	if err != nil {
		log.Printf("bots: tasks: %v", err)
	}
	var rows []proto.WorkRow
	for _, m := range kept {
		var row proto.WorkRow
		if json.Unmarshal(m.Body, &row) == nil {
			row.Host = m.Host
			rows = append(rows, row)
		}
	}
	return rows
}

func (c *conn) workDone(id string, err error) {
	var refused *proto.Error
	var failure *orch.Failure
	var old hosts.Outdated
	var away hosts.Offline
	switch {
	case errors.As(err, &refused):
		reply := *refused
		reply.ID = id
		c.send(reply)
	case errors.As(err, &old):
		c.send(proto.NewErrorCode(id, proto.CodeHostOutdated, old.Error()))
	case errors.As(err, &away):
		c.send(proto.NewErrorCode(id, orch.CodeUnavailable, away.Name+" is offline. Reconnect to make changes."))
	case errors.Is(err, botstore.ErrUnknown):
		c.send(proto.NewErrorCode(id, proto.CodeUnknownBot, "This bot no longer exists"))
	case errors.As(err, &failure):
		c.send(proto.NewErrorCode(id, failure.Code, failure.Message))
	default:
		log.Printf("bots: tasks: %v", err)
		c.send(proto.NewError(id, err.Error()))
	}
}

// linked: another computer's pocketd asks, which never gets an answer from a third.
func (s *Server) work(ctx context.Context, r proto.BotTaskRequest, linked bool) (any, error) {
	if r.Type == "bottask.list" {
		if !linked {
			return s.workList(ctx, r)
		}
		l, err := s.BotTasks.List(r)
		if err != nil {
			return nil, err
		}
		return proto.NewWorkList(r.ID, l.Rows, l.Counts, nil, l.Cursor), nil
	}
	b, err := s.Bots.Bot(r.BotID)
	if err != nil {
		return nil, err
	}
	if r.Type == "bottask.create" {
		if b.RunsOn != "" && !linked {
			return s.workThere(ctx, b, b.RunsOn, r)
		}
		if r.Automation != nil {
			return s.fireHere(r)
		}
		return s.workHere(ctx, r)
	}
	if linked {
		return s.workHere(ctx, r)
	}
	// The mirror is asked first: most changes to a bot that runs elsewhere are refused here without a look for the task.
	row, kept, err := s.BotTasks.Mirror("", b.ID, r.TaskID, bottask.MirrorRow)
	if err != nil {
		return nil, err
	}
	if kept {
		return s.workAway(ctx, b, row.Host, r)
	}
	reply, err := s.workHere(ctx, r)
	if b.RunsOn == "" || !isNotFound(err) {
		return reply, err
	}
	return s.workAway(ctx, b, b.RunsOn, r)
}

func isNotFound(err error) bool {
	var f *orch.Failure
	return errors.As(err, &f) && f.Code == orch.CodeNotFound
}

func (s *Server) workHere(ctx context.Context, r proto.BotTaskRequest) (any, error) {
	t := s.BotTasks
	switch r.Type {
	case "bottask.get":
		g, err := t.Get(ctx, r)
		if err != nil {
			return nil, err
		}
		return proto.NewWorkGet(r.ID, g), nil
	case "bottask.changes":
		c, err := t.Changes(ctx, r)
		if err != nil {
			return nil, err
		}
		return proto.NewWorkChanges(r.ID, c), nil
	case "bottask.diff":
		d, err := t.Diff(ctx, r)
		if err != nil {
			return nil, err
		}
		return proto.NewWorkPatch(r.ID, d.BotID, d.TaskID, d.BranchID, d.Diff), nil
	case "bottask.activity":
		a, err := t.Activity(r)
		if err != nil {
			return nil, err
		}
		return proto.NewWorkActivity(r.ID, a.BotID, a.TaskID, a.Events, a.Cursor), nil
	case "bottask.comments":
		c, err := t.Comments(r)
		if err != nil {
			return nil, err
		}
		return proto.NewWorkComments(r.ID, c.BotID, c.TaskID, c.Comments, c.Cursor), nil
	case "bottask.file":
		f, err := t.File(r)
		if err != nil {
			return nil, err
		}
		return proto.NewWorkBlob(r.ID, f.BotID, f.TaskID, f.FileID, f.Name, f.Data), nil
	case "bottask.pr":
		p, err := t.PR(ctx, r)
		if err != nil {
			return nil, err
		}
		return proto.NewWorkPR(r.ID, p.BotID, p.TaskID, p.BranchID, p.Proof), nil
	}
	d, err := t.Do(ctx, r)
	if err != nil {
		return nil, err
	}
	return proto.NewWorkDone(r.ID, d.BotID, d.TaskID, d.Row), nil
}

func (s *Server) fireHere(r proto.BotTaskRequest) (any, error) {
	a := *r.Automation
	a.BotID, a.Folder = r.BotID, r.Project
	task, skipped, err := s.Fire(a)
	if task == "" {
		return nil, err
	}
	l, err := s.BotTasks.List(proto.BotTaskRequest{BotIDs: []string{r.BotID}, TaskIDs: []string{task}})
	if err != nil {
		return nil, err
	}
	done := proto.NewWorkDone(r.ID, r.BotID, task, nil)
	done.Skipped = skipped
	if len(l.Rows) > 0 {
		done.Row = &l.Rows[0]
	}
	return done, nil
}

// FireThere opens the task of a's firing on the computer its bot b runs on.
func (s *Server) FireThere(ctx context.Context, b botstore.Bot, a proto.Automation) (task string, skipped bool, err error) {
	id := "fire_" + rand.Text()
	// Its folder may be a worktree, which the other computer doesn't have.
	project, _ := worktree.Resolve(s.registryFile(), a.Folder)
	reply, err := s.workThere(ctx, b, b.RunsOn, proto.BotTaskRequest{Type: "bottask.create", ID: id, RequestID: id, BotID: b.ID,
		Project: project, Text: strings.ToValidUTF8(a.Prompt[:min(len(a.Prompt), proto.MaxWorkText)], ""), Automation: &a})
	if err != nil {
		return "", false, err
	}
	done, ok := reply.(proto.WorkDone)
	if !ok {
		return "", false, errors.New(b.Name + "'s computer didn't say which task it opened")
	}
	return done.TaskID, done.Skipped, nil
}

// TaskThere is the last this computer heard of a task on another; ok is false once it is gone. A bot that moved off that
// computer was stopped there, which it may be offline to say.
func (s *Server) TaskThere(bot, task string) (row proto.WorkRow, ok bool) {
	kept, ok, err := s.BotTasks.Mirror("", bot, task, bottask.MirrorRow)
	if err != nil || !ok || json.Unmarshal(kept.Body, &row) != nil {
		return row, false
	}
	if b, err := s.Bots.Bot(bot); err == nil && b.RunsOn != kept.Host && unfinished(row) {
		row.State, row.Reason = proto.WorkStateNeeds, proto.WorkReasonStopped
	}
	return row, true
}

func unfinished(r proto.WorkRow) bool {
	return r.State == proto.WorkStatePlanned || r.State == proto.WorkStateWorking || r.Reason == proto.WorkReasonQuestion || r.Reason == proto.WorkReasonPermission
}

func isRead(verb string) bool {
	switch verb {
	case "bottask.get", "bottask.changes", "bottask.diff", "bottask.activity", "bottask.comments", "bottask.file", "bottask.pr":
		return true
	}
	return false
}

func (s *Server) workAway(ctx context.Context, b botstore.Bot, host string, r proto.BotTaskRequest) (any, error) {
	if host != b.RunsOn {
		if !isRead(r.Type) {
			return nil, &orch.Failure{Code: orch.CodeUnavailable, Message: "This task stayed on " + s.hostName(host) + ", where it was opened. It can only be shown."}
		}
		return s.workSaved(b, host, r)
	}
	reply, err := s.workThere(ctx, b, host, r)
	var refused *proto.Error
	if err != nil && isRead(r.Type) && !errors.As(err, &refused) {
		saved, none := s.workSaved(b, host, r)
		// A host that is up but too old is not one to bring online.
		var old hosts.Outdated
		if none != nil && errors.As(err, &old) {
			return nil, err
		}
		return saved, none
	}
	return reply, err
}

func (s *Server) hostName(id string) string {
	if s.Hosts != nil {
		for _, h := range s.Hosts.List() {
			if h.ID == id {
				return h.Name
			}
		}
	}
	return id
}

const followWait = 3 * time.Second

func (s *Server) workThere(ctx context.Context, b botstore.Bot, host string, r proto.BotTaskRequest) (any, error) {
	if s.TaskHosts == nil {
		return nil, &orch.Failure{Code: orch.CodeUnavailable, Message: "Linked hosts are off"}
	}
	switch r.Type {
	case "bottask.file":
		if f, ok := s.keptFile(b.ID, r); ok {
			return f, nil
		}
	case "bottask.create":
		for _, id := range r.FileIDs {
			path, err := s.Bots.FilePath(b.ID, id)
			if err != nil {
				return nil, err
			}
			data, err := os.ReadFile(path)
			if err != nil {
				return nil, err
			}
			if err := s.Hosts.PutBotFile(ctx, host, b.ID, id, filepath.Base(path), data); err != nil {
				return nil, err
			}
		}
		if f := s.registryFile(); r.Project != "" {
			if !slices.Contains(f.Projects, r.Project) {
				return nil, &orch.Failure{Code: orch.CodeInvalid, Message: "This project is no longer in Zoes"}
			}
			r.Project = f.Name(r.Project)
		}
	}
	raw, err := s.TaskHosts.Call(ctx, host, r)
	if err != nil {
		return nil, err
	}
	reply, err := s.fromHost(host, r.ID, raw)
	if err != nil {
		return nil, err
	}
	s.keepReply(host, r, raw, reply)
	if r.Type == "bottask.get" {
		// A host slow to say more of a session doesn't hold the reply.
		follow, cancel := context.WithTimeout(ctx, followWait)
		defer cancel()
		s.TaskHosts.Follow(follow, host, raw)
	}
	return reply, nil
}

func (s *Server) keptFile(botID string, r proto.BotTaskRequest) (proto.WorkBlob, bool) {
	name, data, err := s.Bots.SentFile(botID, r.FileID)
	if err != nil {
		return proto.WorkBlob{}, false
	}
	return proto.NewWorkBlob(r.ID, botID, r.TaskID, r.FileID, name, data), true
}

func (s *Server) keepReply(host string, r proto.BotTaskRequest, raw []byte, reply any) {
	save := func(taskID, part string, body []byte) {
		if err := s.BotTasks.SaveMirror(bottask.Mirrored{Host: host, BotID: r.BotID, TaskID: taskID, Part: part, Body: body, UpdatedAt: time.Now().UnixMilli()}); err != nil {
			log.Printf("bots: tasks: %v", err)
		}
	}
	switch v := reply.(type) {
	case proto.WorkGet:
		if r.Round == 0 {
			save(r.TaskID, bottask.MirrorGet, raw)
		}
	case proto.WorkChanges:
		if r.Round == 0 && r.Scope != proto.WorkScopeRound {
			save(r.TaskID, bottask.MirrorChanges, raw)
		}
	case proto.WorkActivity:
		if r.Cursor == "" {
			save(r.TaskID, bottask.MirrorActivity, raw)
		}
	case proto.WorkComments:
		if r.Cursor == "" {
			save(r.TaskID, bottask.MirrorComments, raw)
		}
	case proto.WorkBlob:
		if err := s.Bots.PutFile(r.BotID, v.FileID, v.Name, v.Data); err != nil {
			log.Printf("bots: keeping %s: %v", v.FileID, err)
		}
	case proto.WorkDone:
		var done struct{ Row json.RawMessage }
		if json.Unmarshal(raw, &done) != nil {
			return
		}
		if v.Row != nil {
			save(v.TaskID, bottask.MirrorRow, done.Row)
		} else if err := s.BotTasks.DropMirror(host, r.BotID, v.TaskID); err != nil {
			log.Printf("bots: tasks: %v", err)
		}
		s.BotTasksChanged(r.BotID, v.TaskID, proto.WorkSectionList, proto.WorkSectionGet)
	}
}

func (s *Server) fromHost(host, id string, raw []byte) (any, error) {
	var head struct{ Type string }
	if err := json.Unmarshal(raw, &head); err != nil {
		return nil, err
	}
	tag := func(v *string) {
		if *v != "" && !hosts.Tagged(*v) {
			*v = hosts.Tag(host, *v)
		}
	}
	f := s.registryFile()
	row := func(r *proto.WorkRow) { hostRow(r, host, f) }
	switch head.Type {
	case "bottask.get":
		return decodeReply(raw, func(g *proto.WorkGet) {
			g.ID = id
			row(&g.Row)
			for i := range g.Runs {
				tag(&g.Runs[i].SessionID)
			}
			for i := range g.Asks {
				tag(&g.Asks[i].RequestID)
				tag(&g.Asks[i].AgentID)
			}
		})
	case "bottask.changes":
		return decodeReply(raw, func(c *proto.WorkChanges) { c.ID = id })
	case "bottask.diff":
		return decodeReply(raw, func(p *proto.WorkPatch) { p.ID, p.Diff.ID = id, id })
	case "bottask.activity":
		return decodeReply(raw, func(a *proto.WorkActivity) {
			a.ID = id
			for i := range a.Events {
				tag(&a.Events[i].RequestID)
			}
		})
	case "bottask.comments":
		return decodeReply(raw, func(c *proto.WorkComments) { c.ID = id })
	case "bottask.file":
		return decodeReply(raw, func(b *proto.WorkBlob) { b.ID = id })
	case "bottask.pr":
		return decodeReply(raw, func(p *proto.WorkPR) { p.ID, p.Proof.ID = id, id })
	}
	return decodeReply(raw, func(d *proto.WorkDone) {
		d.ID = id
		if d.Row != nil {
			row(d.Row)
		}
	})
}

func decodeReply[T any](raw []byte, change func(*T)) (any, error) {
	var v T
	if err := json.Unmarshal(raw, &v); err != nil {
		return nil, err
	}
	change(&v)
	return v, nil
}

// The project is under its id here, matched by name.
func hostRow(r *proto.WorkRow, host string, f registry.File) {
	r.Host = host
	if id := projectNamed(f, r.ProjectName); id != "" {
		r.Project = id
	}
}

func (s *Server) workSaved(b botstore.Bot, host string, r proto.BotTaskRequest) (any, error) {
	gone := &orch.Failure{Code: orch.CodeUnavailable, Message: s.hostName(host) + " needs to be online to show this."}
	var part string
	switch r.Type {
	case "bottask.get":
		part = bottask.MirrorGet
	case "bottask.changes":
		if r.Round == 0 && r.Scope != proto.WorkScopeRound {
			part = bottask.MirrorChanges
		}
	case "bottask.activity":
		if r.Cursor == "" {
			part = bottask.MirrorActivity
		}
	case "bottask.comments":
		if r.Cursor == "" {
			part = bottask.MirrorComments
		}
	case "bottask.file":
		if f, ok := s.keptFile(b.ID, r); ok {
			return f, nil
		}
		gone.Message = s.hostName(host) + " needs to be online to show this file."
	case "bottask.diff":
		gone.Message = s.hostName(host) + " needs to be online to show this diff."
	}
	if part == "" {
		return nil, gone
	}
	m, ok, err := s.BotTasks.Mirror(host, b.ID, r.TaskID, part)
	if err != nil {
		return nil, err
	}
	if !ok {
		return nil, gone
	}
	reply, err := s.fromHost(host, r.ID, m.Body)
	switch v := reply.(type) {
	case proto.WorkGet:
		v.Copy, v.Row.Copy, v.UpdatedAt = true, true, m.UpdatedAt
		v.Actions, v.Asks = []string{}, nil
		return v, err
	case proto.WorkChanges:
		v.Copy = true
		return v, err
	}
	return reply, err
}

func (s *Server) workList(ctx context.Context, r proto.BotTaskRequest) (proto.WorkList, error) {
	bots, err := s.Bots.Bots()
	if err != nil {
		return proto.WorkList{}, err
	}
	var away []proto.WorkRow
	matched := map[[2]string]bool{} // tasks whose request, saved here, has the query
	linked := map[string]*proto.WorkHost{}
	asked := map[string][]string{} // host → the bots whose rows the query is asked of it for
	host := func(id string) *proto.WorkHost {
		if h := linked[id]; h != nil {
			return h
		}
		h := &proto.WorkHost{Host: id, Name: s.hostName(id), State: proto.WorkHostOffline}
		if s.TaskHosts != nil {
			h.State, h.UpdatedAt = s.TaskHosts.Status(id)
		}
		linked[id] = h
		return h
	}
	f := s.registryFile()
	for _, b := range bots {
		if len(r.BotIDs) > 0 && !slices.Contains(r.BotIDs, b.ID) {
			continue
		}
		if b.RunsOn != "" {
			host(b.RunsOn)
			asked[b.RunsOn] = append(asked[b.RunsOn], b.ID)
		}
		kept, err := s.BotTasks.MirrorRows(b.ID)
		if err != nil {
			return proto.WorkList{}, err
		}
		for _, m := range kept {
			var row proto.WorkRow
			if json.Unmarshal(m.Body, &row) != nil {
				continue
			}
			hostRow(&row, m.Host, f)
			h := host(m.Host)
			h.UpdatedAt = max(h.UpdatedAt, m.UpdatedAt)
			row.Copy = m.Host != b.RunsOn || h.State != proto.WorkHostOnline
			away = append(away, row)
			if r.Query == "" {
				continue
			}
			asked, ok, err := s.BotTasks.Mirror(m.Host, b.ID, m.TaskID, hosts.MirrorRequest)
			if err != nil {
				return proto.WorkList{}, err
			}
			if ok && strings.Contains(strings.ToLower(string(asked.Body)), strings.ToLower(r.Query)) {
				matched[[2]string{b.ID, m.TaskID}] = true
			}
		}
	}
	if len(linked) == 0 {
		l, err := s.BotTasks.List(r)
		if err != nil {
			return proto.WorkList{}, err
		}
		return proto.NewWorkList(r.ID, l.Rows, l.Counts, nil, l.Cursor), nil
	}
	all := r
	all.Limit, all.Cursor = -1, ""
	local, err := s.BotTasks.List(all)
	if err != nil {
		return proto.WorkList{}, err
	}
	maps.Copy(matched, s.matchedThere(ctx, asked, r))
	l, err := mergeWork(local, away, r, matched)
	if err != nil {
		return proto.WorkList{}, err
	}
	for _, h := range linked {
		l.Hosts = append(l.Hosts, *h)
	}
	slices.SortFunc(l.Hosts, func(a, b proto.WorkHost) int { return cmp.Compare(a.Host, b.Host) })
	return proto.NewWorkList(r.ID, l.Rows, l.Counts, l.Hosts, l.Cursor), nil
}

func (s *Server) matchedThere(ctx context.Context, asked map[string][]string, r proto.BotTaskRequest) map[[2]string]bool {
	matched := map[[2]string]bool{}
	if r.Query == "" || s.TaskHosts == nil {
		return matched
	}
	for host, bots := range asked {
		if state, _ := s.TaskHosts.Status(host); state != proto.WorkHostOnline {
			continue
		}
		q := proto.BotTaskRequest{Type: "bottask.list", BotIDs: bots, States: r.States, Query: r.Query}
		rows, err := everyRow(func(r proto.BotTaskRequest) (json.RawMessage, error) { return s.TaskHosts.Call(ctx, host, r) }, q)
		if err != nil {
			log.Printf("bots: searching the tasks on %s: %v", host, err)
		}
		for _, row := range rows {
			matched[[2]string{row.BotID, row.TaskID}] = true
		}
	}
	return matched
}

// Up to the first page that fails.
func everyRow(call func(proto.BotTaskRequest) (json.RawMessage, error), r proto.BotTaskRequest) ([]proto.WorkRow, error) {
	var rows []proto.WorkRow
	for {
		raw, err := call(r)
		var l proto.WorkList
		if err == nil {
			err = json.Unmarshal(raw, &l)
		}
		if err != nil {
			return rows, err
		}
		rows = append(rows, l.Rows...)
		if r.Cursor = l.Cursor; r.Cursor == "" {
			return rows, nil
		}
	}
}

func mergeWork(local proto.WorkList, away []proto.WorkRow, r proto.BotTaskRequest, matched map[[2]string]bool) (proto.WorkList, error) {
	here := map[[2]string]bool{}
	for _, row := range local.Rows {
		here[[2]string{row.BotID, row.TaskID}] = true
	}
	rows, counts := local.Rows, local.Counts
	quiet := slices.Equal(r.States, []string{proto.WorkStateClosed})
	for _, row := range away {
		key := [2]string{row.BotID, row.TaskID}
		if here[key] || row.Quiet && !quiet && len(r.TaskIDs) == 0 || len(r.Projects) > 0 && !slices.Contains(r.Projects, row.Project) ||
			r.Query != "" && !matched[key] && !strings.Contains(strings.ToLower(row.Title), strings.ToLower(r.Query)) {
			continue
		}
		counts.Add(row.State)
		if len(r.States) > 0 && !slices.Contains(r.States, row.State) || len(r.TaskIDs) > 0 && !slices.Contains(r.TaskIDs, row.TaskID) {
			continue
		}
		rows = append(rows, row)
	}
	if r.CountOnly {
		return proto.WorkList{Counts: counts}, nil
	}
	oneBot := len(r.BotIDs) == 1
	bottask.SortRows(rows, oneBot)
	rows, next, err := bottask.PageRows(rows, r, oneBot)
	return proto.WorkList{Rows: rows, Counts: counts, Cursor: next}, err
}

// A task that can't be opened again stays.
func (s *Server) moveWork(ctx context.Context, botID, from string) {
	if s.BotTasks == nil {
		return
	}
	b, err := s.waitMoved(ctx, botID)
	if err != nil {
		log.Printf("bots: moving the tasks of %s: %v", botID, err)
		return
	}
	at := func(host string, r proto.BotTaskRequest) (any, error) {
		if host == "" {
			return s.workHere(ctx, r)
		}
		return s.workThere(ctx, b, host, r)
	}
	planned := proto.BotTaskRequest{Type: "bottask.list", BotIDs: []string{botID}, States: []string{proto.WorkStatePlanned}}
	var rows []proto.WorkRow
	if from == "" {
		planned.Limit = -1
		l, err := s.BotTasks.List(planned)
		if err != nil {
			log.Printf("bots: moving the tasks of %s: %v", botID, err)
			return
		}
		rows = l.Rows
	} else {
		if s.TaskHosts == nil {
			return
		}
		rows, err = everyRow(func(r proto.BotTaskRequest) (json.RawMessage, error) { return s.TaskHosts.Call(ctx, from, r) }, planned)
		if err != nil {
			log.Printf("bots: the planned tasks of %s stay on %s: %v", botID, from, err)
			return
		}
		for i := range rows {
			hostRow(&rows[i], from, s.registryFile())
		}
	}
	// Opened again, a task has only its owner's words: one that waits for Start would start by itself, and one sent back
	// would lose its feedback.
	rows = slices.DeleteFunc(rows, func(r proto.WorkRow) bool { return r.Reason == proto.WorkReasonStart || r.Round > 1 })
	// In queue order, so they queue again as they were.
	slices.SortStableFunc(rows, func(a, b proto.WorkRow) int { return cmp.Compare(queuePosition(a), queuePosition(b)) })
	for _, row := range rows {
		if err := s.moveTask(ctx, b, from, row, at); err != nil {
			log.Printf("bots: moving task %s of %s: %v", row.TaskID, botID, err)
		}
	}
}

func queuePosition(r proto.WorkRow) int {
	if r.Queue == nil {
		return 0
	}
	return r.Queue.Position
}

const moveWait = 2 * time.Minute

func (s *Server) waitMoved(ctx context.Context, botID string) (botstore.Bot, error) {
	ctx, cancel := context.WithTimeout(ctx, moveWait)
	defer cancel()
	for {
		b, err := s.Bots.Bot(botID)
		if err != nil || b.RunsOn == "" || hosts.Tagged(b.RemoteHome) && strings.HasPrefix(b.RemoteHome, hosts.Tag(b.RunsOn, "")) {
			return b, err
		}
		select {
		case <-ctx.Done():
			return b, ctx.Err()
		case <-time.After(500 * time.Millisecond):
		}
	}
}

func (s *Server) moveTask(ctx context.Context, b botstore.Bot, from string, row proto.WorkRow, at func(string, proto.BotTaskRequest) (any, error)) error {
	old := proto.BotTaskRequest{Type: "bottask.get", BotID: b.ID, TaskID: row.TaskID}
	got, err := at(from, old)
	if err != nil {
		return err
	}
	g := got.(proto.WorkGet)
	f := s.registryFile()
	i := slices.IndexFunc(f.Projects, func(p string) bool { return f.Repos[p].ID == row.Project })
	if i < 0 && row.ProjectName != "" {
		return fmt.Errorf("there's no project named %s here", row.ProjectName)
	}
	create := proto.BotTaskRequest{Type: "bottask.create", BotID: b.ID, RequestID: "moved-" + row.TaskID, Text: g.Request.Text}
	if i >= 0 {
		create.Project = f.Projects[i]
	}
	for _, c := range g.Request.Criteria {
		create.Criteria = append(create.Criteria, c.Text)
	}
	for _, f := range g.Request.Files {
		old.Type, old.FileID = "bottask.file", f.FileID
		file, err := at(from, old)
		if err != nil {
			return err
		}
		blob := file.(proto.WorkBlob)
		if err := s.Bots.PutFile(b.ID, f.FileID, f.Name, blob.Data); err != nil {
			return err
		}
		create.FileIDs = append(create.FileIDs, f.FileID)
	}
	if _, err := at(b.RunsOn, create); err != nil {
		return err
	}
	_, err = at(from, proto.BotTaskRequest{Type: "bottask.close", BotID: b.ID, TaskID: row.TaskID, RequestID: "moved-close-" + row.TaskID})
	return err
}
