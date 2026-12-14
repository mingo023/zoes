package preview

import (
	"net/netip"
	"strconv"
	"strings"

	"pocketd/internal/ports"
)

// socketUID is the uid of the socket at local that is connected to remote, read from the text of /proc/net/tcp or tcp6.
func socketUID(table []byte, local, remote netip.AddrPort) (int, bool) {
	for line := range strings.Lines(string(table)) {
		f := strings.Fields(line)
		if len(f) < 8 {
			continue
		}
		l, lok := procAddrPort(f[1])
		r, rok := procAddrPort(f[2])
		if !lok || !rok || l != local || r != remote {
			continue
		}
		uid, err := strconv.Atoi(f[7])
		return uid, err == nil
	}
	return 0, false
}

func procAddrPort(s string) (netip.AddrPort, bool) {
	host, port, _ := strings.Cut(s, ":")
	n, err := strconv.ParseUint(port, 16, 16)
	addr, ok := ports.ProcAddr(host)
	return netip.AddrPortFrom(addr, uint16(n)), err == nil && ok
}

// unmapped is ap with an IPv4-mapped address as plain IPv4, as /proc/net prints a socket's.
func unmapped(ap netip.AddrPort) netip.AddrPort {
	return netip.AddrPortFrom(ap.Addr().Unmap(), ap.Port())
}
