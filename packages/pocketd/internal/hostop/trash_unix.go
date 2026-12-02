//go:build unix

package hostop

import (
	"os"
	"syscall"
)

func sameDevice(a, b string) (bool, error) {
	ia, err := os.Lstat(a)
	if err != nil {
		return false, err
	}
	ib, err := os.Lstat(b)
	if err != nil {
		return false, err
	}
	return uint64(ia.Sys().(*syscall.Stat_t).Dev) == uint64(ib.Sys().(*syscall.Stat_t).Dev), nil
}
