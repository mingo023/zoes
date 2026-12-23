package hosts

import (
	"context"
	"encoding/json"
	"fmt"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/coder/websocket"

	"pocketd/internal/bottask"
	"pocketd/internal/proto"
)

type memMirror struct {
	mu   sync.Mutex
	kept map[[4]string]bottask.Mirrored
}

func (m *memMirror) SaveMirror(x bottask.Mirrored) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.kept[[4]string{x.Host, x.BotID, x.TaskID, x.Part}] = x
	return nil
}

func (m *memMirror) Mirror(host, bot, task, part string) (bottask.Mirrored, bool, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	x, ok := m.kept[[4]string{host, bot, task, part}]
	return x, ok, nil
}

func (m *memMirror) MirrorRows(bot string) (out []bottask.Mirrored, err error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	for k, x := range m.kept {
		if k[1] == bot && k[3] == bottask.MirrorRow {
			out = append(out, x)
		}
	}
	return out, nil
}

func (m *memMirror) DropMirror(host, bot, task string) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	for k := range m.kept {
		if k[0] == host && k[1] == bot && k[2] == task {
			delete(m.kept, k)
		}
	}
	return nil
}

func (m *memMirror) requests() (n int) {
	m.mu.Lock()
	defer m.mu.Unlock()
	for k := range m.kept {
		if k[3] == MirrorRequest {
			n++
		}
	}
	return n
}

type manyTasks struct {
	tasks, waiting int
	delay          time.Duration

	mu     sync.Mutex
	gets   map[string]int
	title  string
	seen   []string
	change chan struct{}
	drop   chan struct{}
}

func newManyTasks(tasks int, delay time.Duration) *manyTasks {
	return &manyTasks{tasks: tasks, delay: delay, gets: map[string]int{}, title: "Task", change: make(chan struct{}, 1), drop: make(chan struct{}, 1)}
}

func (h *manyTasks) rows(ids []any, states []any) []proto.WorkRow {
	h.mu.Lock()
	defer h.mu.Unlock()
	var out []proto.WorkRow
	for i := range h.tasks {
		r := proto.WorkRow{BotID: "bot_1", TaskID: fmt.Sprintf("t%d", i), Title: "Task", State: proto.WorkStatePlanned}
		if i == 0 {
			r.Title = h.title
		}
		if i > 1 && i <= 1+h.waiting {
			r.State = proto.WorkStateNeeds
		}
		if len(states) == 0 && (len(ids) == 0 || slices.Contains(ids, any(r.TaskID))) {
			out = append(out, r)
		}
	}
	return out
}

func (h *manyTasks) socket(t *testing.T) string {
	t.Helper()
	dir, err := os.MkdirTemp(socketBase(), "mt")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { os.RemoveAll(dir) })
	socket := filepath.Join(dir, "p.sock")
	ln, err := net.Listen("unix", socket)
	if err != nil {
		t.Fatal(err)
	}
	srv := &http.Server{Handler: http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		ws, err := websocket.Accept(w, r, nil)
		if err != nil {
			return
		}
		defer ws.CloseNow()
		read := func() (m map[string]any) {
			if _, raw, err := ws.Read(r.Context()); err == nil {
				json.Unmarshal(raw, &m)
			}
			return m
		}
		send := func(v any) {
			raw, _ := json.Marshal(v)
			ws.Write(r.Context(), websocket.MessageText, raw)
		}
		hello := read()
		if hello == nil {
			return
		}
		send(map[string]any{"type": "hello.ok", "id": hello["id"], "caps": []string{proto.CapBotTasksV2}})
		h.script(read, send)
	})}
	go srv.Serve(ln)
	t.Cleanup(func() { srv.Close() })
	return socket
}

func (h *manyTasks) script(read func() map[string]any, send func(any)) {
	calls := make(chan map[string]any)
	gone := make(chan struct{})
	go func() {
		defer close(gone)
		for m := read(); m != nil; m = read() {
			calls <- m
		}
	}()
	for {
		select {
		case <-gone:
			return
		case <-h.drop:
			return
		case <-h.change:
			send(map[string]any{"type": "bottask.changed", "botId": "bot_1", "taskId": "t0", "sections": []string{"list"}})
		case m := <-calls:
			time.Sleep(h.delay)
			h.mu.Lock()
			h.seen = append(h.seen, fmt.Sprint(m["type"]))
			h.mu.Unlock()
			switch m["type"] {
			case "bottask.list":
				ids, _ := m["taskIds"].([]any)
				states, _ := m["states"].([]any)
				send(proto.NewWorkList(m["id"].(string), h.rows(ids, states), proto.WorkCounts{}, nil, ""))
			case "bottask.get":
				task := m["taskId"].(string)
				h.mu.Lock()
				h.gets[task]++
				h.mu.Unlock()
				if task == "t1" {
					send(proto.NewCodedError(m["id"].(string), proto.CodeInvalidAutomation, "not now", ""))
					continue
				}
				send(proto.NewWorkGet(m["id"].(string), proto.WorkGet{BotID: "bot_1", TaskID: task, Request: proto.WorkBrief{Text: "water the ferns for " + task}}))
			case "bottask.create":
				send(proto.NewWorkDone(m["id"].(string), "bot_1", "new", nil))
			default:
				send(proto.NewAck(m["id"].(string)))
			}
		}
	}
}

func keptHost(t *testing.T, h *manyTasks) (k *TaskKeeper, m *Manager, mirror *memMirror, online time.Duration) {
	t.Helper()
	home, err := os.MkdirTemp(socketBase(), "kp")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { os.RemoveAll(home) })
	m, err = openManager(t, Paths{Home: home}, os.Environ, "1.2.0", "Mac")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := m.Add(alias("devbox"), ""); err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(filepath.Dir(m.paths.Socket("devbox")), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(h.socket(t), m.paths.Socket("devbox")); err != nil {
		t.Fatal(err)
	}
	m.mu.Lock()
	m.links["devbox"] = Link{State: StateOnline}
	m.mu.Unlock()
	mirror = &memMirror{kept: map[[4]string]bottask.Mirrored{}}
	k = NewTaskKeeper(m, mirror, func() map[string][]Hosted { return map[string][]Hosted{"devbox": {{ID: "bot_1"}}} }, func(string, string, ...string) {})
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan struct{})
	start := time.Now()
	go func() { k.Run(ctx); close(done) }()
	t.Cleanup(func() { cancel(); <-done })
	// Status says the link's state until the keeper has its own.
	until(t, "the host online", func() bool {
		k.mu.Lock()
		defer k.mu.Unlock()
		kp := k.kept["devbox"]
		return kp != nil && kp.state == proto.WorkHostOnline
	})
	return k, m, mirror, time.Since(start)
}

func until(t *testing.T, what string, ok func() bool) {
	t.Helper()
	for deadline := time.Now().Add(60 * time.Second); !ok(); time.Sleep(5 * time.Millisecond) {
		if time.Now().After(deadline) {
			t.Fatalf("never %s", what)
		}
	}
}

func TestAHostIsOnlineBeforeTheRequestsOfItsTasksAreInAndKeepsUpMeanwhile(t *testing.T) {
	h := newManyTasks(300, 50*time.Millisecond)
	h.waiting = 10
	k, _, mirror, online := keptHost(t, h)
	// R34 gives a link 5 s to show the host's tasks. One read after another would take 15.
	t.Logf("online after %s with %d requests in", online, mirror.requests())
	if online > 5*time.Second || mirror.requests() >= 299 {
		t.Fatalf("online after %s with %d requests in", online, mirror.requests())
	}

	h.mu.Lock()
	h.title = "Renamed"
	h.mu.Unlock()
	start := time.Now()
	h.change <- struct{}{}
	until(t, "the change mirrored", func() bool {
		row, _, _ := mirror.Mirror("devbox", "bot_1", "t0", bottask.MirrorRow)
		return strings.Contains(string(row.Body), "Renamed")
	})
	if took := time.Since(start); took > 2*time.Second || mirror.requests() >= 299 {
		t.Fatalf("the change took %s, with %d requests in", took, mirror.requests())
	}

	until(t, "every request read", func() bool { return mirror.requests() == 299 })
	if asked, _, _ := mirror.Mirror("devbox", "bot_1", "t200", MirrorRequest); string(asked.Body) != "water the ferns for t200" {
		t.Fatalf("kept %q", asked.Body)
	}
	if state, _ := k.Status("devbox"); state != proto.WorkHostOnline {
		t.Fatalf("state = %s", state)
	}

	k.mu.Lock()
	c := k.kept["devbox"].client
	k.mu.Unlock()
	if err := k.keepRequest(context.Background(), c, "devbox", "bot_1", "gone"); err != nil {
		t.Fatal(err)
	}
	if _, kept, _ := mirror.Mirror("devbox", "bot_1", "gone", MirrorRequest); kept {
		t.Fatal("kept the request of a task that is gone")
	}
}

func TestATaskMadeWhileAHostListsItsOwnIsKept(t *testing.T) {
	h := newManyTasks(1, 200*time.Millisecond)
	k, _, mirror, _ := keptHost(t, h)
	until(t, "the first request read", func() bool { return mirror.requests() == 1 })
	gone, made := bottask.Mirrored{Host: "devbox", BotID: "bot_1", TaskID: "gone", Part: bottask.MirrorRow}, bottask.Mirrored{Host: "devbox", BotID: "bot_1", TaskID: "made", Part: bottask.MirrorRow}
	mirror.SaveMirror(gone)
	k.mu.Lock()
	c := k.kept["devbox"].client
	k.mu.Unlock()
	synced := make(chan error)
	go func() { synced <- k.syncAll(context.Background(), c, "devbox", []string{"bot_1"}) }()
	time.Sleep(100 * time.Millisecond)
	mirror.SaveMirror(made)
	if err := <-synced; err != nil {
		t.Fatal(err)
	}
	if _, kept, _ := mirror.Mirror("devbox", "bot_1", "made", bottask.MirrorRow); !kept {
		t.Error("the task made meanwhile was dropped")
	}
	if _, kept, _ := mirror.Mirror("devbox", "bot_1", "gone", bottask.MirrorRow); kept {
		t.Error("the task that is gone was kept")
	}
}

func TestReadingRequestsStopsWithTheLinkAndTakesWhatIsMissingAtTheNext(t *testing.T) {
	h := newManyTasks(60, 20*time.Millisecond)
	_, _, mirror, _ := keptHost(t, h)
	until(t, "some requests read", func() bool { return mirror.requests() >= 10 })
	h.drop <- struct{}{}
	until(t, "every request read", func() bool { return mirror.requests() == 59 })
	h.mu.Lock()
	defer h.mu.Unlock()
	var reads int
	for task, n := range h.gets {
		if task != "t1" {
			reads += n
		}
	}
	// One was on its way when the link dropped.
	if reads > 60 {
		t.Fatalf("%d reads for 59 requests", reads)
	}
}

func TestALinkIsCheckedAtOnceWhenTheWatchOfItsTasksEnds(t *testing.T) {
	h := newManyTasks(0, 0)
	_, m, _, _ := keptHost(t, h)
	s := &supervisor{events: make(chan event, 1)}
	s.up.Store(3)
	m.mu.Lock()
	m.sups["devbox"] = s
	m.mu.Unlock()
	h.drop <- struct{}{}
	select {
	case e := <-s.events:
		if e != (event{evReady, 3}) {
			t.Fatalf("%+v", e)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("the link was not checked")
	}
	m.mu.Lock()
	delete(m.sups, "devbox")
	m.mu.Unlock()
}

func TestAHostIsToldABotsPauseAgainRightBeforeATaskIsMadeThere(t *testing.T) {
	h := newManyTasks(0, 0)
	k, _, _, _ := keptHost(t, h)
	k.Call(t.Context(), "devbox", proto.BotTaskRequest{Type: "bottask.create", BotID: "bot_1"})
	h.mu.Lock()
	defer h.mu.Unlock()
	if i := slices.Index(h.seen, "bottask.create"); i < 1 || h.seen[i-1] != "bot.update" {
		t.Fatalf("the host got %v", h.seen)
	}
}
