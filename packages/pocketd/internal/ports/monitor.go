package ports

import (
	"context"
	"log"
	"os"
	"slices"
	"sync"
	"time"

	"pocketd/internal/hub"
	"pocketd/internal/proc"
	"pocketd/internal/proto"
)

const (
	every     = 2 * time.Second
	stopGrace = 3 * time.Second
)

// Monitor keeps what the Terminals' processes listen on and tells subscribers when it changes.
type Monitor struct {
	roots func() map[int]string
	scan  func(map[int]string) ([]proto.Port, error)
	hub   *hub.Hub

	mu   sync.Mutex
	last []proto.Port
}

func NewMonitor(roots func() map[int]string) *Monitor {
	return &Monitor{roots: roots, scan: Scan, hub: hub.New()}
}

// Subscribe takes each new ports.list.
func (m *Monitor) Subscribe() (<-chan []byte, func()) { return m.hub.Subscribe() }

// Last is what the latest scan found.
func (m *Monitor) Last() []proto.Port {
	m.mu.Lock()
	defer m.mu.Unlock()
	return m.last
}

// List scans now, telling subscribers when the ports changed. A scan that fails keeps the last.
func (m *Monitor) List() []proto.Port {
	m.mu.Lock()
	defer m.mu.Unlock()
	found, err := m.scan(m.roots())
	if err != nil {
		log.Printf("ports: %v", err)
		return m.last
	}
	if !slices.EqualFunc(found, m.last, same) {
		m.hub.Publish(proto.NewPortList("", found))
	}
	m.last = found
	return found
}

func same(a, b proto.Port) bool {
	return a.Pid == b.Pid && a.Port == b.Port && a.Address == b.Address && a.TerminalID == b.TerminalID && a.StartedAt == b.StartedAt && a.Cwd == b.Cwd
}

// Run scans until ctx ends.
func (m *Monitor) Run(ctx context.Context) {
	t := time.NewTicker(every)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			m.List()
		}
	}
}

// Stop ends the process group of the listener pid; false when pid listens on nothing the Terminals started.
func (m *Monitor) Stop(pid int) bool {
	ports := m.List()
	i := slices.IndexFunc(ports, func(p proto.Port) bool { return p.Pid == pid })
	if i < 0 {
		return false
	}
	group, err := proc.Members(ports[i].Pgid)
	if err != nil {
		group = []int{pid}
	}
	proc.Kill(targets(pid, group, m.roots()), stopGrace)
	return true
}

// targets are the processes a stop of pid ends: its group, sparing pocketd and, unless it is the listener, a
// Terminal's own process, so that stopping a server never closes its Terminal.
func targets(pid int, group []int, roots map[int]string) []int {
	return slices.DeleteFunc(group, func(p int) bool {
		_, root := roots[p]
		return p <= 1 || p == os.Getpid() || root && p != pid
	})
}
