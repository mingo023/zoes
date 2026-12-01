package main

import (
	"context"
	"errors"
	"fmt"
	"log"
	"net"
	"sync"
	"sync/atomic"
	"time"

	"github.com/coder/websocket"

	"cloudspike/internal/tunnel"
)

type loadOptions struct {
	dur                  time.Duration
	down, up, rate, idle int
}

type flow struct{ bytes, msgs atomic.Int64 }

type loadStats struct {
	downSent, downRecv flow
	upSent, upRecv     flow
	redials            atomic.Int64
}

type counts struct{ bytes, msgs int64 }

func (f *flow) load() counts { return counts{f.bytes.Load(), f.msgs.Load()} }

func (c counts) minus(o counts) counts { return counts{c.bytes - o.bytes, c.msgs - o.msgs} }

type snapshot struct{ downSent, downRecv, upSent, upRecv counts }

func (s *loadStats) snapshot() snapshot {
	return snapshot{s.downSent.load(), s.downRecv.load(), s.upSent.load(), s.upRecv.load()}
}

func (a snapshot) minus(b snapshot) snapshot {
	return snapshot{a.downSent.minus(b.downSent), a.downRecv.minus(b.downRecv), a.upSent.minus(b.upSent), a.upRecv.minus(b.upRecv)}
}

func (s *loadStats) print(label string, c snapshot) {
	fmt.Printf("%s down: sent %d B in %d msgs, got %d B in %d msgs | up: sent %d B in %d msgs, got %d B in %d msgs | redials %d\n",
		label, c.downSent.bytes, c.downSent.msgs, c.downRecv.bytes, c.downRecv.msgs,
		c.upSent.bytes, c.upSent.msgs, c.upRecv.bytes, c.upRecv.msgs, s.redials.Load())
}

func pace(ctx context.Context, perSec, rate int, write func([]byte) error, sent *flow) {
	t := time.NewTicker(time.Second / time.Duration(rate))
	defer t.Stop()
	carry := 0
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
		}
		carry += perSec
		size := carry / rate
		carry -= size * rate
		if size == 0 {
			continue
		}
		if write(make([]byte, size)) != nil {
			return
		}
		sent.bytes.Add(int64(size))
		sent.msgs.Add(1)
	}
}

func service(ctx context.Context, conn net.Conn, o loadOptions, s *loadStats) {
	go func() {
		buf := make([]byte, 64<<10)
		for {
			n, err := conn.Read(buf)
			if n > 0 {
				s.upRecv.bytes.Add(int64(n))
				s.upRecv.msgs.Add(1)
			}
			if err != nil {
				return
			}
		}
	}()
	pace(ctx, o.down, o.rate, func(b []byte) error { _, err := conn.Write(b); return err }, &s.downSent)
	conn.Close()
}

func loadTarget(runCtx context.Context, o loadOptions, s *loadStats) tunnel.Target {
	return func(context.Context) (net.Conn, error) {
		hostEnd, serviceEnd := net.Pipe()
		go service(runCtx, serviceEnd, o, s)
		return hostEnd, nil
	}
}

func device(ctx context.Context, c tunnel.Config, o loadOptions, s *loadStats) {
	for first := true; ctx.Err() == nil; first = false {
		if !first {
			s.redials.Add(1)
			select {
			case <-ctx.Done():
				return
			case <-time.After(time.Second):
			}
		}
		ws, err := tunnel.Dial(ctx, c)
		if err != nil {
			if !errors.Is(err, tunnel.ErrOffline) {
				log.Printf("device: %v", err)
			}
			continue
		}
		runCtx, cancel := context.WithCancel(ctx)
		var wg sync.WaitGroup
		wg.Go(func() {
			pace(runCtx, o.up, o.rate, func(b []byte) error { return ws.Write(runCtx, websocket.MessageBinary, b) }, &s.upSent)
		})
		for {
			_, msg, err := ws.Read(runCtx)
			if err != nil {
				if ctx.Err() == nil {
					log.Printf("device: stream ended: %v", err)
				}
				break
			}
			s.downRecv.bytes.Add(int64(len(msg)))
			s.downRecv.msgs.Add(1)
		}
		cancel()
		ws.CloseNow()
		wg.Wait()
	}
}

func runLoad(ctx context.Context, c tunnel.Config, o loadOptions) error {
	if o.rate < 1 || o.down < 0 || o.up < 0 {
		return errors.New("-rate must be at least 1; -down and -up can't be negative")
	}
	ctx, cancel := context.WithTimeout(ctx, o.dur)
	defer cancel()
	start := time.Now()
	fmt.Printf("start %s, host %s, %d idle hosts, down %d B/s, up %d B/s, %d msgs/s each way\n",
		start.UTC().Format(time.RFC3339), c.Host, o.idle, o.down, o.up, o.rate)
	var s loadStats
	var wg sync.WaitGroup
	wg.Go(func() { tunnel.RunHost(ctx, c, loadTarget(ctx, o, &s)) })
	for i := range o.idle {
		ic := c
		ic.Host = fmt.Sprintf("%s-idle-%d", c.Host, i)
		wg.Go(func() {
			tunnel.RunHost(ctx, ic, func(context.Context) (net.Conn, error) { return nil, errors.New("no service on an idle host") })
		})
		time.Sleep(20 * time.Millisecond)
	}
	wg.Go(func() { device(ctx, c, o, &s) })

	tick := time.NewTicker(time.Minute)
	defer tick.Stop()
	var previous snapshot
	for minute := 1; ; minute++ {
		select {
		case <-ctx.Done():
			wg.Wait()
			end := time.Now()
			s.print("total", s.snapshot())
			fmt.Printf("end %s after %s; cost -since %s -until %s\n", end.UTC().Format(time.RFC3339), end.Sub(start).Round(time.Second),
				start.UTC().Format(time.RFC3339), end.UTC().Format(time.RFC3339))
			return nil
		case <-tick.C:
			now := s.snapshot()
			s.print(fmt.Sprintf("minute %d:", minute), now.minus(previous))
			previous = now
		}
	}
}
