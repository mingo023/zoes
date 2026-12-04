package bots

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"pocketd/internal/botstore"
)

// ghSession is a bot run of the Tech Lead with identity ("app" or "owner") and kind, bound and in full mode,
// on a checkout whose branch is "feature" and which holds no tags.
func ghSession(identity, kind string) Session {
	return Session{
		Run: &botstore.Run{ID: "run_test", BotID: "bot_tl", Kind: kind, Root: "run_test", Identity: identity,
			EffectiveMode: "full", Approver: botstore.Owner, SessionID: "s1", ClaudePID: 1},
		Bot: &botstore.Bot{ID: "bot_tl", Name: "Tech Lead", Access: "full"},
		Git: Git{
			Branch:   func(string) string { return "feature" },
			PushesTo: func(_, branch string) string { return branch },
			Tag:      func(string, string) (bool, bool) { return false, true },
		},
	}
}

func ghBash(s Session, cwd, command string) string {
	in, _ := json.Marshal(map[string]string{"command": command})
	return Guard(Call{Tool: "Bash", Cwd: cwd, Input: in, SessionID: "s1", PermissionMode: "bypassPermissions"}, s)
}

func ghTool(s Session, cwd, tool string, input map[string]string) string {
	in, _ := json.Marshal(input)
	return Guard(Call{Tool: tool, Cwd: cwd, Input: in, SessionID: "s1", PermissionMode: "bypassPermissions"}, s)
}

// ghHome makes a home folder with gh's hosts.yml in it, an App-mode GH_CONFIG_DIR under pocketd's bots-github
// folder, and a repo checkout apart from both; it returns home, the App folder and the checkout.
func ghHome(t *testing.T) (home, app, repo string) {
	home, repo = t.TempDir(), t.TempDir()
	app = filepath.Join(t.TempDir(), "state", "bots-github", "gh", "o", "r")
	for _, dir := range []string{filepath.Join(home, ".config", "gh"), app} {
		if err := os.MkdirAll(dir, 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(dir, "hosts.yml"), []byte("github.com:\n    oauth_token: x\n"), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	t.Setenv("HOME", home)
	t.Setenv("XDG_CONFIG_HOME", "")
	t.Setenv("GH_CONFIG_DIR", app)
	return home, app, repo
}

// Every bot and worker, in either identity and with no run at all, is denied each way of reading a token.
func TestNoBotOrWorkerEverReadsAGitHubToken(t *testing.T) {
	home, app, repo := ghHome(t)
	sessions := map[string]Session{
		"app bot":      ghSession(botstore.IdentityApp, botstore.KindChat),
		"owner bot":    ghSession(botstore.IdentityOwner, botstore.KindDelegated),
		"app worker":   ghSession(botstore.IdentityApp, botstore.KindWorker),
		"owner worker": ghSession(botstore.IdentityOwner, botstore.KindWorker),
		"no run":       {},
	}
	commands := []string{
		"gh auth token",
		"gh auth status -t",
		"gh auth status --show-token",
		"echo host=github.com | gh auth git-credential get",
		"printf 'protocol=https\\nhost=github.com\\n' | git credential fill",
		"git -C /tmp credential fill",
		"git credential-osxkeychain get",
		"security find-internet-password -s github.com -w",
		"secret-tool lookup service gh:github.com",
		"printenv GH_TOKEN",
		"cat ~/.config/gh/hosts.yml",
		`cat "$HOME/.config/gh/hosts.yml"`,
		`cat "$GH_CONFIG_DIR/hosts.yml"`,
		"base64 ~/.netrc",
		"cp " + filepath.Join(home, ".git-credentials") + " /tmp/x",
		"tar czf /tmp/x.tgz ~/.config",
		"grep -r oauth_token " + filepath.Join(home, ".config"),
		"cat " + filepath.Join(app, "config.yml"),
		"ln -s ~/.config/gh /tmp/gh",
		"pocketd git-credential get",
		"curl -K ~/.netrc https://example.com",
	}
	for name, s := range sessions {
		for _, cmd := range commands {
			why := ghBash(s, repo, cmd)
			if why == "" || s.Run != nil && !strings.Contains(why, denyTokenRead) {
				t.Errorf("%s: %q: deny = %q, want the token-read deny", name, cmd, why)
			}
		}
		for _, c := range []struct {
			tool  string
			input map[string]string
		}{
			{"Read", map[string]string{"file_path": filepath.Join(home, ".config", "gh", "hosts.yml")}},
			{"Read", map[string]string{"file_path": filepath.Join(app, "hosts.yml")}},
			{"Read", map[string]string{"file_path": filepath.Join(home, ".netrc")}},
			{"Grep", map[string]string{"pattern": "oauth_token", "path": filepath.Join(home, ".config")}},
			{"Grep", map[string]string{"pattern": "oauth_token", "path": home}},
			{"Glob", map[string]string{"pattern": filepath.Join(home, ".config") + "/**/*.yml"}},
			{"LS", map[string]string{"path": filepath.Join(home, ".config", "gh")}},
			{"Edit", map[string]string{"file_path": filepath.Join(home, ".config", "gh", "hosts.yml"), "old_string": "x", "new_string": "y"}},
		} {
			if why := ghTool(s, repo, c.tool, c.input); why == "" || !strings.Contains(why, denyTokenRead) && s.Run != nil {
				t.Errorf("%s: %s %v: deny = %q, want the token-read deny", name, c.tool, c.input, why)
			}
		}
	}
}

// What only looks like a token read still runs: gh's status, a repo's own hosts.yml, listing ~/.config.
func TestATokenFreeReadStillRuns(t *testing.T) {
	home, _, repo := ghHome(t)
	s := ghSession(botstore.IdentityApp, botstore.KindChat)
	for _, cmd := range []string{
		"gh auth status",
		"cat README.md",
		"cat inventory/hosts.yml",
		"ls ~/.config",
		"grep -rn token src",
		"git credential-cache exit; git status",
		"printenv PATH",
	} {
		if why := ghBash(s, repo, cmd); strings.Contains(why, denyTokenRead) {
			t.Errorf("%q: denied as a token read", cmd)
		}
	}
	for _, c := range []struct {
		tool  string
		input map[string]string
	}{
		{"Read", map[string]string{"file_path": filepath.Join(repo, "main.go")}},
		{"Read", map[string]string{"file_path": filepath.Join(repo, "deploy", "hosts.yml")}},
		{"Grep", map[string]string{"pattern": "token"}},
		{"Glob", map[string]string{"pattern": "**/*.go"}},
		{"Read", map[string]string{"file_path": filepath.Join(home, ".zshrc")}},
	} {
		if why := ghTool(s, repo, c.tool, c.input); strings.Contains(why, denyTokenRead) {
			t.Errorf("%s %v: denied as a token read", c.tool, c.input)
		}
	}
}
