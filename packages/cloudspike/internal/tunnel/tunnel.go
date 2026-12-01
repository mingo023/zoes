// Package tunnel is the two ends of the spike's relay: a host that holds one
// outbound line and serves each stream on it from a local target, and a device
// that opens one WebSocket per stream.
package tunnel

import (
	"context"
	"errors"
	"log"
	"net"
	"net/http"
	"net/url"
	"sync"
	"sync/atomic"
	"time"

	"github.com/coder/websocket"

	"cloudspike/internal/frame"
)

const (
	// The library refuses messages over 32 KiB unless told otherwise, and a full read plus the frame header is over.
	readLimit    = 1 << 20
	chunk        = 32 << 10
	pingEvery    = 30 * time.Second
	silentAfter  = 3 * pingEvery
	targetWithin = 5 * time.Second
	queueDepth   = 256
	minBackoff   = time.Second
	maxBackoff   = time.Minute
)

var ErrOffline = errors.New("host offline")

type Config struct {
	Relay string
	Host  string
	Token string
}

func (c Config) dialOptions() *websocket.DialOptions {
	return &websocket.DialOptions{HTTPHeader: http.Header{"Authorization": {"Bearer " + c.Token}}}
}

func (c Config) url(route string) string {
	return c.Relay + "/" + route + "/" + url.PathEscape(c.Host)
}

type Target func(dialCtx context.Context) (net.Conn, error)

func TCPTarget(addr string) Target {
	return func(dialCtx context.Context) (net.Conn, error) {
		var d net.Dialer
		return d.DialContext(dialCtx, "tcp", addr)
	}
}

// RunHost keeps the host's one line to the relay until ctx ends.
func RunHost(ctx context.Context, c Config, target Target) {
	wait := minBackoff
	for ctx.Err() == nil {
		up, err := serveLine(ctx, c, target)
		if up {
			wait = minBackoff
		}
		if ctx.Err() != nil {
			return
		}
		log.Printf("host %s: line down: %v; again in %s", c.Host, err, wait)
		select {
		case <-ctx.Done():
			return
		case <-time.After(wait):
		}
		wait = min(2*wait, maxBackoff)
	}
}

func serveLine(ctx context.Context, c Config, target Target) (up bool, err error) {
	ws, resp, err := websocket.Dial(ctx, c.url("host"), c.dialOptions())
	if err != nil {
		return false, err
	}
	defer ws.CloseNow()
	ws.SetReadLimit(readLimit)
	log.Printf("host %s: line up (object %s)", c.Host, resp.Header.Get("X-Object-Id"))
	ctx, cancel := context.WithCancel(ctx)
	defer cancel()
	var lastRead atomic.Int64
	lastRead.Store(time.Now().UnixNano())
	go keepAlive(ctx, ws, &lastRead)
	s := &streams{ws: ws, target: target, byID: map[uint32]*stream{}}
	defer s.closeAll()
	for {
		typ, msg, err := ws.Read(ctx)
		if err != nil {
			return true, err
		}
		lastRead.Store(time.Now().UnixNano())
		if typ != websocket.MessageBinary {
			continue
		}
		id, kind, payload, err := frame.Decode(msg)
		if err != nil {
			continue
		}
		switch kind {
		case frame.Open:
			s.open(ctx, id)
		case frame.Data:
			s.data(id, payload)
		case frame.Close:
			s.drop(id)
		}
	}
}

func keepAlive(ctx context.Context, ws *websocket.Conn, lastRead *atomic.Int64) {
	t := time.NewTicker(pingEvery)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
		}
		if time.Since(time.Unix(0, lastRead.Load())) > silentAfter {
			ws.CloseNow()
			return
		}
		wctx, cancel := context.WithTimeout(ctx, 10*time.Second)
		err := ws.Write(wctx, websocket.MessageText, []byte("ping"))
		cancel()
		if err != nil {
			ws.CloseNow()
			return
		}
	}
}

type stream struct {
	conn net.Conn
	in   chan []byte
}

type streams struct {
	ws     *websocket.Conn
	target Target
	mu     sync.Mutex
	byID   map[uint32]*stream
}

func (s *streams) open(ctx context.Context, id uint32) {
	dialCtx, cancel := context.WithTimeout(ctx, targetWithin)
	conn, err := s.target(dialCtx)
	cancel()
	if err != nil {
		log.Printf("stream %d: target: %v", id, err)
		s.sendClose(ctx, id)
		return
	}
	st := &stream{conn: conn, in: make(chan []byte, queueDepth)}
	s.mu.Lock()
	old := s.byID[id]
	s.byID[id] = st
	s.mu.Unlock()
	if old != nil {
		old.conn.Close()
	}
	go func() {
		for b := range st.in {
			if _, err := conn.Write(b); err != nil {
				s.finish(ctx, id, st)
				return
			}
		}
	}()
	go func() {
		buf := make([]byte, chunk)
		for {
			n, err := conn.Read(buf)
			if n > 0 && s.ws.Write(ctx, websocket.MessageBinary, frame.Encode(id, frame.Data, buf[:n])) != nil {
				break
			}
			if err != nil {
				break
			}
		}
		s.finish(ctx, id, st)
	}()
}

func (s *streams) data(id uint32, payload []byte) {
	s.mu.Lock()
	defer s.mu.Unlock()
	st := s.byID[id]
	if st == nil {
		return
	}
	select {
	case st.in <- append([]byte(nil), payload...):
	default:
		st.conn.Close()
	}
}

func (s *streams) drop(id uint32) {
	s.mu.Lock()
	st := s.byID[id]
	delete(s.byID, id)
	s.mu.Unlock()
	if st != nil {
		st.conn.Close()
		close(st.in)
	}
}

func (s *streams) forget(id uint32, st *stream) (wasRegistered bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.byID[id] != st {
		return false
	}
	delete(s.byID, id)
	return true
}

func (s *streams) finish(ctx context.Context, id uint32, st *stream) {
	endedByRelay := !s.forget(id, st)
	st.conn.Close()
	if endedByRelay {
		return
	}
	close(st.in)
	s.sendClose(ctx, id)
}

func (s *streams) sendClose(ctx context.Context, id uint32) {
	s.ws.Write(ctx, websocket.MessageBinary, frame.Encode(id, frame.Close, nil))
}

func (s *streams) closeAll() {
	s.mu.Lock()
	all := s.byID
	s.byID = map[uint32]*stream{}
	s.mu.Unlock()
	for _, st := range all {
		st.conn.Close()
		close(st.in)
	}
}

// Dial opens one device stream to the host. It returns ErrOffline when the host has no line.
func Dial(ctx context.Context, c Config) (*websocket.Conn, error) {
	ws, resp, err := websocket.Dial(ctx, c.url("dial"), c.dialOptions())
	if err != nil {
		if resp != nil && resp.StatusCode == http.StatusServiceUnavailable {
			return nil, ErrOffline
		}
		return nil, err
	}
	ws.SetReadLimit(readLimit)
	return ws, nil
}

// Pipe copies between a local connection and a device stream until either ends, then closes both.
func Pipe(ctx context.Context, ws *websocket.Conn, conn net.Conn) {
	ctx, cancel := context.WithCancel(ctx)
	defer cancel()
	done := make(chan struct{}, 2)
	go func() {
		buf := make([]byte, chunk)
		for {
			n, err := conn.Read(buf)
			if n > 0 && ws.Write(ctx, websocket.MessageBinary, buf[:n]) != nil {
				break
			}
			if err != nil {
				break
			}
		}
		done <- struct{}{}
	}()
	go func() {
		for {
			_, msg, err := ws.Read(ctx)
			if err != nil {
				break
			}
			if _, err := conn.Write(msg); err != nil {
				break
			}
		}
		done <- struct{}{}
	}()
	<-done
	ws.CloseNow()
	conn.Close()
}

// Listen accepts local connections and pipes each through its own device stream.
func Listen(ctx context.Context, c Config, ln net.Listener) error {
	go func() {
		<-ctx.Done()
		ln.Close()
	}()
	for {
		conn, err := ln.Accept()
		if err != nil {
			if ctx.Err() != nil {
				return nil
			}
			return err
		}
		go func() {
			ws, err := Dial(ctx, c)
			if err != nil {
				log.Printf("dial %s: %v", c.Host, err)
				conn.Close()
				return
			}
			Pipe(ctx, ws, conn)
		}()
	}
}
