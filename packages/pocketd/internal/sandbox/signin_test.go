//go:build unix

package sandbox

import (
	"context"
	"strings"
	"testing"
	"time"
)

const fakeGh = `#!/bin/sh
[ -z "$GH_TOKEN$GITHUB_TOKEN" ] || exit 9
case "$2" in
login) printf '! First copy your one-time code: AB12-CD34\nOpen this URL to continue in your web browser: https://github.com/login/device\n' >&2
  while [ ! -e "$HOME/approved" ]; do sleep 0.02; done
  echo gho_new > "$GH_CONFIG_DIR/token" ;;
token) cat "$GH_CONFIG_DIR/token" ;;
esac
`

const fakeClaude = `#!/bin/sh
[ -z "$CLAUDE_CODE_OAUTH_TOKEN" ] && [ -n "$CLAUDE_CONFIG_DIR" ] && [ -t 0 ] || exit 9
"$BROWSER" 'https://claude.com/cai/oauth/authorize?redirect_uri=http%3A%2F%2Flocalhost%3A5%2Fcallback'
while [ ! -e "$HOME/approved" ]; do sleep 0.02; done
printf '\033[32msk-ant-oat01-new_Token-1\033[0m\r\n'
sleep 30
`

func TestEachSignInGivesALinkThenKeepsItsToken(t *testing.T) {
	for provider, c := range map[string]struct {
		cli, body, code, host string
		token                 func(Account) string
	}{
		"github": {"gh", fakeGh, "AB12-CD34", "github.com/login/device", func(a Account) string { return a.GitHub }},
		"claude": {"claude", fakeClaude, "", "claude.com/cai/oauth/authorize?redirect_uri=", func(a Account) string { return a.Claude }},
	} {
		t.Run(provider, func(t *testing.T) {
			w, s, _ := setup(t)
			s.Env = func() []string { return append(w.env(w.here)(), "GH_TOKEN=mine", "CLAUDE_CODE_OAUTH_TOKEN=mine") }
			write(t, w.here+"/bin/"+c.cli, c.body, 0o755)
			done := make(chan error, 1)
			p, err := s.SignIn(context.Background(), provider, func(err error) { done <- err })
			if err != nil || !strings.Contains(p.URL, c.host) || p.Code != c.code {
				t.Fatalf("prompt %+v, %v", p, err)
			}
			write(t, w.here+"/approved", "", 0o644)
			select {
			case err := <-done:
				if err != nil {
					t.Fatal(err)
				}
			case <-time.After(10 * time.Second):
				t.Fatal("the sign-in never ended")
			}
			if got := c.token(s.Store.Load()); !strings.HasSuffix(got, "new") && !strings.HasSuffix(got, "new_Token-1") {
				t.Fatalf("kept %q", got)
			}
		})
	}
}

func TestACancelledSignInKeepsTheTokenBefore(t *testing.T) {
	w, s, _ := setup(t)
	write(t, w.here+"/bin/gh", fakeGh, 0o755)
	if _, err := s.SignIn(context.Background(), "github", func(error) { t.Error("a cancelled sign-in reported back") }); err != nil {
		t.Fatal(err)
	}
	s.CancelSignIn()
	eventually(t, "end", func() bool { s.mu.Lock(); defer s.mu.Unlock(); return s.signin == nil })
	time.Sleep(50 * time.Millisecond)
	if got := s.Store.Load().GitHub; got != "gho_x" {
		t.Fatalf("token = %q", got)
	}
}

func TestASignInWithoutItsCLISaysWhatToInstall(t *testing.T) {
	_, s, _ := setup(t)
	s.Env = func() []string { return []string{"PATH=/nowhere"} }
	if _, err := s.SignIn(context.Background(), "claude", func(error) {}); err == nil || !strings.Contains(err.Error(), "Install Claude Code") {
		t.Fatalf("err = %v", err)
	}
}
