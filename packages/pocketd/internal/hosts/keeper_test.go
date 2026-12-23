package hosts

import (
	"context"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"testing"
	"time"

	"pocketd/internal/proto"
)

func TestAHostWhosePocketdKeepsNoBotTasksShowsAsOutdated(t *testing.T) {
	// The host's socket sits under Home, and a unix socket's path is short.
	home, err := os.MkdirTemp(socketBase(), "kp")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { os.RemoveAll(home) })
	m, err := openManager(t, Paths{Home: home}, os.Environ, "1.2.0", "Mac")
	if err != nil {
		t.Fatal(err)
	}
	e, err := m.Add(alias("devbox"), "")
	if err != nil {
		t.Fatal(err)
	}
	socket := m.paths.Socket(e.ID)
	if err := os.MkdirAll(filepath.Dir(socket), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(fakePocketd(t, func(func() map[string]any, func(any)) {}), socket); err != nil {
		t.Fatal(err)
	}
	m.mu.Lock()
	m.links[e.ID] = Link{State: StateOnline}
	m.mu.Unlock()
	k := NewTaskKeeper(m, nil, func() map[string][]Hosted { return map[string][]Hosted{e.ID: {{ID: "bot_1"}}} }, func(string, string, ...string) {})
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	done := make(chan struct{})
	go func() { k.Run(ctx); close(done) }()
	t.Cleanup(func() { cancel(); <-done })

	_, err = k.Call(ctx, e.ID, proto.BotTaskRequest{Type: "bottask.list"})
	var old Outdated
	if !errors.As(err, &old) || old.Error() != "Update Zoes on devbox to review tasks." {
		t.Fatalf("call = %v", err)
	}
	for state, _ := k.Status(e.ID); state != proto.WorkHostOutdated; state, _ = k.Status(e.ID) {
		if ctx.Err() != nil {
			t.Fatalf("state = %s", state)
		}
		time.Sleep(10 * time.Millisecond)
	}
}

type slowHost struct{ asks }

func (s *slowHost) Live(string) []proto.AgentSummary { return nil }
func (s *slowHost) Item(string, int64, proto.Item)   {}
func (s *slowHost) Linked(string)                    {}

func TestAFollowedSessionsAskIsAnswerableThoughItsTimelineNeverComes(t *testing.T) {
	socket := fakePocketd(t, func(read func() map[string]any, send func(any)) {
		detail := proto.ToolDetail{Kind: "other", Name: "Bash", Input: json.RawMessage(`{"command":"ls"}`)}
		send(proto.NewPermissionRequest(proto.PermissionRequest{RequestID: "q1", AgentID: "a1", ToolName: "Bash", Detail: detail}))
		for read() != nil {
		}
	}, proto.AgentSummary{ID: "a1", Status: "needsYou"})
	home, err := os.MkdirTemp(socketBase(), "kp")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { os.RemoveAll(home) })
	m, err := openManager(t, Paths{Home: home}, os.Environ, "1.2.0", "Mac")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := m.Add(alias("devbox"), ""); err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(filepath.Dir(m.paths.Socket("devbox")), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(socket, m.paths.Socket("devbox")); err != nil {
		t.Fatal(err)
	}
	mirror := &slowHost{}
	m.Mirror, m.ctx = mirror, context.Background()
	link := func(l Link) {
		m.mu.Lock()
		m.follow("devbox", l)
		m.mu.Unlock()
	}
	link(Link{State: StateOnline})
	t.Cleanup(func() { link(Link{}) })

	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	short, stop := context.WithTimeout(ctx, 300*time.Millisecond)
	defer stop()
	start := time.Now()
	m.Follow(short, "devbox", "a1")
	if took := time.Since(start); took > 1500*time.Millisecond {
		t.Fatalf("a follow outlasted its context: %s", took)
	}
	m.Follow(ctx, "devbox", "a1")
	if took := time.Since(start); took > 5*time.Second || ctx.Err() != nil {
		t.Fatalf("follow took %s", took)
	}
	if len(mirror.asked) != 1 || mirror.asked[0] != "devbox/a1 devbox/q1" {
		t.Fatalf("asked = %v", mirror.asked)
	}
}

func TestAHostThatOpensNoTaskForAFiringIsNotAskedTo(t *testing.T) {
	old := &Client{Caps: []string{proto.CapBotTasksV2}}
	if _, err := send(t.Context(), old, proto.BotTaskRequest{Type: "bottask.create", Automation: &proto.Automation{}}); !errors.Is(err, ErrNoFirings) {
		t.Fatalf("err = %v", err)
	}
}
