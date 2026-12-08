package proc

import (
	"bytes"
	"errors"
	"os"
	"slices"
	"strconv"
	"strings"
)

// stat is the part of /proc/<pid>/stat this package uses.
type stat struct {
	comm                string
	state               byte
	ppid, pgrp, session int
}

// readStat parses /proc/<pid>/stat. comm sits in parentheses and may itself
// hold spaces and parentheses, so the fields after it start at the last ')'.
func readStat(pid int) (stat, error) {
	b, err := os.ReadFile("/proc/" + strconv.Itoa(pid) + "/stat")
	if err != nil {
		return stat{}, err
	}
	return parseStat(b)
}

func parseStat(b []byte) (stat, error) {
	open, end := bytes.IndexByte(b, '('), bytes.LastIndexByte(b, ')')
	if open < 0 || end < open {
		return stat{}, errors.New("proc: malformed stat")
	}
	f := strings.Fields(string(b[end+1:]))
	if len(f) < 4 || len(f[0]) != 1 {
		return stat{}, errors.New("proc: malformed stat")
	}
	var s stat
	s.comm, s.state = string(b[open+1:end]), f[0][0]
	var err error
	if s.ppid, err = strconv.Atoi(f[1]); err != nil {
		return stat{}, err
	}
	if s.pgrp, err = strconv.Atoi(f[2]); err != nil {
		return stat{}, err
	}
	if s.session, err = strconv.Atoi(f[3]); err != nil {
		return stat{}, err
	}
	return s, nil
}

// pids lists every process /proc shows.
func pids() ([]int, error) {
	ents, err := os.ReadDir("/proc")
	if err != nil {
		return nil, err
	}
	var ps []int
	for _, e := range ents {
		if pid, err := strconv.Atoi(e.Name()); err == nil {
			ps = append(ps, pid)
		}
	}
	return ps, nil
}

func Members(pgid int) ([]int, error) {
	all, err := pids()
	if err != nil {
		return nil, err
	}
	var out []int
	for _, pid := range all {
		if s, err := readStat(pid); err == nil && s.pgrp == pgid && s.state != 'Z' {
			out = append(out, pid)
		}
	}
	slices.Sort(out)
	return out, nil
}

// GroupIn lists group pgid's live processes, in pid order, looking only at root and the processes under it: a
// terminal's group, found from its shell, costs a few reads of /proc rather than one of every process on the machine,
// as Members takes. A group with none of its processes left under root, as when a dead parent left them to init,
// falls back to Members.
func GroupIn(pgid, root int) ([]int, error) {
	tree, err := descendants(root)
	if err != nil {
		return Members(pgid)
	}
	var out []int
	for _, pid := range tree {
		if s, err := readStat(pid); err == nil && s.pgrp == pgid && s.state != 'Z' {
			out = append(out, pid)
		}
	}
	if len(out) == 0 {
		return Members(pgid)
	}
	slices.Sort(out)
	return out, nil
}

// descendants is root and every process under it. It fails only when root's own children can't be read: root gone, or
// a kernel built without them.
func descendants(root int) ([]int, error) {
	kids, err := children(root)
	if err != nil {
		return nil, err
	}
	out := append([]int{root}, kids...)
	for i := 1; i < len(out); i++ {
		kids, _ := children(out[i]) // whatever it could read: one gone since its parent listed it has none
		out = append(out, kids...)
	}
	return out, nil
}

// children lists the processes pid started, from each of its threads' children file. err is the first that couldn't
// be read; the others' children are still listed.
func children(pid int) (kids []int, err error) {
	dir := "/proc/" + strconv.Itoa(pid) + "/task/"
	tasks, err := os.ReadDir(dir)
	if err != nil {
		return nil, err
	}
	for _, task := range tasks {
		b, rerr := os.ReadFile(dir + task.Name() + "/children")
		if rerr != nil {
			if err == nil {
				err = rerr
			}
			continue
		}
		for _, f := range strings.Fields(string(b)) {
			if pid, err := strconv.Atoi(f); err == nil {
				kids = append(kids, pid)
			}
		}
	}
	return kids, err
}

// Read falls back to the kernel's name when argv is unreadable or blank: a
// zombie, a kernel thread, a process run with an empty argv[0], or one in the
// middle of an exec. That last is Partial: while exec sets up the new argv the
// kernel shows no command line at all, though it shows the new name already.
// A blank argv still reads as its NULs, so it never is.
// environ is readable only for the same user.
func Read(pid int) (Proc, error) {
	dir := "/proc/" + strconv.Itoa(pid) + "/"
	b, err := os.ReadFile(dir + "cmdline")
	if argv := split(b); err == nil && len(argv) > 0 && argv[0] != "" {
		env, _ := os.ReadFile(dir + "environ")
		return Proc{Pid: pid, Argv: argv, Env: split(env)}, nil
	}
	s, serr := readStat(pid)
	if serr != nil {
		return Proc{}, serr
	}
	return Proc{Pid: pid, Argv: []string{s.comm}, Partial: err == nil && len(b) == 0 && s.state != 'Z'}, nil
}

func Parent(pid int) (int, error) {
	s, err := readStat(pid)
	if err != nil {
		return 0, err
	}
	return s.ppid, nil
}

// split reads NUL-terminated strings. A process that rewrote its title in
// place leaves NUL fill, so trailing empty strings are dropped.
func split(b []byte) []string {
	b = bytes.TrimRight(b, "\x00")
	if len(b) == 0 {
		return nil
	}
	var out []string
	for s := range bytes.SplitSeq(b, []byte{0}) {
		out = append(out, string(s))
	}
	return out
}
