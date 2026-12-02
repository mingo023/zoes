package awake

import (
	"context"
	"sync/atomic"
	"testing"
	"time"
)

type fakeSleeper struct {
	calls chan string
	lost  chan struct{}
}

func (s fakeSleeper) Hold(string) error     { s.calls <- "hold"; return nil }
func (s fakeSleeper) Release() error        { s.calls <- "release"; return nil }
func (s fakeSleeper) Lost() <-chan struct{} { return s.lost }

type rig struct {
	calls  chan string
	held   chan bool
	kick   chan struct{}
	lost   chan struct{}
	linger chan time.Time
	busy   atomic.Bool
	off    atomic.Bool
}

func start(t *testing.T) *rig {
	r := &rig{calls: make(chan string, 8), held: make(chan bool, 16), kick: make(chan struct{}), lost: make(chan struct{}), linger: make(chan time.Time, 1)}
	k := &Keeper{S: fakeSleeper{r.calls, r.lost}, Enabled: func() bool { return !r.off.Load() }, Linger: func() time.Duration { return 2 * time.Minute },
		After: func(time.Duration) <-chan time.Time { return r.linger }, OnHeld: func(on bool) { r.held <- on }}
	ctx, cancel := context.WithCancel(context.Background())
	t.Cleanup(cancel)
	go k.Run(ctx, r.kick, r.busy.Load)
	return r
}

// set kicks twice: the second send returns only once the first kick is handled.
func (r *rig) set(busy bool) {
	r.busy.Store(busy)
	r.kick <- struct{}{}
	r.kick <- struct{}{}
}

func (r *rig) expect(t *testing.T, want string) {
	t.Helper()
	select {
	case got := <-r.calls:
		if got != want {
			t.Fatalf("got %s, want %s", got, want)
		}
	case <-time.After(5 * time.Second):
		t.Fatalf("no %s", want)
	}
}

func (r *rig) none(t *testing.T) {
	t.Helper()
	select {
	case got := <-r.calls:
		t.Fatalf("unexpected %s", got)
	default:
	}
}

func TestKeeperHoldsWhileAnAgentIsWorking(t *testing.T) {
	r := start(t)
	r.set(false)
	r.none(t)
	r.set(true)
	r.expect(t, "hold")
	r.set(true)
	r.none(t)
}

func TestKeeperReleasesAfterTheLinger(t *testing.T) {
	r := start(t)
	r.set(true)
	r.expect(t, "hold")
	r.set(false)
	r.none(t)
	r.linger <- time.Now()
	r.expect(t, "release")
}

func TestKeeperKeepsHoldingWhenWorkResumesWithinTheLinger(t *testing.T) {
	r := start(t)
	r.set(true)
	r.expect(t, "hold")
	r.set(false)
	r.set(true)
	r.linger <- time.Now()
	r.set(true)
	r.none(t)
}

func TestKeeperLetsTheMacSleepOnceKeepingAwakeIsTurnedOff(t *testing.T) {
	r := start(t)
	r.set(true)
	r.expect(t, "hold")
	r.off.Store(true)
	r.set(true)
	r.expect(t, "release")
	r.set(true)
	r.none(t)
}

// heldNow drains OnHeld and returns what it last said.
func (r *rig) heldNow(t *testing.T) []bool {
	t.Helper()
	var got []bool
	for {
		select {
		case on := <-r.held:
			got = append(got, on)
		default:
			return got
		}
	}
}

func TestKeeperTakesTheHoldAgainWhenItIsLostWhileBusy(t *testing.T) {
	r := start(t)
	r.set(true)
	r.expect(t, "hold")
	r.lost <- struct{}{}
	r.expect(t, "release")
	r.expect(t, "hold")
	r.set(true)
	if got := r.heldNow(t); len(got) != 3 || got[0] != true || got[1] != false || got[2] != true {
		t.Fatalf("OnHeld %v, want [true false true]", got)
	}
}

func TestKeeperReportsALostHoldGoneOnceNothingIsBusy(t *testing.T) {
	r := start(t)
	r.set(true)
	r.expect(t, "hold")
	r.set(false)
	r.lost <- struct{}{}
	r.expect(t, "release")
	r.set(false)
	r.none(t)
	if got := r.heldNow(t); len(got) != 2 || got[1] != false {
		t.Fatalf("OnHeld %v, want [true false]", got)
	}
}
