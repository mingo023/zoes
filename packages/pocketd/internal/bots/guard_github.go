package bots

import (
	"encoding/json"
	"os"
	"path/filepath"
	"slices"
	"strings"
)

// The guard's GitHub rules (decisions 22-23). No bot or worker ever reads a GitHub token, whatever identity it
// acts as: git and gh sign in for it. They plug into Guard through its seams.
func init() {
	callRules = append(callRules, tokenFileRule)
	commandRules = append(commandRules, tokenCommandRule)
}

const denyTokenRead = "Bots never read a GitHub token or a file that holds one: git and gh already sign in as the GitHub identity the owner chose for this bot. If a command needs more access, say what it needs and ask the owner."

// tokenFiles are file names that hold a GitHub token wherever they are: git's stored credentials and .netrc.
// gh's hosts.yml is one only inside a gh folder (see namesToken).
var tokenFiles = []string{".git-credentials", ".netrc", "_netrc"}

// tokenHomes are the paths under a home folder that hold a GitHub token, matched however the command spells
// the home folder ($HOME reaches the guard as nothing).
var tokenHomes = []string{".config/gh", ".git-credentials", ".netrc", ".config/git/credentials"}

// tokenDir is pocketd's folder of the App's gh config folders, one per repository (<home>/state/bots-github).
const tokenDir = "bots-github"

// tokenEnv are the env vars gh and other tools take a GitHub token from.
var tokenEnv = []string{"GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN", "GITHUB_ENTERPRISE_TOKEN"}

// recursiveReaders are commands that read every file under a folder they are given.
var recursiveReaders = []string{"grep", "egrep", "fgrep", "rg", "ag", "ack", "tar", "zip", "7z", "cp", "rsync", "scp", "find"}

// fileTools are claude's tools that take a path, and whether they read everything under a folder.
var fileTools = map[string]bool{"Read": false, "Write": false, "Edit": false, "MultiEdit": false,
	"NotebookEdit": false, "NotebookRead": false, "Grep": true, "Glob": true, "LS": true}

// tokenPaths are the absolute folders and files that hold a GitHub token on this machine, as the guard finds
// them in the bot's own env.
func tokenPaths() []string {
	var ps []string
	add := func(p string) {
		if filepath.IsAbs(p) && p != "/dev/null" {
			ps = append(ps, filepath.Clean(p))
		}
	}
	if home, err := os.UserHomeDir(); err == nil {
		for _, h := range tokenHomes {
			add(filepath.Join(home, filepath.FromSlash(h)))
		}
	}
	if x := os.Getenv("XDG_CONFIG_HOME"); x != "" {
		add(filepath.Join(x, "gh"))
		add(filepath.Join(x, "git", "credentials"))
	}
	gh := os.Getenv("GH_CONFIG_DIR")
	add(gh)
	// An App-mode bot's gh config sits in pocketd's folder of every repository's token: all of it is guarded.
	sep := string(filepath.Separator)
	if i := strings.Index(gh, sep+tokenDir+sep); i >= 0 {
		add(gh[:i+1+len(tokenDir)])
	}
	return ps
}

// namesToken is whether p, as a command or tool names it, is or holds a GitHub token. recursive is a reader
// that reads everything under a folder, for which a folder holding a token counts too.
func namesToken(p string, recursive bool) bool {
	if p == "" {
		return false
	}
	if p == "~" || strings.HasPrefix(p, "~/") {
		if home, err := os.UserHomeDir(); err == nil {
			p = home + p[1:]
		}
	}
	p = filepath.Clean(p)
	slash := filepath.ToSlash(p)
	base := filepath.Base(p)
	switch {
	case slices.Contains(tokenFiles, base):
		return true
	case base == "hosts.yml" && (slash == "/hosts.yml" || filepath.Base(filepath.Dir(p)) == "gh"):
		return true
	case slices.Contains(strings.Split(slash, "/"), tokenDir):
		return true
	}
	for _, h := range tokenHomes {
		if slash == h || strings.HasPrefix(slash, h+"/") || strings.HasSuffix(slash, "/"+h) || strings.Contains(slash, "/"+h+"/") {
			return true
		}
	}
	if !filepath.IsAbs(p) {
		return false
	}
	for _, t := range tokenPaths() {
		if within(p, t) || recursive && within(t, p) {
			return true
		}
	}
	return false
}

// within is whether p is dir or inside it.
func within(p, dir string) bool {
	sep := string(filepath.Separator)
	return p == dir || strings.HasPrefix(p, strings.TrimSuffix(dir, sep)+sep)
}

// argPath is the path a command's argument names: a flag's value after "=", or curl's "@file".
func argPath(a string) string {
	if strings.HasPrefix(a, "-") {
		_, v, ok := strings.Cut(a, "=")
		if !ok {
			return ""
		}
		a = v
	}
	return strings.TrimPrefix(a, "@")
}

// positional are args that are not flags.
func positional(args []string) []string {
	var pos []string
	for _, a := range args {
		if !strings.HasPrefix(a, "-") {
			pos = append(pos, a)
		}
	}
	return pos
}

// gitSub is git's subcommand past its own flags, and what follows it.
func gitSub(args []string) (string, []string) {
	for i := 0; i < len(args); i++ {
		switch a := args[i]; {
		case a == "-C" || a == "-c" || a == "--git-dir" || a == "--work-tree" || a == "--namespace":
			i++
		case strings.HasPrefix(a, "-"):
		default:
			return a, args[i+1:]
		}
	}
	return "", nil
}

// tokenCommandRule denies a command that prints a GitHub token or reads a file that holds one.
func tokenCommandRule(_ Session, args []string) string {
	if len(args) == 0 {
		return ""
	}
	name, rest := filepath.Base(args[0]), args[1:]
	if readsToken(name, rest) {
		return denyTokenRead
	}
	recursive := slices.Contains(recursiveReaders, name)
	for _, a := range rest {
		if namesToken(argPath(a), recursive) {
			return denyTokenRead
		}
	}
	return ""
}

// readsToken is whether the command name runs with args prints a token: gh's, git's credential helpers',
// the keychain's, a token var, or pocketd's own credential helper.
func readsToken(name string, args []string) bool {
	pos := positional(args)
	at := func(i int) string {
		if i < len(pos) {
			return pos[i]
		}
		return ""
	}
	switch name {
	case "gh":
		switch at(0) + " " + at(1) {
		case "auth token", "auth git-credential":
			return true
		case "auth status":
			return slices.ContainsFunc(args, func(a string) bool {
				return a == "-t" || a == "--show-token" || strings.HasPrefix(a, "--show-token=")
			})
		case "config get":
			return slices.ContainsFunc(pos[2:], func(a string) bool { return strings.Contains(strings.ToLower(a), "token") })
		}
	case "git":
		sub, rest := gitSub(args)
		return sub == "credential" && slices.Contains(positional(rest), "fill") ||
			strings.HasPrefix(sub, "credential-") && slices.Contains(positional(rest), "get")
	case "security":
		v := at(0)
		return strings.HasPrefix(v, "find-") && strings.HasSuffix(v, "-password") || v == "dump-keychain" || v == "export"
	case "secret-tool":
		return at(0) == "lookup" || at(0) == "search"
	case "printenv":
		return slices.ContainsFunc(pos, func(a string) bool { return slices.Contains(tokenEnv, a) })
	case "pocketd", "anywhere":
		return at(0) == "git-credential"
	}
	return strings.HasPrefix(name, "git-credential-") && slices.Contains(pos, "get")
}

// tokenFileRule denies a file tool a path that is or holds a GitHub token.
func tokenFileRule(_ Session, c Call) string {
	recursive, ok := fileTools[c.Tool]
	if !ok {
		return ""
	}
	var in struct {
		FilePath     string `json:"file_path"`
		NotebookPath string `json:"notebook_path"`
		Path         string `json:"path"`
		Pattern      string `json:"pattern"`
	}
	json.Unmarshal(c.Input, &in)
	paths := []string{in.FilePath, in.NotebookPath, in.Path}
	if recursive && in.Path == "" {
		paths = append(paths, c.Cwd)
	}
	if c.Tool == "Glob" {
		paths = append(paths, globRoot(in.Pattern))
	}
	for _, p := range paths {
		if p != "" && !filepath.IsAbs(p) && !strings.HasPrefix(p, "~") {
			base := c.Cwd
			if in.Path != "" && p != in.Path {
				base = in.Path
			}
			p = filepath.Join(base, p)
		}
		if namesToken(p, recursive) {
			return denyTokenRead
		}
	}
	return ""
}

// globRoot is the folder a glob pattern searches from: its segments before the first wildcard.
func globRoot(pattern string) string {
	segs := strings.Split(pattern, "/")
	for i, s := range segs {
		if strings.ContainsAny(s, "*?[{") {
			if i == 0 {
				return ""
			}
			return strings.Join(segs[:i], "/")
		}
	}
	return pattern
}
