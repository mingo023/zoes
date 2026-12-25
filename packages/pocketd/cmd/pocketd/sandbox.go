package main

import (
	"cmp"
	"context"
	"os"
	"sync/atomic"
	"time"

	"pocketd/internal/hosts"
	"pocketd/internal/instabox"
	sessionmove "pocketd/internal/move"
	"pocketd/internal/proto"
)

// instaboxAPI is Instabox's API, or ZOES_INSTABOX_API's, which tests point at a fake.
func instaboxAPI() string { return cmp.Or(os.Getenv("ZOES_INSTABOX_API"), instabox.DefaultBase) }

// machines is this machine and its hosts, as sandboxes use them.
type machines struct {
	*hosts.Manager
	rt moveRuntime
}

func (m machines) Host(ctx context.Context, id string) (*sessionmove.Host, error) {
	return m.rt.Host(ctx, id)
}

func (m machines) Projects(ctx context.Context, id string) ([]string, error) {
	return m.rt.Projects(ctx, id)
}

func (m machines) Open(ctx context.Context, id, key string, spec proto.LaunchSpec) (string, error) {
	return m.rt.Open(ctx, id, key, spec)
}

// idleMeter keeps wall time: a paused sandbox's monotonic clock may stop.
type idleMeter struct{ last atomic.Int64 }

func (m *idleMeter) used() { m.last.Store(time.Now().UnixMilli()) }

// idle is the time since the last use, or since started when there was none.
func (m *idleMeter) idle(started time.Time) time.Duration {
	last := max(m.last.Load(), started.UnixMilli())
	return max(0, time.Duration(time.Now().UnixMilli()-last)*time.Millisecond)
}
