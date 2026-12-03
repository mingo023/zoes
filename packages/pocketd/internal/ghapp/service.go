package ghapp

import (
	"context"
	"crypto/rsa"
	"errors"
	"log"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"sync"
	"time"

	"pocketd/internal/atomicfile"
)

// Mode is the env var that tells a Bot whom it acts as on GitHub: "app" for the App, "user" for the
// user's own login.
const Mode = "ANYWHERE_BOTS_GITHUB"

// Env is what a Bot's shell changes in its environment before claude starts: Unset first, then Set.
type Env struct{ Unset, Set []string }

// UserEnv leaves a Bot on the user's own GitHub login, and says so.
func UserEnv() Env { return Env{Set: []string{Mode + "=user"}} }

// tokenVars are the env vars gh and other tools take a token from before gh's config.
var tokenVars = []string{"GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN", "GITHUB_ENTERPRISE_TOKEN"}

// AppEnv runs git and gh as bot: git asks helper for its credentials for github.com and only it, with
// the repository's path so the token is the repository's installation's, even for an ssh remote, which
// it rewrites to https; it commits as the bot user; gh reads the token from ghConfig.
func AppEnv(helper, ghConfig string, bot Bot) Env {
	git := [][2]string{
		// An empty helper first drops every helper the user's git config set, such as the Keychain's.
		{"credential.https://github.com.helper", ""},
		{"credential.https://github.com.helper", helper},
		{"credential.https://github.com.useHttpPath", "true"},
		{"url.https://github.com/.insteadOf", "git@github.com:"},
		{"url.https://github.com/.insteadOf", "ssh://git@github.com/"},
	}
	set := []string{Mode + "=app", "GIT_CONFIG_COUNT=" + strconv.Itoa(len(git))}
	for i, kv := range git {
		n := strconv.Itoa(i)
		set = append(set, "GIT_CONFIG_KEY_"+n+"="+kv[0], "GIT_CONFIG_VALUE_"+n+"="+kv[1])
	}
	set = append(set, "GIT_AUTHOR_NAME="+bot.Login(), "GIT_AUTHOR_EMAIL="+bot.Email(),
		"GIT_COMMITTER_NAME="+bot.Login(), "GIT_COMMITTER_EMAIL="+bot.Email(), "GH_CONFIG_DIR="+ghConfig)
	return Env{Unset: tokenVars, Set: set}
}

var remote = regexp.MustCompile(`^(?:https://(?:[^@/]+@)?github\.com/|git@github\.com:|ssh://git@github\.com/)([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+?)(?:\.git)?/?$`)

// Repo is "owner/name" of a github.com remote URL.
func Repo(url string) (string, bool) {
	m := remote.FindStringSubmatch(strings.TrimSpace(url))
	if m == nil {
		return "", false
	}
	return m[1] + "/" + m[2], true
}

// Service hands Bot sessions the App's identity on GitHub, when the user set one up and installed it on the
// session's repository. Each installation gets a gh config folder, whose hosts.yml Refresh keeps current.
type Service struct {
	// Dir holds one gh config folder per installation.
	Dir string
	// Helper is git's credential helper: pocketd's git-credential.
	Helper string
	// AppID is the App the user set up; "" is none.
	AppID   func() string
	LoadKey func() (*rsa.PrivateKey, error)
	// Remote is the URL of cwd's origin.
	Remote func(cwd string) (string, error)
	API    string
	HTTP   *http.Client
	Now    func() time.Time

	mu      sync.Mutex
	client  *Client
	written map[int64]string
}

// current is the client of the App set up now; nil for none. Another App starts from nothing.
func (s *Service) current() *Client {
	id := s.AppID()
	s.mu.Lock()
	defer s.mu.Unlock()
	if id == "" {
		s.client, s.written = nil, nil
		return nil
	}
	if s.client == nil || s.client.AppID != id {
		s.client = &Client{API: s.API, AppID: id, Key: s.LoadKey, HTTP: s.HTTP, Now: s.Now}
		s.written = map[int64]string{}
	}
	return s.client
}

// Env is how a Bot in cwd acts on GitHub: as the App when it is set up and installed on cwd's repository,
// else as the user, which never fails a launch.
func (s *Service) Env(ctx context.Context, cwd string) Env {
	c := s.current()
	if c == nil {
		return UserEnv()
	}
	url, err := s.Remote(cwd)
	if err != nil {
		return UserEnv()
	}
	repo, ok := Repo(url)
	if !ok {
		return UserEnv()
	}
	inst, err := c.Installation(ctx, repo)
	if err != nil {
		if !errors.Is(err, ErrNotInstalled) {
			log.Printf("bots: GitHub App for %s: %v", repo, err)
		}
		return UserEnv()
	}
	dir, err := s.write(ctx, c, inst)
	if err != nil {
		log.Printf("bots: GitHub App for %s: %v", repo, err)
		return UserEnv()
	}
	bot, _ := c.Bot(ctx)
	return AppEnv(s.Helper, dir, bot)
}

// Token is a token for repo ("owner/name") that git's credential helper hands git.
func (s *Service) Token(ctx context.Context, repo string) (string, error) {
	c := s.current()
	if c == nil {
		return "", errors.New("no GitHub App is set up for bots")
	}
	inst, err := c.Installation(ctx, repo)
	if err != nil {
		return "", err
	}
	t, err := c.Token(ctx, inst)
	return t.Value, err
}

// write puts installation's current token in its gh config folder's hosts.yml, when it isn't there
// already, and returns the folder.
func (s *Service) write(ctx context.Context, c *Client, inst int64) (string, error) {
	t, err := c.Token(ctx, inst)
	if err != nil {
		return "", err
	}
	bot, err := c.Bot(ctx)
	if err != nil {
		return "", err
	}
	dir := filepath.Join(s.Dir, strconv.FormatInt(inst, 10))
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.client != c {
		return "", errors.New("the GitHub App changed")
	}
	if s.written[inst] == t.Value {
		return dir, nil
	}
	if err := WriteConfig(dir, t.Value, bot.Login()); err != nil {
		return "", err
	}
	s.written[inst] = t.Value
	return dir, nil
}

// Refresh rewrites each gh config folder handed out whose token is due for replacing.
func (s *Service) Refresh(ctx context.Context) {
	c := s.current()
	if c == nil {
		return
	}
	s.mu.Lock()
	var insts []int64
	for inst := range s.written {
		insts = append(insts, inst)
	}
	s.mu.Unlock()
	for _, inst := range insts {
		if _, err := s.write(ctx, c, inst); err != nil {
			log.Printf("bots: GitHub App installation %d: %v", inst, err)
		}
	}
}

// Run calls Refresh every minute while running says a Bot session runs, until ctx ends. A token is replaced
// refreshBefore its expiry, so gh never reads one with less than four minutes left.
func (s *Service) Run(ctx context.Context, running func() bool) {
	tick := time.NewTicker(time.Minute)
	defer tick.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-tick.C:
			if running() {
				s.Refresh(ctx)
			}
		}
	}
}

// WriteConfig makes dir a gh config folder signed in to github.com as user with token, in the layout gh
// has read since 2.40 so it migrates nothing, readable only by the user.
func WriteConfig(dir, token, user string) error {
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return err
	}
	if err := atomicfile.Write(filepath.Join(dir, "config.yml"), []byte("version: \"1\"\ngit_protocol: https\n"), 0o600); err != nil {
		return err
	}
	hosts := "github.com:\n" +
		"    users:\n" +
		"        " + yamlString(user) + ":\n" +
		"            oauth_token: " + yamlString(token) + "\n" +
		"    git_protocol: https\n" +
		"    oauth_token: " + yamlString(token) + "\n" +
		"    user: " + yamlString(user) + "\n"
	return atomicfile.Write(filepath.Join(dir, "hosts.yml"), []byte(hosts), 0o600)
}

// yamlString quotes s for YAML: a bot login holds brackets.
func yamlString(s string) string { return strconv.Quote(s) }
