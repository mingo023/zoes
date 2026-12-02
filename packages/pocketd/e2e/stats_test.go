package e2e

import (
	"os/exec"
	"runtime"
	"strings"
	"testing"

	"pocketd/internal/ops"
)

func TestStatsOnAMacSplitsTheCPUAndReportsTheGPUItHas(t *testing.T) {
	if runtime.GOOS != "darwin" {
		t.Skip("the GPU and energy readings are macOS only")
	}
	ioreg, err := exec.Command("ioreg", "-r", "-d", "1", "-c", "IOAccelerator").Output()
	if err != nil {
		t.Fatal(err)
	}
	h := Start(t)
	c := h.Ops()
	c.Send(ops.Msg{Op: "stats", ID: "1", Procs: true})
	var m ops.Msg
	for m.Ev != "stats" {
		if m, err = c.Recv(); err != nil {
			t.Fatal(err)
		}
	}
	s := m.Stats
	if s.CPU.User == 0 || s.CPU.User+s.CPU.System > s.CPU.Busy {
		t.Fatalf("cpu %+v", s.CPU)
	}
	if has := strings.Contains(string(ioreg), "PerformanceStatistics"); has != (s.GPU != nil) {
		t.Fatalf("ioreg lists GPU statistics: %v, stats has a GPU: %+v", has, s.GPU)
	}
	if s.GPU != nil && (s.GPU.Name == "" || s.GPU.Util < 0 || s.GPU.Util > 100) {
		t.Fatalf("gpu %+v", *s.GPU)
	}
	if s.Battery != nil && (s.Battery.Pct < 0 || s.Battery.Pct > 100) {
		t.Fatalf("battery %+v", *s.Battery)
	}
}
