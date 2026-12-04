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

// ownDeny is whether why is one of the own-login rules' denies.
func ownDeny(why string) bool {
	return strings.Contains(why, denyOwnApprove) || strings.Contains(why, "This bot acts on GitHub as the owner")
}

// An own-login bot is denied approving, branch protection, environments, deployments, secrets and every GitHub
// write the guard cannot read, whichever client it uses.
func TestAnOwnLoginBotNeverApprovesOrChangesWhatGuardsGitHub(t *testing.T) {
	s := ghSession(botstore.IdentityOwner, botstore.KindChat)
	repo := t.TempDir()
	merge := filepath.Join(t.TempDir(), "merge.graphql")
	if err := os.WriteFile(merge, []byte(`mutation { mergePullRequest(input: {pullRequestId: "x"}) { clientMutationId } }`), 0o600); err != nil {
		t.Fatal(err)
	}
	for cmd, want := range map[string]string{
		"gh pr review 1 --approve":                                                                                                      denyOwnApprove,
		"gh pr review 1 -a -b ok":                                                                                                       denyOwnApprove,
		"gh api repos/o/r/pulls/1/reviews -f event=APPROVE":                                                                             denyOwnApprove,
		"gh api -X PUT repos/o/r/branches/main/protection --input p.json":                                                               denyOwnWrite,
		"gh api -X POST repos/o/r/actions/runs/1/pending_deployments -f state=approved":                                                 denyOwnWrite,
		"gh api --method=DELETE repos/o/r":                                                                                              denyOwnWrite,
		"gh api -XPATCH repos/{owner}/{repo} -f private=false":                                                                          denyOwnWrite,
		"gh api repos/o/r/git/refs -f ref=refs/tags/v1 -f sha=abc":                                                                      denyOwnWrite,
		"gh api user/keys -f key=k":                                                                                                     denyOwnWrite,
		"gh api -X DELETE repos/o/r/git/refs/heads/main":                                                                                "",
		`gh api -X "$M" repos/o/r/pulls`:                                                                                                denyOwnUnread,
		"gh api -X POST repos/o/r/pulls/1/reviews --input review.json":                                                                  denyOwnUnread,
		`curl -X POST https://api.github.com/repos/o/r/deployments -d '{"ref":"main"}'`:                                                 denyOwnWrite,
		"curl -sSX POST -H 'Authorization: token t' https://api.github.com/repos/o/r/statuses/abc":                                      denyOwnWrite,
		`curl -d '{"state":"approved"}' https://api.github.com/repos/o/r/actions/runs/1/pending_deployments`:                            denyOwnWrite,
		`curl -X POST "$API/repos/o/r/hooks"`:                                                                                           denyOwnUnread,
		"wget --post-data=x https://api.github.com/repos/o/r/hooks":                                                                     denyOwnWrite,
		"http POST api.github.com/repos/o/r/collaborators/eve":                                                                          denyOwnWrite,
		"xh api.github.com/repos/o/r/keys title=k key=@id.pub":                                                                          denyOwnWrite,
		`gh api graphql -f query='mutation { addPullRequestReview(input: {pullRequestId: "x", event: APPROVE}) { clientMutationId } }'`: denyOwnWrite,
		`gh api graphql -f query='mutation M { c: addComment(input: {subjectId: "x", body: "}"}) { clientMutationId } enablePullRequestAutoMerge(input: {pullRequestId: "x"}) { clientMutationId } }'`: denyOwnWrite,
		"gh api graphql -F query=@" + merge:  denyOwnWrite,
		"gh api graphql -F query=@q.graphql": denyOwnUnread,
		"gh api graphql --input q.json":      denyOwnUnread,
		"gh secret set X":                    denyOwnWrite,
		"gh -R o/r secret list":              denyOwnWrite,
		"gh variable set X --body y":         denyOwnWrite,
		"gh ruleset list":                    denyOwnWrite,
		"gh extension install x/y":           denyOwnWrite,
		"gh repo edit --visibility public":   denyOwnWrite,
		"gh repo delete o/r --yes":           denyOwnWrite,
		"gh auth logout":                     denyOwnWrite,
		"gh ssh-key add k.pub":               denyOwnWrite,
	} {
		why := ghBash(s, repo, cmd)
		if why == "" || want != "" && !strings.Contains(why, want) {
			t.Errorf("%q: deny = %q, want %q", cmd, why, want)
		}
	}
}

// An own-login bot still pushes its branch and works on pull requests and issues, by gh, gh api or curl.
func TestAnOwnLoginBotStillPushesBranchesAndWorksOnPullRequestsAndIssues(t *testing.T) {
	s := ghSession(botstore.IdentityOwner, botstore.KindChat)
	repo := t.TempDir()
	for _, cmd := range []string{
		"gh pr create --fill",
		"git push origin feature",
		"gh pr comment 1 -b hi",
		"gh pr review 1 --comment -b 'looks fine'",
		"gh pr review 1 -r -b 'needs a test'",
		"gh issue create -t bug -b x",
		"gh api repos/o/r/pulls",
		"gh api -X POST repos/o/r/issues/1/comments -f body=hi",
		"gh api repos/o/r/pulls -f title=t -f head=feature -f base=main",
		"gh api -X PATCH repos/o/r/git/refs/heads/feature -f sha=abc -F force=true",
		"gh api repos/o/r/git/refs -f ref=refs/heads/fix -f sha=abc",
		"gh api -X POST repos/o/r/pulls/1/reviews -f event=COMMENT -f body=ok",
		"gh api -X POST repos/o/r/issues/1/labels -f 'labels[]=bug'",
		"gh api graphql -f query='query { viewer { login } }'",
		`gh api graphql -f query='mutation { c: addComment(input: {subjectId: "x", body: "# not a comment }"}) { clientMutationId } }'`,
		"curl https://api.github.com/repos/o/r/pulls",
		"curl -sS -X POST -d x https://example.com/hook",
		"curl -I https://github.com",
		"http api.github.com/repos/o/r/pulls state==open",
		"http POST :3000/api name=x",
		"wget https://github.com/o/r/archive/main.zip",
	} {
		if why := ghBash(s, repo, cmd); ownDeny(why) {
			t.Errorf("%q: denied by the own-login rules: %q", cmd, why)
		}
	}
}

// A run with no record is held to the own-login rules (or denied sooner by B's fail-closed check).
func TestARunWithNoRecordIsHeldToTheOwnLoginRules(t *testing.T) {
	repo := t.TempDir()
	for _, cmd := range []string{
		"gh pr review 1 --approve",
		"gh api -X PUT repos/o/r/branches/main/protection",
		"curl -X POST https://api.github.com/repos/o/r/deployments",
	} {
		if why := ghBash(Session{}, repo, cmd); why == "" {
			t.Errorf("%q: allowed with no run", cmd)
		}
	}
}

// A bot on the bots' App is not held to the own-login rules: the App's own permissions bound it.
func TestAnAppBotIsNotHeldToTheOwnLoginRules(t *testing.T) {
	s := ghSession(botstore.IdentityApp, botstore.KindChat)
	repo := t.TempDir()
	for _, cmd := range []string{
		"gh pr review 1 --approve",
		"gh api -X PUT repos/o/r/branches/main/protection",
		"curl -X POST https://api.github.com/repos/o/r/deployments",
		"gh secret list",
	} {
		if why := ghBash(s, repo, cmd); ownDeny(why) {
			t.Errorf("%q: an App bot denied by the own-login rules: %q", cmd, why)
		}
	}
}

// mutationFields reads every top-level field of every mutation, past aliases, strings, comments and arguments,
// and reports a query it can't read.
func TestMutationFieldsReadsEveryTopLevelMutationField(t *testing.T) {
	for q, want := range map[string]string{
		`mutation { addComment(input: {body: "{"}) { id } }`:                                                                        "addComment",
		`mutation M($id: ID!) { c: addComment(input: {subjectId: $id}) { id } r: addReaction(input: {}) { reaction { content } } }`: "addComment addReaction",
		`query Q { viewer { login } } mutation { mergePullRequest(input: {}) { clientMutationId } }`:                                "mergePullRequest",
		"mutation { # deleteRef(x) {\n addLabelsToLabelable(input: {}) { clientMutationId } }":                                      "addLabelsToLabelable",
		`mutation { addComment(input: {body: """ ) } { """}) { id } }`:                                                              "addComment",
		`{ viewer { login } }`: "",
	} {
		got, ok := mutationFields(q)
		if !ok || strings.Join(got, " ") != want {
			t.Errorf("%q: fields = %v, %v; want %q", q, got, ok, want)
		}
	}
	for _, q := range []string{
		`mutation { addComment(input: {}) { id }`,
		`mutation { addComment(input: {body: "x}) { id } }`,
		`mutation { a) }`,
		`mutation { }`,
	} {
		if got, ok := mutationFields(q); ok {
			t.Errorf("%q: read as %v, want unreadable", q, got)
		}
	}
}

// A command whose name the guard can't read may be any command, so it is still denied a token read; what reads
// no token runs.
func TestACommandWhoseNameCantBeReadStillReadsNoToken(t *testing.T) {
	home, _, repo := ghHome(t)
	s := ghSession(botstore.IdentityApp, botstore.KindChat)
	for _, cmd := range []string{
		"$GH auth token",
		`"$(command -v gh)" auth status --show-token`,
		"${GIT:-git} credential fill",
		"$SEC find-internet-password -s github.com -w",
		"$P GH_TOKEN",
		"$CAT ~/.netrc",
		`$READ "$GH_CONFIG_DIR/hosts.yml"`,
		"$X -r oauth_token " + home,
	} {
		if why := ghBash(s, repo, cmd); !strings.Contains(why, denyTokenRead) {
			t.Errorf("%q: deny = %q, want the token-read deny", cmd, why)
		}
	}
	for _, cmd := range []string{"$EDITOR README.md", "$KUBECTL get pods", "$PKG search token", "xargs"} {
		if why := ghBash(s, repo, cmd); strings.Contains(why, denyTokenRead) {
			t.Errorf("%q: denied as a token read", cmd)
		}
	}
}

// An own-login run cannot hide curl or gh behind a variable: the guard can't tell where a command it can't read
// writes on GitHub, so it is denied and told to write the name out. What it can read still runs.
func TestAnOwnLoginRunCannotHideCurlOrGhBehindAVariable(t *testing.T) {
	s := ghSession(botstore.IdentityOwner, botstore.KindChat)
	repo := t.TempDir()
	for _, cmd := range []string{
		"$CURL -X POST https://api.github.com/repos/o/r/merges",
		"$GH pr merge 1",
		"${GH:-gh} api -X PUT repos/o/r/pulls/1/merge",
		`"$(command -v curl)" -X DELETE https://api.github.com/repos/o/r`,
		"$EDITOR README.md",
	} {
		if why := ghBash(s, repo, cmd); !strings.Contains(why, denyOwnUnreadName) {
			t.Errorf("%q: deny = %q, want the unreadable-name deny", cmd, why)
		}
	}
	for _, cmd := range []string{"gh pr view 1", "curl https://api.github.com/repos/o/r", "ls -la"} {
		if why := ghBash(s, repo, cmd); why != "" {
			t.Errorf("%q: denied: %q", cmd, why)
		}
	}
}

// An app-mode run with an unreadable command name is judged as before: the App's own permissions bound its
// GitHub writes, so only the other rules (a token read, a risky word) may deny it.
func TestAnAppModeRunWithAnUnreadableCommandNameIsJudgedAsBefore(t *testing.T) {
	s := ghSession(botstore.IdentityApp, botstore.KindChat)
	repo := t.TempDir()
	for _, cmd := range []string{"$EDITOR README.md", "$KUBECTL get pods", "$CURL https://api.github.com/repos/o/r"} {
		if why := ghBash(s, repo, cmd); why != "" {
			t.Errorf("%q: denied: %q", cmd, why)
		}
	}
	for _, cmd := range []string{"$CURL -X POST https://api.github.com/repos/o/r/merges", "$GH pr merge 1"} {
		if why := ghBash(s, repo, cmd); strings.Contains(why, denyOwnUnreadName) {
			t.Errorf("%q: an App bot denied by the own-login rules: %q", cmd, why)
		}
	}
}

// The deploy skill reads the run's GitHub identity, and in own-login mode gates production only by a second
// login as required reviewer with self-review prevented and admin bypass off, else records the owner's
// acceptance in NOTES.md. It speaks of the owner, never of a client.
func TestTheDeploySkillGatesProductionByTheBotsGitHubIdentity(t *testing.T) {
	b, err := os.ReadFile(filepath.Join("plugin", "skills", "deploy", "SKILL.md"))
	if err != nil {
		t.Fatal(err)
	}
	skill := string(b)
	for _, want := range []string{"ANYWHERE_BOTS_GITHUB_IDENTITY", "prevent_self_review", "can_admins_bypass",
		"NOTES.md", "gh api user --jq .login", "triggering_actor"} {
		if !strings.Contains(skill, want) {
			t.Errorf("the deploy skill never says %q", want)
		}
	}
	if strings.Contains(strings.ToLower(skill), "client") {
		t.Error("the deploy skill still speaks of a client, not the owner")
	}
}
