package main

import (
	"encoding/json"
	"io"
	"os"
	"path/filepath"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/daemon"
	"pocketd/internal/proc"
	"pocketd/internal/providers"
	"pocketd/internal/statedb"
)

// guard is the bots plugin's PreToolUse hook: it prints a deny or an ask for what a bot run leaves to the owner, and
// nothing otherwise. The run comes from ANYWHERE_RUN and is trusted only when pocketd's record of it names this
// hook's session and the claude above it; pocketd.db is opened read-only, and a claimed run whose record names
// another session or claude is reported to pocketd over sock. The hook names this binary and pocketd's
// home when the plugin is extracted.
func guard(sock, arg string) error {
	input, err := io.ReadAll(os.Stdin)
	if err != nil {
		return nil
	}
	var c bots.Call
	json.Unmarshal(input, &c)
	run := os.Getenv("ANYWHERE_RUN")
	s := session(guardHome(arg), run, c.SessionID)
	if s.Mismatch != "" {
		pid, _, _ := nearestClaude()
		reportMismatch(sock, run, c.SessionID, pid)
	}
	os.Stdout.Write(bots.Hook(input, s))
	return nil
}

// guardHome is pocketd's home: a plugin 0.1.81 extracted names <home>/state/teams instead.
func guardHome(arg string) string {
	if filepath.Base(arg) == bots.TeamsDir && filepath.Base(filepath.Dir(arg)) == "state" {
		return filepath.Dir(filepath.Dir(arg))
	}
	return arg
}

// session is the run this hook runs for, or a session that fails closed.
func session(home, run, sid string) bots.Session {
	if run == "" {
		return bots.Session{Git: bots.LocalGit}
	}
	db, err := statedb.OpenReadOnly(home)
	if err != nil {
		return bots.Session{Git: bots.LocalGit}
	}
	defer db.Close()
	st := filepath.Join(home, "state")
	return bots.LoadSession(botstore.OpenReadOnly(db, st), st, run, sid, nearestClaude)
}

// nearestClaude is the claude nearest above this hook, with its start time: a claude a bot runs from its Bash is
// nearer than the bot's own, and `pocketd pipe` is no claude.
func nearestClaude() (int, int64, bool) {
	pid := os.Getppid()
	for range 16 {
		if pid <= 1 {
			return 0, 0, false
		}
		if p, err := proc.Read(pid); err == nil && daemon.Provider(p.Argv) == providers.Claude.ID {
			started, err := proc.Started(pid)
			return pid, started, err == nil
		}
		parent, err := proc.Parent(pid)
		if err != nil {
			return 0, 0, false
		}
		pid = parent
	}
	return 0, 0, false
}
