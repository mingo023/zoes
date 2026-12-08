package proc

import (
	"os/exec"
	"slices"
	"syscall"
	"testing"
)

func TestParseStatReadsPastAParenthesisedName(t *testing.T) {
	s, err := parseStat([]byte("42 (a) (b c) S 7 42 40 34816 42 4194304"))
	if err != nil || s != (stat{comm: "a) (b c", state: 'S', ppid: 7, pgrp: 42, session: 40}) {
		t.Fatalf("parseStat = %+v, %v", s, err)
	}
}

func TestSplitDropsTitleFill(t *testing.T) {
	if got := split([]byte("claude\x00-p\x00\x00\x00")); !slices.Equal(got, []string{"claude", "-p"}) {
		t.Fatalf("split = %q", got)
	}
	if got := split(nil); got != nil {
		t.Fatalf("split(nil) = %q", got)
	}
}

func TestGroupInFindsTheGroupUnderItsShell(t *testing.T) {
	pgid := start(t, "sh", "-c", "sleep 10 & sleep 10 & wait").Process.Pid
	var pids []int
	eventually(t, "three members", func() bool {
		pids, _ = GroupIn(pgid, pgid)
		return len(pids) == 3
	})
	if !slices.IsSorted(pids) || !slices.Contains(pids, pgid) {
		t.Fatalf("members = %v", pids)
	}
}

func TestGroupInFallsBackToEveryProcessWhenNoneOfTheGroupIsUnderRoot(t *testing.T) {
	pgid := start(t, "sh", "-c", "sleep 10 & sleep 10 & wait").Process.Pid
	elsewhere := start(t, "sleep", "10").Process.Pid
	eventually(t, "three members", func() bool {
		pids, _ := GroupIn(pgid, elsewhere)
		return len(pids) == 3
	})
}

func TestDescendantsReachTheRootsGrandchildren(t *testing.T) {
	root := start(t, "sh", "-c", `sh -c "sleep 10 & wait" & wait`).Process.Pid
	var tree []int
	eventually(t, "a shell, its shell and that one's sleep", func() bool {
		tree, _ = descendants(root)
		return len(tree) == 3
	})
	if tree[0] != root {
		t.Fatalf("descendants = %v, want %d first", tree, root)
	}
	if _, err := descendants(1 << 30); err == nil {
		t.Fatal("descendants of a pid that isn't running succeeded")
	}
}

func TestReadOfALiveProcessWithoutArgvIsPartial(t *testing.T) {
	// A kernel thread, like a process mid-exec, shows no command line at all: kthreadd is always pid 2.
	if s, err := readStat(2); err != nil || s.comm != "kthreadd" {
		t.Skip("pid 2 isn't kthreadd here")
	}
	if p, err := Read(2); err != nil || !p.Partial || !slices.Equal(p.Argv, []string{"kthreadd"}) {
		t.Fatalf("Read(2) = %+v, %v", p, err)
	}
}

func TestAProcessRunWithABlankArgv0IsReadByItsNameAndIsNotPartial(t *testing.T) {
	// As exec -a "" leaves one: its command line is never filled in, so it isn't waited for.
	cmd := exec.Command("sleep", "10")
	cmd.Args[0] = ""
	if err := cmd.Start(); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		cmd.Process.Signal(syscall.SIGKILL)
		cmd.Wait()
	})
	var p Proc
	eventually(t, "sleep's own name", func() bool {
		p, _ = Read(cmd.Process.Pid)
		return slices.Equal(p.Argv, []string{"sleep"}) && !p.Partial
	})
	for range 20 {
		if p, err := Read(cmd.Process.Pid); err != nil || p.Partial || !slices.Equal(p.Argv, []string{"sleep"}) {
			t.Fatalf("Read = %+v, %v", p, err)
		}
	}
}
