package sharework

import (
	"pocketd/internal/proto"
	"testing"
)

func TestHostRelayingIsOffUntilTheMacTurnsItOn(t *testing.T) {
	s := service(t)
	detach := s.Attach(func(any) {})
	defer detach()
	if s.HasBridge() {
		t.Fatal("enabled by default")
	}
	if _, err := s.Relay(t.Context(), proto.TaskRequest{RequestID: "r"}); err == nil {
		t.Fatal("sent while off")
	}
	s.Enable(true)
	if !s.HasBridge() {
		t.Fatal("not enabled")
	}
}
func TestAHostUsesOnlyTheConnectionTheMacAlreadyHolds(t *testing.T) {
	s := service(t)
	detach := s.Attach(func(v any) {
		r := v.(proto.TaskRequest)
		s.Reply(proto.TaskResult{RequestID: r.RequestID, Summary: "done", Branch: "zoes/task-test"})
	})
	defer detach()
	s.Enable(true)
	result, err := s.Relay(t.Context(), proto.TaskRequest{Type: "task.request", RequestID: "r", Caller: "a", MachineID: "this-mac", Brief: "test"})
	if err != nil || result.Branch != "zoes/task-test" {
		t.Fatal(result, err)
	}
}
func TestAnOldConnectionClosingDoesNotDisableItsReplacement(t *testing.T) {
	s := service(t)
	old := s.Attach(func(any) {})
	detach := s.Attach(func(any) {})
	defer detach()
	s.Enable(true)
	old()
	if !s.HasBridge() {
		t.Fatal("replacement detached")
	}
}
