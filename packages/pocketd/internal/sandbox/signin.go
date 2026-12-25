package sandbox

import (
	"bytes"
	"context"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"sync"
	"time"

	"pocketd/internal/envdir"
)

const (
	// signInWithin is how long the user has in the browser, and linkWithin how long the CLI has to say where to go.
	signInWithin = 15 * time.Minute
	linkWithin   = 30 * time.Second
)

var (
	claudeToken = regexp.MustCompile(`(sk-ant-oat01-[A-Za-z0-9_-]+)[^A-Za-z0-9_-]`)
	githubCode  = regexp.MustCompile(`one-time code: ([A-Z0-9-]+)`)
	githubLink  = regexp.MustCompile(`https://\S+/login/device`)
)

// Prompt is where the user finishes a sign-in, and for GitHub the code to type there.
type Prompt struct{ URL, Code string }

type signin struct{ cancel context.CancelFunc }

// SignIn runs provider's own sign-in on this machine, apart from the login the user has here, and answers with where to
// finish it. done runs once the token is saved or the sign-in ends without one, and not when it was cancelled.
func (s *Service) SignIn(ctx context.Context, provider string, done func(error)) (Prompt, error) {
	run, cancel := context.WithTimeout(context.Background(), signInWithin)
	cur := &signin{cancel}
	s.mu.Lock()
	if s.signin != nil {
		s.signin.cancel()
	}
	s.signin = cur
	s.mu.Unlock()
	end := func() {
		cancel()
		s.mu.Lock()
		if s.signin == cur {
			s.signin = nil
		}
		s.mu.Unlock()
	}
	dir, err := os.MkdirTemp("", "zoes-signin-")
	if err != nil {
		end()
		return Prompt{}, err
	}
	begin, column := claudeSignIn, "claude_token = ?"
	if provider == "github" {
		begin, column = githubSignIn, "github_token = ?"
	}
	found := make(chan Prompt, 1)
	ended := make(chan error, 1)
	go func() {
		token, err := begin(run, s.Env(), dir, func(p Prompt) { found <- p })
		os.RemoveAll(dir)
		cancelled := errors.Is(run.Err(), context.Canceled)
		if errors.Is(run.Err(), context.DeadlineExceeded) {
			err = errors.New("Sign-in timed out")
		}
		end()
		if err == nil && !cancelled {
			err = s.Store.set(column, token)
		}
		ended <- err
	}()
	select {
	case p := <-found:
		go func() {
			if err := <-ended; !errors.Is(err, context.Canceled) {
				done(err)
			}
		}()
		return p, nil
	case err := <-ended:
		if err == nil {
			err = errors.New("The sign-in ended before it gave a link")
		}
		return Prompt{}, err
	case <-time.After(linkWithin):
		cancel()
		return Prompt{}, errors.New("The sign-in gave no link")
	case <-ctx.Done():
		cancel()
		return Prompt{}, ctx.Err()
	}
}

func (s *Service) CancelSignIn() {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.signin != nil {
		s.signin.cancel()
	}
}

// lookPath finds name on env's PATH, which a pocketd started at login doesn't have as its own.
func lookPath(env []string, name, missing string) (string, error) {
	for _, dir := range filepath.SplitList(envdir.Value(env, "PATH")) {
		if exe, err := exec.LookPath(filepath.Join(dir, name)); err == nil {
			return exe, nil
		}
	}
	return "", errors.New(missing)
}

func without(env []string, names ...string) []string {
	return slices.DeleteFunc(slices.Clone(env), func(kv string) bool {
		name, _, _ := strings.Cut(kv, "=")
		return slices.Contains(names, name)
	})
}

func githubSignIn(ctx context.Context, env []string, dir string, found func(Prompt)) (string, error) {
	exe, err := lookPath(env, "gh", "Install the GitHub CLI (gh) on this machine first")
	if err != nil {
		return "", err
	}
	// gh refuses to sign in while a token is in its environment.
	env = append(without(env, "GH_TOKEN", "GITHUB_TOKEN", "GH_CONFIG_DIR"), "GH_CONFIG_DIR="+dir)
	cmd := exec.CommandContext(ctx, exe, "auth", "login", "--hostname", "github.com", "--git-protocol", "https", "--web", "--insecure-storage", "--skip-ssh-key")
	cmd.Env = env
	var once sync.Once
	cmd.Stderr = &watched{see: func(out []byte) {
		code, link := githubCode.FindSubmatch(out), githubLink.Find(out)
		if code != nil && link != nil {
			once.Do(func() { found(Prompt{string(link), string(code[1])}) })
		}
	}}
	cmd.Stdout = cmd.Stderr
	if err := cmd.Run(); err != nil {
		if ctx.Err() != nil {
			return "", ctx.Err()
		}
		return "", errors.New("GitHub sign-in ended before it finished")
	}
	read := exec.CommandContext(ctx, exe, "auth", "token", "--hostname", "github.com")
	read.Env = env
	token, err := read.Output()
	if err != nil {
		return "", errors.New("Couldn't read the GitHub sign-in")
	}
	return strings.TrimSpace(string(token)), nil
}

// watched shows see everything written so far, at each write.
type watched struct {
	buf bytes.Buffer
	see func([]byte)
}

func (w *watched) Write(b []byte) (int, error) {
	w.buf.Write(b)
	w.see(w.buf.Bytes())
	return len(b), nil
}
