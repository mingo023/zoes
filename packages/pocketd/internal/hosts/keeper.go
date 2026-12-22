package hosts

import (
	"cmp"
	"context"
	"encoding/json"
	"errors"
	"log"
	"maps"
	"slices"
	"sync"
	"sync/atomic"
	"time"

	"pocketd/internal/bottask"
	"pocketd/internal/proto"
)

// TaskMirror keeps here what a linked host last said of its bots' tasks.
type TaskMirror interface {
	SaveMirror(bottask.Mirrored) error
	Mirror(host, botID, taskID, part string) (bottask.Mirrored, bool, error)
	MirrorRows(botID string) ([]bottask.Mirrored, error)
	DropMirror(host, botID, taskID string) error
}

// MirrorRequest is the part of a mirrored task that holds what was asked, searched while its host is away.
const MirrorRequest = "request"

// Outdated is a linked host whose pocketd keeps no bot tasks.
type Outdated struct{ Name string }

func (o Outdated) Error() string { return "Update Zoes on " + o.Name + " to review tasks." }

// Hosted is a bot a host runs, with what the host's copy of it has to follow between the times it is shipped.
type Hosted struct {
	ID          string
	Paused      bool
	TasksAtOnce int
}

// TaskKeeper keeps one conn to each linked host with bots here, which watches their tasks and mirrors them.
type TaskKeeper struct {
	m      *Manager
	mirror TaskMirror
	// bots are the bots of each host that has any.
	bots func() map[string][]Hosted
	// changed hears what a host says changed, once the mirror holds it.
	changed func(botID, taskID string, sections ...string)
	nudge   chan struct{}

	mu   sync.Mutex
	ctx  context.Context
	kept map[string]*keeping
}

type keeping struct {
	bots []string
	// hosted is bots with their pause and limit; retold says those changed.
	hosted []Hosted
	retold chan struct{}
	cancel context.CancelFunc
	client *Client
	state  string
	at     int64
	// moved closes at each change of state.
	moved chan struct{}
}

func NewTaskKeeper(m *Manager, mirror TaskMirror, bots func() map[string][]Hosted, changed func(botID, taskID string, sections ...string)) *TaskKeeper {
	return &TaskKeeper{m: m, mirror: mirror, bots: bots, changed: changed, nudge: make(chan struct{}, 1), kept: map[string]*keeping{}}
}

// Nudge has the keeper look again at which bots run on which host.
func (k *TaskKeeper) Nudge() {
	select {
	case k.nudge <- struct{}{}:
	default:
	}
}

func (k *TaskKeeper) Run(ctx context.Context) {
	k.mu.Lock()
	k.ctx = ctx
	k.mu.Unlock()
	for {
		k.reconcile()
		select {
		case <-ctx.Done():
			return
		case <-k.nudge:
		}
	}
}

func (k *TaskKeeper) reconcile() {
	want := k.bots()
	ids := map[string][]string{}
	for host, bots := range want {
		slices.SortFunc(bots, func(a, b Hosted) int { return cmp.Compare(a.ID, b.ID) })
		for _, b := range bots {
			ids[host] = append(ids[host], b.ID)
		}
	}
	k.mu.Lock()
	defer k.mu.Unlock()
	if k.ctx == nil {
		return
	}
	for host, kp := range k.kept {
		switch {
		case !slices.Equal(ids[host], kp.bots):
			kp.cancel()
			close(kp.moved)
			delete(k.kept, host)
		case !slices.Equal(want[host], kp.hosted):
			kp.hosted = want[host]
			select {
			case kp.retold <- struct{}{}:
			default:
			}
		}
	}
	for host, bots := range ids {
		if k.kept[host] != nil {
			continue
		}
		ctx, cancel := context.WithCancel(k.ctx)
		kp := &keeping{bots: bots, hosted: want[host], retold: make(chan struct{}, 1), cancel: cancel, state: proto.WorkHostConnecting, moved: make(chan struct{})}
		k.kept[host] = kp
		go k.keep(ctx, host, kp)
	}
}

// Status is host's state for the task list, and when it last answered, unix ms.
func (k *TaskKeeper) Status(host string) (string, int64) {
	k.mu.Lock()
	defer k.mu.Unlock()
	if kp := k.kept[host]; kp != nil {
		return kp.state, kp.at
	}
	if k.m.online(host) {
		return proto.WorkHostOnline, 0
	}
	return proto.WorkHostOffline, 0
}

func (m *Manager) online(id string) bool {
	m.mu.Lock()
	defer m.mu.Unlock()
	return m.links[id].State == StateOnline
}

// set records host's state, unless kp no longer keeps it, and says to read its bots' tasks again when it changed.
func (k *TaskKeeper) set(host string, kp *keeping, state string, c *Client) {
	k.mu.Lock()
	if k.kept[host] != kp {
		k.mu.Unlock()
		return
	}
	was := kp.state
	kp.state, kp.client = state, c
	if was != state {
		close(kp.moved)
		kp.moved = make(chan struct{})
	}
	k.mu.Unlock()
	if was != state {
		for _, bot := range kp.bots {
			k.changed(bot, "", proto.WorkSectionList, proto.WorkSectionGet)
		}
	}
}

// keepRetry is the longest a dropped watch of a host whose link stays online waits; a link change wakes it at once.
const keepRetry = 30 * time.Second

func (k *TaskKeeper) keep(ctx context.Context, host string, kp *keeping) {
	wait := time.Second
	for ctx.Err() == nil {
		// Taken before the link is read, so a change meanwhile wakes the wait below.
		linked := k.m.Changed()
		var retry <-chan time.Time
		if !k.m.online(host) {
			k.set(host, kp, proto.WorkHostOffline, nil)
			wait = time.Second
		} else {
			err := k.watch(ctx, host, kp)
			var old Outdated
			switch {
			case ctx.Err() != nil:
				return
			case errors.As(err, &old):
				k.set(host, kp, proto.WorkHostOutdated, nil)
			default:
				if err != nil {
					log.Printf("hosts: watching the tasks of %s: %v", host, err)
				} else {
					wait = time.Second
				}
				k.set(host, kp, proto.WorkHostConnecting, nil)
				retry = time.After(wait)
				wait = min(2*wait, keepRetry)
			}
		}
		select {
		case <-ctx.Done():
		case <-linked:
		case <-retry:
		}
	}
}

func (m *Manager) dialTasks(ctx context.Context, id string, on func(kind string, raw []byte)) (*Client, error) {
	socket, token, _ := m.Endpoint(id)
	ctx, cancel := context.WithTimeout(ctx, time.Minute)
	defer cancel()
	// bots.v2 is for the bot.update that tells a copy its pause and limit.
	c, err := Dial(ctx, socket, token, on, proto.CapBotsHost, proto.CapBotsV2, proto.CapBotTasksV2)
	if err != nil {
		return nil, err
	}
	if !slices.Contains(c.Caps, proto.CapBotTasksV2) {
		c.Close()
		h, _ := m.host(id)
		return nil, Outdated{h.Name}
	}
	return c, nil
}

// watch mirrors what host says of kp's bots until the conn or the link drops, which is no error once it was up.
func (k *TaskKeeper) watch(ctx context.Context, host string, kp *keeping) error {
	pushes := make(chan proto.WorkChanged, 64)
	var lost atomic.Bool
	c, err := k.m.dialTasks(ctx, host, func(kind string, raw []byte) {
		var p proto.WorkChanged
		if kind != "bottask.changed" || json.Unmarshal(raw, &p) != nil {
			return
		}
		select {
		case pushes <- p:
		default:
			lost.Store(true)
		}
	})
	if err != nil {
		return err
	}
	defer c.Close()
	// Before the read, so what is mirrored has the pause and limit in it.
	if err := k.tell(ctx, c, kp); err != nil {
		return err
	}
	if err := k.syncAll(ctx, c, host, kp.bots); err != nil {
		return err
	}
	k.set(host, kp, proto.WorkHostOnline, c)
	k.touch(host, kp)
	for _, bot := range kp.bots {
		k.changed(bot, "", proto.WorkSectionList, proto.WorkSectionGet)
	}
	// Nothing waits on the requests, so they are read beside the watch, which stops that when it ends.
	more := make(chan struct{}, 1)
	reading, stop := context.WithCancel(ctx)
	filled := make(chan struct{})
	go func() {
		defer close(filled)
		k.fill(reading, c, host, kp.bots, more)
	}()
	defer func() {
		stop()
		<-filled
	}()
	for {
		linked := k.m.Changed()
		if !k.m.online(host) {
			return nil
		}
		select {
		case <-ctx.Done():
			return nil
		case <-c.Done():
			return nil
		case <-linked:
		case <-kp.retold:
			if err := k.tell(ctx, c, kp); err != nil {
				return err
			}
		case p := <-pushes:
			if lost.Swap(false) || p.BotID == "" || p.TaskID == "" {
				err = k.syncAll(ctx, c, host, kp.bots)
			} else {
				err = k.syncTask(ctx, c, host, p)
			}
			if err != nil {
				return err
			}
			k.touch(host, kp)
			k.changed(p.BotID, p.TaskID, p.Sections...)
			// A task new here has its request still to read.
			if _, kept, err := k.mirror.Mirror(host, p.BotID, p.TaskID, MirrorRequest); err == nil && !kept {
				select {
				case more <- struct{}{}:
				default:
				}
			}
		}
	}
}

func (k *TaskKeeper) touch(host string, kp *keeping) {
	k.mu.Lock()
	defer k.mu.Unlock()
	kp.at = time.Now().UnixMilli()
}

// tell has the host's copies of kp's bots take the pause and limit their owner set here.
func (k *TaskKeeper) tell(ctx context.Context, c *Client, kp *keeping) error {
	k.mu.Lock()
	bots := kp.hosted
	k.mu.Unlock()
	ctx, cancel := context.WithTimeout(ctx, time.Minute)
	defer cancel()
	for _, b := range bots {
		_, err := c.Call(ctx, "ack", map[string]any{"type": "bot.update", "botId": b.ID, "patch": map[string]any{"paused": b.Paused, "tasksAtOnce": b.TasksAtOnce}})
		// A bot never opened on the host has no copy there yet, and is shipped as it is.
		var refused *proto.Error
		if err != nil && !errors.As(err, &refused) {
			return err
		}
	}
	return nil
}

// send sends r on c and returns the reply; an error reply comes back as the *proto.Error.
func send(ctx context.Context, c *Client, r proto.BotTaskRequest) ([]byte, error) {
	raw, err := json.Marshal(r)
	if err != nil {
		return nil, err
	}
	var msg map[string]any
	if err := json.Unmarshal(raw, &msg); err != nil {
		return nil, err
	}
	want := "bottask.done"
	switch r.Type {
	case "bottask.list", "bottask.get", "bottask.changes", "bottask.diff", "bottask.activity", "bottask.comments", "bottask.file", "bottask.pr":
		want = r.Type
	}
	ctx, cancel := context.WithTimeout(ctx, 2*time.Minute)
	defer cancel()
	out, err := c.Call(ctx, want, msg)
	if err != nil {
		return nil, err
	}
	return out, nil
}

// Call has the pocketd of host answer r, on the conn that watches it, or one of its own when no bot here runs there.
func (k *TaskKeeper) Call(ctx context.Context, host string, r proto.BotTaskRequest) ([]byte, error) {
	k.reconcile()
	h, ok := k.m.host(host)
	if !ok {
		return nil, ErrUnknown
	}
	for {
		if !k.m.online(host) {
			return nil, Offline{h.Name}
		}
		k.mu.Lock()
		kp := k.kept[host]
		if kp == nil {
			k.mu.Unlock()
			c, err := k.m.dialTasks(ctx, host, func(string, []byte) {})
			if err != nil {
				return nil, err
			}
			defer c.Close()
			return send(ctx, c, r)
		}
		c, state, moved := kp.client, kp.state, kp.moved
		k.mu.Unlock()
		switch {
		case state == proto.WorkHostOutdated:
			return nil, Outdated{h.Name}
		case c != nil:
			// A first shipment can land after the pause was told and refused, so the copy may not have it yet.
			if r.Type == "bottask.create" {
				if err := k.tell(ctx, c, kp); err != nil {
					return nil, err
				}
			}
			return send(ctx, c, r)
		}
		select {
		case <-ctx.Done():
			return nil, ctx.Err()
		case <-moved:
		case <-time.After(10 * time.Second):
			return nil, Offline{h.Name}
		}
	}
}

// rows are every task host has of bots, the quiet ones too, which it lists only when asked for the closed.
func rows(ctx context.Context, c *Client, bots, tasks []string) (map[[2]string]proto.WorkRow, error) {
	out := map[[2]string]proto.WorkRow{}
	for _, states := range [][]string{nil, {proto.WorkStateClosed}} {
		r := proto.BotTaskRequest{Type: "bottask.list", BotIDs: bots, TaskIDs: tasks, States: states}
		for {
			raw, err := send(ctx, c, r)
			if err != nil {
				return nil, err
			}
			var l proto.WorkList
			if err := json.Unmarshal(raw, &l); err != nil {
				return nil, err
			}
			for _, row := range l.Rows {
				out[[2]string{row.BotID, row.TaskID}] = row
			}
			if r.Cursor = l.Cursor; r.Cursor == "" {
				break
			}
		}
	}
	return out, nil
}

var mirroredParts = map[string]string{
	bottask.MirrorGet: "bottask.get", bottask.MirrorActivity: "bottask.activity",
	bottask.MirrorComments: "bottask.comments", bottask.MirrorChanges: "bottask.changes",
}

func (k *TaskKeeper) syncAll(ctx context.Context, c *Client, host string, bots []string) error {
	now, err := rows(ctx, c, bots, nil)
	if err != nil {
		return err
	}
	for _, bot := range bots {
		kept, err := k.mirror.MirrorRows(bot)
		if err != nil {
			return err
		}
		for _, m := range kept {
			if _, ok := now[[2]string{bot, m.TaskID}]; !ok && m.Host == host {
				if err := k.mirror.DropMirror(host, bot, m.TaskID); err != nil {
					return err
				}
			}
		}
	}
	for _, row := range now {
		if err := k.keepTask(ctx, c, host, row, slices.Collect(maps.Keys(mirroredParts))); err != nil {
			return err
		}
	}
	return nil
}

func (k *TaskKeeper) syncTask(ctx context.Context, c *Client, host string, p proto.WorkChanged) error {
	now, err := rows(ctx, c, []string{p.BotID}, []string{p.TaskID})
	if err != nil {
		return err
	}
	row, ok := now[[2]string{p.BotID, p.TaskID}]
	if !ok {
		return k.mirror.DropMirror(host, p.BotID, p.TaskID)
	}
	return k.keepTask(ctx, c, host, row, p.Sections)
}

// keepTask mirrors row, and reads again those of parts that are kept: a client opened them, or the task waits on its
// owner, whose decision it must be readable for.
func (k *TaskKeeper) keepTask(ctx context.Context, c *Client, host string, row proto.WorkRow, parts []string) error {
	body, err := json.Marshal(row)
	if err != nil {
		return err
	}
	save := func(part string, body []byte) error {
		return k.mirror.SaveMirror(bottask.Mirrored{Host: host, BotID: row.BotID, TaskID: row.TaskID, Part: part, Body: body, UpdatedAt: time.Now().UnixMilli()})
	}
	if err := save(bottask.MirrorRow, body); err != nil {
		return err
	}
	waiting := row.State == proto.WorkStateNeeds || row.State == proto.WorkStateReview
	if waiting && !slices.Contains(parts, bottask.MirrorGet) {
		parts = append(parts, bottask.MirrorGet)
	}
	for _, part := range parts {
		verb := mirroredParts[part]
		if verb == "" {
			continue
		}
		if _, opened, err := k.mirror.Mirror(host, row.BotID, row.TaskID, part); err != nil {
			return err
		} else if !opened && !(waiting && part == bottask.MirrorGet) {
			continue
		}
		raw, err := send(ctx, c, proto.BotTaskRequest{Type: verb, BotID: row.BotID, TaskID: row.TaskID})
		var refused *proto.Error
		if errors.As(err, &refused) {
			// A part the host can't give now keeps what it last said.
			continue
		}
		if err != nil {
			return err
		}
		if err := save(part, raw); err != nil {
			return err
		}
		if part == bottask.MirrorGet {
			k.Follow(ctx, host, raw)
		}
	}
	return nil
}

// fill mirrors the requests host's tasks still lack, and looks again at each more, until ctx ends. A read that fails
// ends the round: the next one, or the next watch, takes what is still missing.
func (k *TaskKeeper) fill(ctx context.Context, c *Client, host string, bots []string, more <-chan struct{}) {
	for {
		if err := k.keepRequests(ctx, c, host, bots); err != nil && ctx.Err() == nil {
			log.Printf("hosts: reading what the tasks on %s ask: %v", host, err)
		}
		select {
		case <-ctx.Done():
			return
		case <-more:
		}
	}
}

func (k *TaskKeeper) keepRequests(ctx context.Context, c *Client, host string, bots []string) error {
	for _, bot := range bots {
		rows, err := k.mirror.MirrorRows(bot)
		if err != nil {
			return err
		}
		for _, m := range rows {
			if m.Host != host {
				continue
			}
			if err := k.keepRequest(ctx, c, host, bot, m.TaskID); err != nil {
				return err
			}
		}
	}
	return nil
}

// keepRequest mirrors what a task asks, once: a task's request never changes.
func (k *TaskKeeper) keepRequest(ctx context.Context, c *Client, host, botID, taskID string) error {
	if _, kept, err := k.mirror.Mirror(host, botID, taskID, MirrorRequest); err != nil || kept {
		return err
	}
	raw, err := send(ctx, c, proto.BotTaskRequest{Type: "bottask.get", BotID: botID, TaskID: taskID})
	var refused *proto.Error
	if errors.As(err, &refused) {
		return nil
	}
	if err != nil {
		return err
	}
	var g proto.WorkGet
	if err := json.Unmarshal(raw, &g); err != nil {
		return err
	}
	if err := k.mirror.SaveMirror(bottask.Mirrored{Host: host, BotID: botID, TaskID: taskID, Part: MirrorRequest, Body: []byte(g.Request.Text), UpdatedAt: time.Now().UnixMilli()}); err != nil {
		return err
	}
	// The watch drops a task that is gone, maybe while this read it: what was just saved goes too.
	if _, there, err := k.mirror.Mirror(host, botID, taskID, bottask.MirrorRow); err != nil || there {
		return err
	}
	return k.mirror.DropMirror(host, botID, taskID)
}

// Follow mirrors the sessions a task's bottask.get waits on or runs in, which pocketd on host opened by itself:
// their asks are drawn and answered here.
func (k *TaskKeeper) Follow(ctx context.Context, host string, get []byte) {
	var g proto.WorkGet
	if json.Unmarshal(get, &g) != nil {
		return
	}
	for _, a := range g.Asks {
		k.m.Follow(ctx, host, a.AgentID)
	}
	for _, r := range g.Runs {
		switch r.State {
		case proto.WorkRunStarting, proto.WorkRunWorking, proto.WorkRunAsking:
			if r.SessionOpen {
				k.m.Follow(ctx, host, r.SessionID)
			}
		}
	}
}

// FollowSession is Manager.Follow on the keeper's links.
func (k *TaskKeeper) FollowSession(ctx context.Context, host, theirs string) {
	k.m.Follow(ctx, host, theirs)
}

// followRead is how long Follow lets a session's timeline read hold its asks back.
const followRead = 2 * time.Second

// Follow mirrors session theirs of host id, unless it already is or the host has none by that id. It returns once
// the session's asks can be answered here, or ctx ends and it carries on behind.
func (m *Manager) Follow(ctx context.Context, id, theirs string) {
	m.mu.Lock()
	r := m.remotes[id]
	m.mu.Unlock()
	if r == nil || !safe(theirs) {
		return
	}
	// A link still coming up has heard of no session yet.
	select {
	case <-r.listed:
	case <-ctx.Done():
		return
	}
	done := make(chan struct{})
	r.push(func() {
		defer close(done)
		if a, heard := r.latest[theirs]; heard && !r.tracked[theirs] {
			r.readBy = time.Now().Add(followRead)
			defer func() { r.readBy = time.Time{} }()
			r.adopt(theirs, a)
		}
	})
	select {
	case <-done:
	case <-r.finished:
	case <-ctx.Done():
	}
}
