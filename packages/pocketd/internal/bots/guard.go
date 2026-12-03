package bots

import (
	"cmp"
	"encoding/json"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
)

// The guard is a mistake-catcher, not the security boundary: it stops a Bot doing what the Software house
// leaves to the client (merging, deploying production) and the PM writing code. A Bot that means to get
// around it can; the account it runs on is what bounds it.

// Call is what a PreToolUse hook is told of a tool call, as far as the guard reads it.
type Call struct {
	Tool  string          `json:"tool_name"`
	Input json.RawMessage `json:"tool_input"`
	Cwd   string          `json:"cwd"`
	// Agent is the session's --agent, as software-house:pm; Claude Code sends it for a session started with one.
	Agent string `json:"agent_type"`
}

const (
	denyMerge      = "Bots never merge a pull request: the client presses Merge on it themselves. Report that it is ready instead."
	denyMain       = "Bots never push to main or master: push a branch of your own and open a pull request."
	denyProduction = "Bots never deploy production: it deploys when the client merges to main."
)

var writes = []string{"Edit", "Write", "MultiEdit", "NotebookEdit"}

var mergeEndpoint = regexp.MustCompile(`pulls/[^/\s]+/merge\b|mergePullRequest|enablePullRequestAutoMerge`)

// Guard is why c is denied, or "" to let it through. teams holds every Team's folder; branch is the branch
// checked out in a folder, "" when it can't tell.
func Guard(c Call, teams string, branch func(dir string) string) string {
	if slices.Contains(writes, c.Tool) && roleOf(c.Agent) == PM {
		return pmWrite(c, teams)
	}
	if c.Tool != "Bash" {
		return ""
	}
	var in struct {
		Command string `json:"command"`
	}
	json.Unmarshal(c.Input, &in)
	return script(in.Command, func() string { return branch(c.Cwd) })
}

func roleOf(agent string) Role {
	return Role(strings.TrimPrefix(agent, Plugin+":"))
}

// pmWrite lets the PM write only inside the teams' folders.
func pmWrite(c Call, teams string) string {
	var in struct {
		File     string `json:"file_path"`
		Notebook string `json:"notebook_path"`
	}
	json.Unmarshal(c.Input, &in)
	path := cmp.Or(in.File, in.Notebook)
	if !filepath.IsAbs(path) {
		path = filepath.Join(c.Cwd, path)
	}
	if rel, err := filepath.Rel(teams, filepath.Clean(path)); err == nil && rel != ".." && !strings.HasPrefix(rel, ".."+string(filepath.Separator)) {
		return ""
	}
	return "The PM never writes code: it writes only in the team folder. Hire a Dev with delegate_task (bot \"dev\") to change " + path + "."
}

// script is why a shell script is denied, checking each command in it.
func script(text string, branch func() string) string {
	for _, words := range commands(text) {
		if why := command(words, branch); why != "" {
			return why
		}
	}
	return ""
}

// wrappers run the command that follows them.
var wrappers = []string{"sudo", "command", "env", "exec", "time", "nohup"}

func command(words []string, branch func() string) string {
	for len(words) > 0 && (slices.Contains(wrappers, words[0]) || strings.Contains(words[0], "=") && !strings.HasPrefix(words[0], "-")) {
		words = words[1:]
	}
	if len(words) == 0 {
		return ""
	}
	switch filepath.Base(words[0]) {
	case "sh", "bash", "zsh":
		if i := slices.Index(words, "-c"); i > 0 && i+1 < len(words) {
			return script(words[i+1], branch)
		}
	case "git":
		return gitPush(words[1:], branch)
	case "gh":
		return gh(words[1:])
	}
	return ""
}

// gitPush denies a push that lands on main or master. A push naming no branch pushes the one checked out.
func gitPush(args []string, branch func() string) string {
	for len(args) > 0 && strings.HasPrefix(args[0], "-") {
		if args[0] == "-C" || args[0] == "-c" {
			args = args[min(2, len(args)):]
		} else {
			args = args[1:]
		}
	}
	if len(args) == 0 || args[0] != "push" {
		return ""
	}
	var positional []string
	for i := 1; i < len(args); i++ {
		switch a := args[i]; {
		case a == "--all" || a == "--mirror":
			return denyMain
		case a == "-o" || a == "--push-option" || a == "--repo" || a == "--receive-pack" || a == "--exec":
			i++
		case !strings.HasPrefix(a, "-"):
			positional = append(positional, a)
		}
	}
	refs := []string{"HEAD"}
	if len(positional) > 1 {
		refs = positional[1:]
	}
	for _, ref := range refs {
		dst := ref
		if i := strings.LastIndex(ref, ":"); i >= 0 {
			dst = ref[i+1:]
		}
		dst = strings.TrimPrefix(dst, "+")
		if dst == "HEAD" {
			dst = branch()
		}
		if dst = strings.TrimPrefix(dst, "refs/heads/"); dst == "main" || dst == "master" {
			return denyMain
		}
	}
	return ""
}

func gh(args []string) string {
	var positional []string
	for i := 0; i < len(args); i++ {
		switch a := args[i]; {
		case a == "-R" || a == "--repo":
			i++
		case !strings.HasPrefix(a, "-"):
			positional = append(positional, a)
		}
	}
	if len(positional) < 2 {
		return ""
	}
	switch area, verb := positional[0], positional[1]; {
	case area == "pr" && verb == "merge":
		return denyMerge
	case area == "workflow" && verb == "run":
		if slices.ContainsFunc(args, func(a string) bool { return strings.Contains(strings.ToLower(a), "production") }) {
			return denyProduction
		}
	case area == "api":
		if slices.ContainsFunc(args, mergeEndpoint.MatchString) {
			return denyMerge
		}
	}
	return ""
}

// commands splits a shell script into its commands' words, with quotes taken off. It reads what a Bot
// usually writes, not all of sh: a command it can't split is let through.
func commands(text string) [][]string {
	var out [][]string
	var words []string
	var word strings.Builder
	in := false
	endWord := func() {
		if in {
			words = append(words, word.String())
			word.Reset()
			in = false
		}
	}
	endCommand := func() {
		endWord()
		if len(words) > 0 {
			out = append(out, words)
			words = nil
		}
	}
	rs := []rune(text)
	for i := 0; i < len(rs); i++ {
		switch r := rs[i]; {
		case r == '\\' && i+1 < len(rs):
			i++
			word.WriteRune(rs[i])
			in = true
		case r == '\'':
			in = true
			for i++; i < len(rs) && rs[i] != '\''; i++ {
				word.WriteRune(rs[i])
			}
		case r == '"':
			in = true
			for i++; i < len(rs) && rs[i] != '"'; i++ {
				if rs[i] == '\\' && i+1 < len(rs) {
					i++
				}
				word.WriteRune(rs[i])
			}
		case r == ' ' || r == '\t':
			endWord()
		case strings.ContainsRune(";&|\n()`", r):
			endCommand()
		default:
			word.WriteRune(r)
			in = true
		}
	}
	endCommand()
	return out
}

// Hook is the guard as a PreToolUse hook: what it prints for the hook's input, or nothing to let the call
// go on as if there were no hook. Input it can't read is let through.
func Hook(input []byte, teams string, branch func(dir string) string) []byte {
	var c Call
	if json.Unmarshal(input, &c) != nil {
		return nil
	}
	why := Guard(c, teams, branch)
	if why == "" {
		return nil
	}
	out, _ := json.Marshal(map[string]any{"hookSpecificOutput": map[string]string{
		"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": why,
	}})
	return out
}
