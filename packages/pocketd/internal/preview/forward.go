//go:build linux || darwin

package preview

import (
	"context"
	"encoding/binary"
	"io"
	"net"
	"time"
)

const maxForwards = 64

type forward struct {
	local, leases int
	cancel        context.CancelFunc
}

// WebKit bypasses SOCKS for localhost. It leases a fixed forward with "ZPF1" and a big-endian port,
// gets the local port in the same byte order, and keeps this connection open while using it.
func (s *server) lease(ctx context.Context, c net.Conn, r io.Reader) {
	var request [6]byte
	if _, err := io.ReadFull(r, request[:]); err != nil || string(request[:4]) != "ZPF1" {
		return
	}
	target := int(binary.BigEndian.Uint16(request[4:]))
	if target == 0 {
		return
	}
	f := s.acquire(ctx, target)
	if f == nil {
		return
	}
	defer s.release(target)
	if _, err := c.Write([]byte{byte(f.local >> 8), byte(f.local)}); err != nil {
		return
	}
	// Send EOF to revoke the preview, but keep the listener reserved until
	// WebKit drops its rules and closes the other half of this lease.
	defer context.AfterFunc(ctx, func() { c.(*net.TCPConn).CloseWrite() })()
	c.SetDeadline(time.Time{})
	io.ReadFull(r, request[:1])
}

func (s *server) acquire(ctx context.Context, target int) *forward {
	s.mu.Lock()
	defer s.mu.Unlock()
	if f := s.forwards[target]; f != nil {
		f.leases++
		return f
	}
	if len(s.forwards) >= maxForwards {
		return nil
	}
	lifetime, release := context.WithCancel(context.WithoutCancel(ctx))
	streams, stop := context.WithCancel(ctx)
	cancel := func() { stop(); release() }
	local, err := s.listen(lifetime, streams, target)
	if err != nil {
		cancel()
		return nil
	}
	f := &forward{local: local, leases: 1, cancel: cancel}
	s.forwards[target] = f
	return f
}

func (s *server) release(target int) {
	s.mu.Lock()
	defer s.mu.Unlock()
	f := s.forwards[target]
	f.leases--
	if f.leases == 0 {
		delete(s.forwards, target)
		f.cancel()
	}
}
