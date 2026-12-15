//go:build linux || darwin

package preview

import (
	"encoding/binary"
	"io"
	"net"
	"slices"
	"strconv"
	"sync/atomic"
	"testing"
	"time"
)

func lease(t *testing.T, proxy int, target uint16) (net.Conn, int) {
	t.Helper()
	c, r := connect(t, proxy)
	if _, err := c.Write(binary.BigEndian.AppendUint16([]byte("ZPF1"), target)); err != nil {
		t.Fatal(err)
	}
	var local uint16
	if err := binary.Read(r, binary.BigEndian, &local); err != nil || local == 0 {
		t.Fatalf("forward to %d: port %d, err %v", target, local, err)
	}
	return c, int(local)
}

func TestTabsShareAForwardUntilTheLastLeaseEnds(t *testing.T) {
	h := newFakeHost(t, 4321)
	p, _ := proxy(t, h, anyone)
	first, local := lease(t, p, 4321)
	second, again := lease(t, p, 4321)
	if local != again {
		t.Fatalf("same target got ports %d and %d", local, again)
	}
	first.Close()
	var stream net.Conn
	for range 2 {
		c, r := connect(t, local)
		c.Write([]byte("ping"))
		var got [7]byte
		if _, err := io.ReadFull(r, got[:]); err != nil || string(got[:]) != "hi:ping" {
			t.Fatalf("got %q %v", got, err)
		}
		stream = c
	}
	if asked := h.askedPorts(); !slices.Equal(asked, []int{4321, 4321}) {
		t.Fatalf("host asked for %v", asked)
	}
	second.Close()
	if _, err := io.ReadAll(stream); err != nil {
		t.Fatalf("the open tunnel didn't close: %v", err)
	}
	waitClosed(t, local)
}

func waitClosed(t *testing.T, port int) {
	t.Helper()
	deadline := time.Now().Add(5 * time.Second)
	for {
		c, err := net.Dial("tcp4", net.JoinHostPort("127.0.0.1", strconv.Itoa(port)))
		if err != nil {
			return
		}
		c.Close()
		if time.Now().After(deadline) {
			t.Fatal("the listener is still open")
		}
		time.Sleep(10 * time.Millisecond)
	}
}

func TestTheForwardChecksEachConnectionsOwner(t *testing.T) {
	h := newFakeHost(t, 4321)
	var seen atomic.Bool
	p, _ := proxy(t, h, func(net.Conn) bool { return !seen.Swap(true) })
	_, local := lease(t, p, 4321)
	_, r := connect(t, local)
	if _, err := r.ReadByte(); err != io.EOF {
		t.Fatalf("expected a closed conn, got %v", err)
	}
	if asked := h.askedPorts(); len(asked) != 0 {
		t.Fatalf("host was asked for %v", asked)
	}
}

func TestAForwardCannotBypassPortDialOrOutliveTheHost(t *testing.T) {
	h := newFakeHost(t)
	p, cancel := proxy(t, h, anyone)
	control, local := lease(t, p, 65535)
	_, r := connect(t, local)
	if _, err := r.ReadByte(); err != io.EOF {
		t.Fatalf("expected a closed conn, got %v", err)
	}
	if asked := h.askedPorts(); !slices.Equal(asked, []int{65535}) {
		t.Fatalf("host asked for %v", asked)
	}
	cancel()
	if _, err := io.ReadAll(control); err != nil {
		t.Fatalf("lease didn't close: %v", err)
	}
	// EOF tells WebKit to revoke its exception. Until the tab acknowledges
	// by closing its half, the port must stay reserved and reject requests.
	_, revoked := connect(t, local)
	if _, err := revoked.ReadByte(); err != io.EOF {
		t.Fatalf("revoked forward: %v", err)
	}
	if asked := h.askedPorts(); len(asked) != 1 {
		t.Fatalf("revoked forward dialed the host: %v", asked)
	}
	control.Close()
	waitClosed(t, local)
}
