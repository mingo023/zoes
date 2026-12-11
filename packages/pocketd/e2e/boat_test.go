//go:build unix

package e2e

import (
	"strings"
	"testing"

	"pocketd/internal/boat/boattest"
	"pocketd/internal/proto"
)

func boatAPI(url string) func(*Harness) {
	return func(h *Harness) { h.Env = append(h.Env, "ZOES_BOAT_API="+url+"/api/v1") }
}

// raw is the answer to request id as sent, kept in seen.
func raw(p *Phone, id string, seen *[]string) string {
	p.t.Helper()
	return p.WaitFor("the answer to "+id, func(m Message) bool {
		*seen = append(*seen, m.Raw)
		return m.ID == id
	}).Raw
}

func TestABoatMachineIsMadeLinkedSleptWokenAndDeletedWithoutItsKeyLeaking(t *testing.T) {
	const key, wrong = "boat_live_7f3a9c1e", "boat_live_wrong_51d0"
	srv := boattest.New(key)
	t.Cleanup(srv.Close)
	host := Start(t, asHost)
	mac := Start(t, fakeSSH, boatAPI(srv.URL))
	reach(t, mac, host)
	owner := mac.Owner(proto.CapHosts, proto.CapBoat)
	var seen []string

	owner.Send(map[string]any{"type": "boat.status", "id": "status"})
	if f := raw(owner, "status", &seen); !strings.Contains(f, `"connected":false`) {
		t.Fatalf("before a key: %s", f)
	}
	owner.Send(map[string]any{"type": "boat.create", "id": "early", "name": "cloud-1"})
	if f := answer(owner, "early", &seen); f.Code != proto.CodeNoBoat {
		t.Fatalf("a machine before an account: %+v", f)
	}
	owner.Send(map[string]any{"type": "boat.connect", "id": "wrong", "key": wrong})
	if f := answer(owner, "wrong", &seen); f.Code != proto.CodeBoatKey {
		t.Fatalf("a wrong key: %+v", f)
	}
	owner.Send(map[string]any{"type": "boat.connect", "id": "right", "key": key})
	if f := raw(owner, "right", &seen); !strings.Contains(f, `"connected":true`) {
		t.Fatalf("the right key: %s", f)
	}

	owner.Send(map[string]any{"type": "boat.create", "id": "make", "name": "cloud-1"})
	made := answer(owner, "make", &seen)
	if made.Type != "host.update" || made.Host.Boat == "" {
		t.Fatalf("made: %+v", made)
	}
	id, sandbox := made.Host.ID, made.Host.Boat
	// The host's pocketd already runs, so no install writes boat.json here; internal/hosts tests that path.
	waitLink(owner, id, proto.LinkOnline, "")

	owner.Send(map[string]any{"type": "host.sleep", "id": "sleep", "hostId": id})
	if f := answer(owner, "sleep", &seen); f.Type != "ack" {
		t.Fatalf("sleep: %+v", f)
	}
	waitLink(owner, id, proto.LinkAsleep, "")
	owner.Send(map[string]any{"type": "host.wake", "id": "wake", "hostId": id})
	if f := answer(owner, "wake", &seen); f.Type != "ack" {
		t.Fatalf("wake: %+v", f)
	}
	waitLink(owner, id, proto.LinkOnline, "")

	owner.Send(map[string]any{"type": "host.remove", "id": "remove", "hostId": id})
	if f := answer(owner, "remove", &seen); f.Type != "ack" {
		t.Fatalf("remove: %+v", f)
	}
	if _, ok := srv.Get(sandbox); ok {
		t.Fatal("the sandbox outlives its host")
	}

	for _, raw := range seen {
		if strings.Contains(raw, key) || strings.Contains(raw, wrong) {
			t.Errorf("a frame holds a key: %s", raw)
		}
	}
	// Stopped first, so the log is read once pocketd has written its last line.
	mac.Shutdown()
	if out := mac.log.String(); strings.Contains(out, key) || strings.Contains(out, wrong) {
		t.Errorf("pocketd's output holds a key: %s", out)
	}
}
