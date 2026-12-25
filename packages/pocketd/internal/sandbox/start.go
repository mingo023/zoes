package sandbox

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"time"

	"pocketd/internal/hosts"
	"pocketd/internal/instabox"
	"pocketd/internal/move"
	"pocketd/internal/proto"
)

const (
	// upWithin bounds a new sandbox's start and its install.
	upWithin = 15 * time.Minute
	// stepWithin bounds a step whose connection keeps dropping.
	stepWithin = 30 * time.Minute
)

// signInError is an agent that isn't signed in on the sandbox, which the user does with host.agent_login.
type signInError struct{ provider string }

func (e signInError) Error() string { return "Sign in to " + e.provider + " on this sandbox" }

// start takes the sandbox from the step it is at to a running session, saving each step so a restart goes on from it.
func (s *Service) start(ctx context.Context, id string) {
	began := time.Now()
	for {
		sb, ok := s.Get(id)
		if !ok || sb.State != proto.SandboxStarting {
			return
		}
		// A failed start is paused while it waits for its retry, and Instabox may pause one whose machine here slept.
		if e, _ := s.entry(sb.Host); e.Link.State == hosts.StateAsleep {
			logged("rouse", s.Machines.Rouse(sb.Host))
		}
		err := s.step(ctx, sb)
		if ctx.Err() != nil {
			return
		}
		if err == nil {
			began = time.Now()
			continue
		}
		if hosts.Disconnected(err) && time.Since(began) < stepWithin {
			select {
			case <-ctx.Done():
				return
			case <-time.After(time.Second):
			}
			continue
		}
		code := ""
		if _, ok := errors.AsType[signInError](err); ok {
			code = proto.CodeAgentLogin
		}
		logged("start", s.change(id, func(sb *Sandbox) {
			sb.State, sb.Reason, sb.Code, sb.Used = proto.SandboxFailed, err.Error(), code, time.Now()
			if sb.Step == proto.SandboxLaunching && !hosts.Disconnected(err) {
				sb.Attempt++
			}
		}))
		return
	}
}

// step does the sandbox's current step, whatever of it was done before, and saves the next.
func (s *Service) step(ctx context.Context, sb Sandbox) error {
	switch sb.Step {
	case proto.SandboxCreating:
		return s.create(ctx, sb)
	case proto.SandboxSigningIn:
		if err := s.signIn(ctx, sb); err != nil {
			return err
		}
		return s.change(sb.ID, func(sb *Sandbox) { sb.Step = proto.SandboxCopying })
	case proto.SandboxCopying:
		tree, err := s.copyProject(ctx, sb)
		if err != nil {
			return err
		}
		return s.change(sb.ID, func(sb *Sandbox) { sb.Step, sb.Tree = proto.SandboxLaunching, tree })
	}
	return s.launch(ctx, sb)
}

func (s *Service) create(ctx context.Context, sb Sandbox) error {
	failed := make(chan error, 1)
	host := sb.Host
	if host == "" {
		var err error
		host, err = s.Machines.CreateSandbox(ctx, sb.key(), name(sb.Spec), sb.Size, func(err error) {
			select {
			case failed <- err:
			default:
			}
		})
		if err != nil {
			if instabox.NoneMade(err) {
				logged("create", s.change(sb.ID, func(sb *Sandbox) { sb.Lost = false }))
			} else if !instabox.Refused(err) && !errors.Is(err, hosts.ErrNoSandboxAccount) {
				sb.Lost = true
				if s.change(sb.ID, func(sb *Sandbox) { sb.Lost = true }) == ErrUnknown {
					logged("remove", s.remove(sb))
				}
			}
			return err
		}
		if err := s.change(sb.ID, func(sb *Sandbox) { sb.Host = host }); err != nil {
			// Deleted while Instabox was making it.
			logged("remove", s.Machines.Remove(host, false))
			return err
		}
	} else if err := s.Machines.Rouse(host); err != nil {
		return err
	}
	deadline := time.After(upWithin)
	// A failure from before the rouse still shows until the link tries again.
	for old := sb.Host != ""; ; old = false {
		changed := s.Machines.Changed()
		e, ok := s.entry(host)
		switch {
		case !ok:
			return ErrUnknown
		case e.Link.State == hosts.StateOnline:
			return s.change(sb.ID, func(sb *Sandbox) { sb.Step = proto.SandboxSigningIn })
		case e.Link.State == hosts.StateFailed && !old:
			return errors.New("Couldn't connect to the sandbox")
		}
		select {
		case <-ctx.Done():
			return ctx.Err()
		case err := <-failed:
			return err
		case <-deadline:
			return errors.New("The sandbox didn't start in time")
		case <-changed:
		}
	}
}

// signInScript keeps what its stdin holds, a line each: Claude's token, GitHub's token, and the name and email commits
// carry. %s is pocketd's home on the sandbox.
const signInScript = `umask 077
IFS= read -r claude; IFS= read -r github; IFS= read -r name; IFS= read -r email
if [ -n "$claude" ]; then
  mkdir -p "$HOME/%[1]s" && printf %%s "$claude" > "$HOME/%[1]s/claude.token" || exit 1
  [ -e "$HOME/.claude.json" ] || echo '{"hasCompletedOnboarding":true}' > "$HOME/.claude.json"
fi
if [ -n "$github" ]; then
  mkdir -p "$HOME/.config/gh"
  printf 'github.com:\n    oauth_token: %%s\n    git_protocol: https\n' "$github" > "$HOME/.config/gh/hosts.yml" || exit 1
  printf 'https://x-access-token:%%s@github.com\n' "$github" > "$HOME/.git-credentials" || exit 1
  git config --global credential.helper store || exit 1
fi
[ -z "$name" ] || git config --global user.name "$name"
[ -z "$email" ] || git config --global user.email "$email"`

func (s *Service) signIn(ctx context.Context, sb Sandbox) error {
	a := s.Store.Load()
	here, err := s.Machines.Host(ctx, "")
	if err != nil {
		return err
	}
	lines := []string{a.Claude, a.GitHub, here.GitConfig(sb.Spec.Project, "user.name"), here.GitConfig(sb.Spec.Project, "user.email")}
	return s.Machines.Run(ctx, sb.Host, fmt.Sprintf(signInScript, s.Dir), []byte(strings.Join(lines, "\n")+"\n"))
}

func (s *Service) copyProject(ctx context.Context, sb Sandbox) (string, error) {
	here, err := s.Machines.Host(ctx, "")
	if err != nil {
		return "", err
	}
	there, err := s.Machines.Host(ctx, sb.Host)
	if err != nil {
		return "", err
	}
	// Codex rotates its login, which logs every other copy of it out.
	if sb.Spec.Provider == "codex" && !move.SignedIn(there, "codex", true) {
		return "", signInError{"Codex"}
	}
	n := sb.Spec.Checkout.New
	return move.Seed(here, sb.Spec.Project, there, strings.TrimPrefix(n.Base, "origin/"), n.Branch, sb.ID)
}

func (s *Service) launch(ctx context.Context, sb Sandbox) error {
	spec := sb.Spec
	spec.Project = sb.Tree
	agent, err := s.Machines.Open(ctx, sb.Host, fmt.Sprintf("%s-%d", sb.ID, sb.Attempt), spec)
	if err != nil {
		return err
	}
	return s.change(sb.ID, func(sb *Sandbox) {
		sb.State, sb.Step, sb.Agent, sb.Used = proto.SandboxStarted, "", agent, time.Now()
	})
}

// Check looks at what the sandbox holds that is nowhere else, when it is up; one that is paused keeps what the look
// before the pause found.
func (s *Service) Check(ctx context.Context, id string) (proto.Sandbox, error) {
	sb, ok := s.Get(id)
	if !ok {
		return proto.Sandbox{}, ErrUnknown
	}
	if e, _ := s.entry(sb.Host); e.Link.State == hosts.StateOnline {
		work, err := s.unpushed(ctx, sb.Host)
		if err != nil {
			work = nil
		}
		if err := s.change(id, func(sb *Sandbox) { sb.Work = work }); err != nil {
			return proto.Sandbox{}, err
		}
	}
	if sb, ok = s.Get(id); !ok {
		return proto.Sandbox{}, ErrUnknown
	}
	return wire(&sb), nil
}
