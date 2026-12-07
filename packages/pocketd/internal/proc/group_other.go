//go:build !linux

package proc

// GroupIn lists group pgid's live processes, in pid order. Off Linux the kernel answers by group directly, so root,
// the process the group is looked for under, goes unused.
func GroupIn(pgid, _ int) ([]int, error) {
	return Members(pgid)
}
