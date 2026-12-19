package sharework

import (
	"pocketd/internal/sysstat"
	"testing"
)

func TestCPUOrderingUsesTheLastMinuteOfTicks(t *testing.T) {
	rows := []sysstat.Stats{{T: 0, CPU: sysstat.CPU{Total: 100, Busy: 10}}, {T: 60000, CPU: sysstat.CPU{Total: 200, Busy: 60}}, {T: 120000, CPU: sysstat.CPU{Total: 300, Busy: 80}}}
	if got := MinuteCPU(rows); got != 0.2 {
		t.Fatal(got)
	}
	rows[2].Boot = 1
	if got := MinuteCPU(rows); got != 0 {
		t.Fatal(got)
	}
}

func TestTheOSComesFromTheSystemTheMachineNames(t *testing.T) {
	for system, want := range map[string]string{"macOS 15.1": MacOS, "macOS": MacOS, "Ubuntu 24.04 LTS": Linux, "Linux": Linux, "": ""} {
		if got := OS(sysstat.Stats{System: system}); got != want {
			t.Fatalf("%q: %q", system, got)
		}
	}
}
func TestAMachineSeenOnceReportsItsLoadPerCore(t *testing.T) {
	var s Service
	if got := s.Observe("a", sysstat.Stats{T: 1, Cores: 4, Load: [3]float64{3.6}}); got != 0.9 {
		t.Fatal(got)
	}
	if got := s.Observe("b", sysstat.Stats{T: 1, Cores: 2, Load: [3]float64{8}}); got != 1 {
		t.Fatal(got)
	}
	if got := s.Observe("c", sysstat.Stats{T: 1}); got != 0 {
		t.Fatal(got)
	}
}
func TestOnlyMacOSLinuxOrNoOSIsARequirementZoesKnows(t *testing.T) {
	for os, want := range map[string]bool{"": true, MacOS: true, Linux: true, "windows": false, "macOS": false} {
		if KnownOS(os) != want {
			t.Fatal(os)
		}
	}
}
