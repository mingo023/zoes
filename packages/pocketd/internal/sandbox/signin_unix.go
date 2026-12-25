//go:build unix

package sandbox

import (
	"context"
	"errors"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"time"

	"github.com/creack/pty"

	"pocketd/internal/proc"
)

// openScript stands in for the browser: claude hands it the whole address, and prints only a short one that wants a code
// pasted back.
const openScript = "#!/bin/sh\nprintf '%s' \"$1\" > \"$ZOES_SIGNIN_URL.tmp\" && mv \"$ZOES_SIGNIN_URL.tmp\" \"$ZOES_SIGNIN_URL\"\n"

func claudeSignIn(ctx context.Context, env []string, dir string, found func(Prompt)) (string, error) {
	exe, err := lookPath(env, "claude", "Install Claude Code on this machine first")
	if err != nil {
		return "", err
	}
	open, link := filepath.Join(dir, "open"), filepath.Join(dir, "url")
	if err := os.WriteFile(open, []byte(openScript), 0o700); err != nil {
		return "", err
	}
	cmd := exec.Command(exe, "setup-token")
	cmd.Dir = dir
	cmd.Env = append(without(env, "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN", "CLAUDE_CONFIG_DIR", "BROWSER", "TERM"),
		"CLAUDE_CONFIG_DIR="+filepath.Join(dir, "claude"), "BROWSER="+open, "ZOES_SIGNIN_URL="+link, "TERM=xterm-256color")
	// Wide enough that the token stays on one line.
	f, err := pty.StartWithSize(cmd, &pty.Winsize{Cols: 1000, Rows: 50})
	if err != nil {
		return "", err
	}
	go cmd.Wait()
	defer func() {
		proc.EndSession(cmd.Process.Pid, time.Second)
		f.Close()
	}()
	token := make(chan string, 1)
	go func() {
		defer close(token)
		out := &watched{see: func(out []byte) {
			if m := claudeToken.FindSubmatch(out); m != nil {
				select {
				case token <- string(m[1]):
				default:
				}
			}
		}}
		io.Copy(out, f)
	}()
	poll := time.NewTicker(100 * time.Millisecond)
	defer poll.Stop()
	asked := false
	for {
		select {
		case <-ctx.Done():
			return "", ctx.Err()
		case t, ok := <-token:
			if !ok {
				return "", errors.New("Claude sign-in ended before it finished")
			}
			return t, nil
		case <-poll.C:
			if url, err := os.ReadFile(link); err == nil && !asked {
				asked = true
				found(Prompt{URL: string(url)})
			}
		}
	}
}
