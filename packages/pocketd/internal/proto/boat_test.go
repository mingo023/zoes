package proto

import "testing"

var balance = 14.8

var boatServerGolden = map[string]any{
	"boat_account":              NewBoatAccount("b1", true, "plan_20", &balance),
	"boat_account_disconnected": NewBoatAccount("b2", false, "", nil),
	"error_boat_key":            NewErrorCode("b3", CodeBoatKey, "Boat didn't accept that key"),
	"host_update_asleep": NewHostUpdate("", Host{ID: "cloud-1", Name: "cloud-1", Boat: "bx_k7m2p9qa", Socket: "/Users/me/.zoes/hosts/cloud-1.sock",
		Target: HostTarget{Kind: "address", Addr: "2a01:4f8::9", Port: 22, User: "user"}, Link: HostLinkState{State: LinkAsleep}}),
	"host_update_waking": NewHostUpdate("", Host{ID: "cloud-1", Name: "cloud-1", Boat: "bx_k7m2p9qa", Socket: "/Users/me/.zoes/hosts/cloud-1.sock",
		Target: HostTarget{Kind: "address", Addr: "2a01:4f8::9", Port: 22, User: "user"}, Link: HostLinkState{State: LinkWaking}}),
}

func TestBoatCreateTakesOnlyASizeBoatSells(t *testing.T) {
	for _, raw := range []string{
		`{"type":"boat.create","id":"1"}`,
		`{"type":"boat.create","id":"1","name":""}`,
		`{"type":"boat.create","id":"1","name":"cloud-1","size":"huge"}`,
		`{"type":"boat.connect","id":"1","key":""}`,
		`{"type":"host.wake","id":"1"}`,
	} {
		if _, err := DecodeClient([]byte(raw)); err != ErrMalformed {
			t.Errorf("%s: got %v, want ErrMalformed", raw, err)
		}
	}
	m, err := DecodeClient([]byte(`{"type":"boat.create","id":"1","name":"cloud-1","size":"large"}`))
	if err != nil || m.Name != "cloud-1" || m.Size != "large" {
		t.Fatalf("%+v %v", m, err)
	}
}
