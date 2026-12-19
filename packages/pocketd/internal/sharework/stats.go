package sharework

import (
	"strings"

	"pocketd/internal/sysstat"
)

const (
	MacOS = "macos"
	Linux = "linux"
)

func KnownOS(os string) bool { return os == "" || os == MacOS || os == Linux }

func OS(st sysstat.Stats) string {
	switch {
	case st.System == "":
		return ""
	case strings.HasPrefix(st.System, "macOS"):
		return MacOS
	default:
		return Linux
	}
}

func MinuteCPU(readings []sysstat.Stats) float64 {
	if len(readings) < 2 {
		return 0
	}
	last := readings[len(readings)-1]
	first := readings[0]
	for _, r := range readings[:len(readings)-1] {
		if r.T <= last.T-60000 {
			first = r
		}
	}
	if last.Boot != first.Boot || last.CPU.Total <= first.CPU.Total || last.CPU.Busy < first.CPU.Busy {
		return 0
	}
	return float64(last.CPU.Busy-first.CPU.Busy) / float64(last.CPU.Total-first.CPU.Total)
}
func (s *Service) Observe(id string, reading sysstat.Stats) float64 {
	s.readMu.Lock()
	defer s.readMu.Unlock()
	if s.readings == nil {
		s.readings = map[string][]sysstat.Stats{}
	}
	list := append(s.readings[id], reading)
	for len(list) > 2 && list[1].T <= reading.T-60000 {
		list = list[1:]
	}
	s.readings[id] = list
	// A Machine seen once has no minute to measure yet; its load average stands in, so the first fan-out of a
	// session still sees which Machine is busy.
	if len(list) < 2 && reading.Cores > 0 {
		return min(1, reading.Load[0]/float64(reading.Cores))
	}
	return MinuteCPU(list)
}
