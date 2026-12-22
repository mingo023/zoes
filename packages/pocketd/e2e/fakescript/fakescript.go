// Package fakescript is the fake agents' script mode. A prompt that contains
// the name of a file in $HOME/fake-script, anywhere, runs that file's lines in
// the agent's folder:
//
//	put-file <path> <text>       write text to path
//	exec <command>               run it with sh, recorded as a command with its real exit code
//	try <command>                the same, but ask first, as the agent does in the access it was started with
//	mcp <tool> <json>            call a Zoes tool, recorded as a tool call with its result
//	ask <question>               ask the owner and wait for the answer
//	await <word>                 stay in the turn until $HOME/<word> exists
//	usage <in> <out> <cached>    report tokens used; in leaves out the cached ones
//	say <text>                   reply text as it is
//	crash                        exit with status 1, in the middle of the turn
//
// A script that says nothing replies "script done".
//
// Of the names a prompt contains, the one said last runs: Zoes puts lines of
// its own before the owner's latest words. A later prompt that quotes a name,
// as a worker's report or a reminder can, runs that script again.
package fakescript

import (
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
)

// Agent does the lines only a fake agent knows how to show Zoes. Ask and Await
// are false when the turn was interrupted.
type Agent interface {
	Exec(command string, run func() (output string, code int))
	Try(command string, run func() (output string, code int))
	MCP(call string)
	Ask(question string) bool
	Await(word string) bool
	Usage(input, output, cached int)
	Say(text string)
}

// Find gives the lines of the script prompt calls for.
func Find(prompt string) (lines []string, ok bool) {
	dir := filepath.Join(os.Getenv("HOME"), "fake-script")
	files, err := os.ReadDir(dir)
	if err != nil {
		return nil, false
	}
	var name string
	end := -1
	for _, f := range files {
		i := strings.LastIndex(prompt, f.Name())
		if f.IsDir() || i < 0 {
			continue
		}
		if at := i + len(f.Name()); at > end || at == end && len(f.Name()) > len(name) {
			name, end = f.Name(), at
		}
	}
	if name == "" {
		return nil, false
	}
	b, err := os.ReadFile(filepath.Join(dir, name))
	if err != nil {
		return nil, false
	}
	return strings.Split(string(b), "\n"), true
}

// Run does lines in the working directory. It is false when an interrupt cut
// the script short.
func Run(a Agent, lines []string) bool {
	said := false
	say := func(text string) {
		said = true
		a.Say(text)
	}
	for _, line := range lines {
		line = strings.TrimSpace(line)
		verb, rest, _ := strings.Cut(line, " ")
		switch verb {
		case "":
		case "put-file":
			path, text, _ := strings.Cut(rest, " ")
			err := os.MkdirAll(filepath.Dir(path), 0o755)
			if err == nil {
				err = os.WriteFile(path, []byte(text+"\n"), 0o644)
			}
			if err != nil {
				say(err.Error())
			}
		case "exec":
			a.Exec(rest, func() (string, int) { return shell(rest) })
		case "try":
			a.Try(rest, func() (string, int) { return shell(rest) })
		case "mcp":
			a.MCP(rest)
		case "ask":
			if !a.Ask(rest) {
				return false
			}
		case "await":
			if !a.Await(rest) {
				return false
			}
		case "usage":
			var in, out, cached int
			if _, err := fmt.Sscan(rest, &in, &out, &cached); err != nil {
				say("fake script: " + line + ": " + err.Error())
				continue
			}
			a.Usage(in, out, cached)
		case "say":
			say(rest)
		case "crash":
			os.Exit(1)
		default:
			say("fake script: unknown line: " + line)
		}
	}
	if !said {
		a.Say("script done")
	}
	return true
}

func shell(command string) (output string, code int) {
	out, err := exec.Command("sh", "-c", command).CombinedOutput()
	var exit *exec.ExitError
	switch {
	case errors.As(err, &exit):
		return string(out), exit.ExitCode()
	case err != nil:
		return err.Error(), 127
	}
	return string(out), 0
}
