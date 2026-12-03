package main

import (
	"io"
	"os"
	"strings"

	"pocketd/internal/bots"
	"pocketd/internal/gitcmd"
)

// guard is the Software house plugin's PreToolUse hook: it prints a deny for what a Bot leaves to the client,
// and nothing otherwise, so a failure lets the call go on as if there were no hook. teams holds every Team's
// folder. The hook names this binary and the folder when the plugin is extracted, so it needs no env.
func guard(teams string) error {
	input, err := io.ReadAll(os.Stdin)
	if err != nil {
		return nil
	}
	os.Stdout.Write(bots.Hook(input, teams, branch))
	return nil
}

// branch is the branch checked out in dir; "" when git can't tell.
func branch(dir string) string {
	out, err := gitcmd.Command("-C", dir, "symbolic-ref", "--quiet", "--short", "HEAD").Output()
	if err != nil {
		return ""
	}
	return strings.TrimSpace(string(out))
}
