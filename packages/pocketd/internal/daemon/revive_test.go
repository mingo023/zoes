package daemon

import (
	"testing"
	"time"
)

func TestAnAgentThatKeepsEndingIsStartedAgainEverLater(t *testing.T) {
	now := time.Unix(0, 0)
	var r revival
	for _, want := range []time.Duration{ReviveWait, 2 * ReviveWait, 4 * ReviveWait} {
		if r = r.next(now); r.wait != want || !r.at.Equal(now.Add(want)) {
			t.Fatalf("got %+v, want a wait of %s", r, want)
		}
		now = r.at.Add(time.Second)
	}
	for range 20 {
		r = r.next(r.at)
	}
	if r.wait != reviveWaitMax {
		t.Fatalf("waits %s", r.wait)
	}
	if r = r.next(r.at.Add(revivedFor + time.Second)); r.wait != ReviveWait {
		t.Fatalf("waits %s after it had stayed up", r.wait)
	}
}
