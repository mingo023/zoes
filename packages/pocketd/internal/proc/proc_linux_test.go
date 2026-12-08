package proc

import (
	"os/exec"
	"slices"
	"syscall"
	"testing"
	"time"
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

func TestAGroupFindsItsMembersUnderItsShell(t *testing.T) {
	pgid := start(t, "sh", "-c", "sleep 10 & sleep 10 & wait").Process.Pid
	var g Group
	var pids []int
	eventually(t, "three members", func() bool {
		pids, _ = g.Members(pgid, pgid, time.Now())
		return len(pids) == 3
	})
	if !slices.IsSorted(pids) || !slices.Contains(pids, pgid) {
		t.Fatalf("members = %v", pids)
	}
	if under, _ := groupUnder(pgid, pgid); !slices.Equal(under, pids) {
		t.Fatalf("under its shell = %v, want %v", under, pids)
	}
}

func TestAGroupNoneOfWhichIsUnderRootIsReadFromEveryProcess(t *testing.T) {
	pgid := start(t, "sh", "-c", "sleep 10 & sleep 10 & wait").Process.Pid
	elsewhere := start(t, "sleep", "10").Process.Pid
	var g Group
	eventually(t, "three members", func() bool {
		pids, _ := g.Members(pgid, elsewhere, time.Now())
		return len(pids) == 3
	})
}

func TestAGroupFindsAMemberLeftToInitBeforeItsFirstLook(t *testing.T) {
	// The inner shell starts a sleep and exits at once: init takes the sleep, still in the group. The true keeps the
	// shell from exec'ing its last sleep.
	pgid := start(t, "sh", "-c", `sh -c "sleep 30 &"; sleep 30; true`).Process.Pid
	var all []int
	eventually(t, "the shell, its sleep and the one left to init", func() bool {
		all, _ = Members(pgid)
		under, _ := groupUnder(pgid, pgid)
		return len(all) == 3 && len(under) == 2
	})
	var g Group
	at := time.Now()
	for i := range 3 {
		if got, _ := g.Members(pgid, pgid, at.Add(time.Duration(i)*time.Second)); !slices.Equal(got, all) {
			t.Fatalf("look %d = %v, want %v", i, got, all)
		}
	}
}

func TestAGroupFollowsAMemberItSawLeftToInit(t *testing.T) {
	pgid := start(t, "sh", "-c", `sh -c "sleep 30 & sleep 0.5"; sleep 30; true`).Process.Pid
	var g Group
	at := time.Now()
	eventually(t, "the inner shell's sleeps, under the shell", func() bool {
		got, _ := g.Members(pgid, pgid, at)
		return len(got) >= 3 && !g.outside
	})
	var all []int
	eventually(t, "the inner shell gone", func() bool {
		all, _ = Members(pgid)
		under, _ := groupUnder(pgid, pgid)
		return len(all) == 3 && len(under) == 2
	})
	for i := 1; i <= 3; i++ {
		if got, _ := g.Members(pgid, pgid, at.Add(time.Duration(i)*time.Second)); !slices.Equal(got, all) {
			t.Fatalf("look %d = %v, want %v", i, got, all)
		}
	}
}

func TestAGroupFindsAMemberLeftToInitUnseenByItsNextRescan(t *testing.T) {
	// The inner shell comes and goes between two looks, so no look sees the sleep leave the tree, and the shell becomes
	// a sleep itself: the group under it is only it, as for a shell at its prompt.
	pgid := start(t, "sh", "-c", `sleep 0.3; sh -c "sleep 30 &"; exec sleep 30`).Process.Pid
	var g Group
	at := time.Now()
	eventually(t, "the shell and its first sleep", func() bool {
		got, _ := g.Members(pgid, pgid, at)
		return len(got) == 2
	})
	var all []int
	eventually(t, "the sleep left to init", func() bool {
		all, _ = Members(pgid)
		under, _ := groupUnder(pgid, pgid)
		return len(all) == 2 && slices.Equal(under, []int{pgid})
	})
	if got, _ := g.Members(pgid, pgid, at.Add(time.Second)); !slices.Equal(got, []int{pgid}) {
		t.Fatalf("a look between rescans = %v, want only the shell", got)
	}
	if got, _ := g.Members(pgid, pgid, at.Add(GroupRescan)); !slices.Equal(got, all) {
		t.Fatalf("the rescan = %v, want %v", got, all)
	}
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
