package sandbox

import (
	"context"
	"errors"
	"fmt"
	"slices"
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

// start takes the session from the step it is at to running, saving each step so a restart goes on from it.
func (s *Service) start(ctx context.Context, id string) {
	began := time.Now()
	for {
		sb, ok := s.Get(id)
		if !ok || sb.State != proto.SandboxStarting {
			return
		}
		m, ok := s.getMachine(sb.Machine)
		err := error(ErrUnknown)
		if ok {
			// The idle rule pauses it while a failed start waits for its retry, and Instabox does once this computer sleeps.
			if e, _ := s.entry(m.Host); e.Link.State == hosts.StateAsleep {
				logged("rouse", s.Machines.Rouse(m.Host))
			}
			err = s.step(ctx, sb, m)
		}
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
			sb.State, sb.Reason, sb.Code = proto.SandboxFailed, err.Error(), code
			if sb.Step == proto.SandboxLaunching && !hosts.Disconnected(err) {
				sb.Attempt++
			}
		}))
		logged("start", s.used(m.ID))
		return
	}
}

// used notes that the machine was just in use.
func (s *Service) used(id string) error {
	return s.changeMachine(id, func(m *Machine) { m.Used, m.Kept = time.Now(), false })
}

// step does the session's current step, whatever of it was done before, and saves the next.
func (s *Service) step(ctx context.Context, sb Sandbox, m Machine) error {
	switch sb.Step {
	case proto.SandboxCreating:
		if err := s.create(ctx, m.ID); err != nil {
			return err
		}
		return s.change(sb.ID, func(sb *Sandbox) { sb.Step = proto.SandboxSigningIn })
	case proto.SandboxSigningIn:
		if err := s.send(ctx, m); err != nil {
			return err
		}
		return s.change(sb.ID, func(sb *Sandbox) { sb.Step = proto.SandboxCopying })
	case proto.SandboxCopying:
		tree, err := s.copyProject(ctx, sb, m)
		if err != nil {
			return err
		}
		return s.change(sb.ID, func(sb *Sandbox) { sb.Step, sb.Tree = proto.SandboxLaunching, tree })
	}
	return s.launch(ctx, sb, m)
}

// create brings the machine up, making it when it isn't there yet. Sessions that share it take turns.
func (s *Service) create(ctx context.Context, id string) error {
	release, err := s.hold(ctx, id)
	if err != nil {
		return err
	}
	defer release()
	m, ok := s.getMachine(id)
	if !ok {
		return ErrUnknown
	}
	if m.Host != "" {
		return s.up(ctx, m.Host)
	}
	failed := make(chan error, 1)
	host, err := s.Machines.CreateSandbox(ctx, m.ID, m.Name, m.Size, func(err error) {
		select {
		case failed <- err:
		default:
		}
	})
	if err != nil {
		if instabox.NoneMade(err) {
			logged("create", s.changeMachine(id, func(m *Machine) { m.Lost = false }))
		} else if !instabox.Refused(err) && !errors.Is(err, hosts.ErrNoSandboxAccount) {
			m.Lost = true
			if s.changeMachine(id, func(m *Machine) { m.Lost = true }) == ErrUnknown {
				logged("remove", s.remove(m))
			}
		}
		return err
	}
	if err := s.changeMachine(id, func(m *Machine) { m.Host, m.Lost = host, false }); err != nil {
		// With no record of it, nothing would ever delete it.
		logged("remove", s.Machines.Remove(host, false))
		return err
	}
	return s.online(ctx, host, false, failed)
}

// up wakes the host if it is paused, and waits for its link.
func (s *Service) up(ctx context.Context, host string) error {
	if e, _ := s.entry(host); e.Link.State == hosts.StateOnline {
		return nil
	}
	if err := s.Machines.Rouse(host); err != nil {
		return err
	}
	return s.online(ctx, host, true, nil)
}

// online waits for the host's link, or for failed to say why it won't come. stale is a link that may still show a
// failure from before it was asked to try again.
func (s *Service) online(ctx context.Context, host string, stale bool, failed <-chan error) error {
	deadline := time.After(upWithin)
	for ; ; stale = false {
		changed := s.Machines.Changed()
		e, ok := s.entry(host)
		switch {
		case !ok:
			return ErrUnknown
		case e.Link.State == hosts.StateOnline:
			return nil
		case e.Link.State == hosts.StateFailed && !stale:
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

func (s *Service) copyProject(ctx context.Context, sb Sandbox, m Machine) (string, error) {
	here, err := s.Machines.Host(ctx, "")
	if err != nil {
		return "", err
	}
	there, err := s.Machines.Host(ctx, m.Host)
	if err != nil {
		return "", err
	}
	// Codex rotates its login, which logs every other copy of it out.
	if sb.Spec.Provider == "codex" && !move.SignedIn(there, "codex", true) {
		return "", signInError{"Codex"}
	}
	release, err := s.hold(ctx, m.ID+" code")
	if err != nil {
		return "", err
	}
	defer release()
	n := sb.Spec.Checkout.New
	return move.Seed(here, sb.Spec.Project, there, strings.TrimPrefix(n.Base, "origin/"), n.Branch, sb.ID)
}

func (s *Service) launch(ctx context.Context, sb Sandbox, m Machine) error {
	if !m.Ran {
		if err := s.changeMachine(m.ID, func(m *Machine) { m.Ran = true }); err != nil {
			return err
		}
	}
	agent, err := s.open(ctx, sb, m)
	if err != nil {
		return err
	}
	if err := s.change(sb.ID, func(sb *Sandbox) {
		sb.State, sb.Step, sb.Agent, sb.Opened = proto.SandboxStarted, "", agent, time.Now()
	}); err != nil {
		return err
	}
	s.place(ctx, sb.ID, agent)
	return s.used(m.ID)
}

func (s *Service) open(ctx context.Context, sb Sandbox, m Machine) (string, error) {
	spec := sb.Spec
	spec.Project = sb.Tree
	return s.Machines.Open(ctx, m.Host, fmt.Sprintf("%s-%d", sb.ID, sb.Attempt), spec)
}

// teardownSecs bounds a project's teardown script.
const teardownSecs = 120

// leave ends the session and takes its worktree and branch off a machine others are still on.
func (s *Service) leave(ctx context.Context, sb Sandbox) error {
	launching := sb.State == proto.SandboxStarting && sb.Step == proto.SandboxLaunching
	m, ok := s.getMachine(sb.Machine)
	if !ok || m.Host == "" || sb.Agent == "" && !launching {
		return nil
	}
	if err := s.up(ctx, m.Host); err != nil {
		return err
	}
	if launching {
		// The launch may have worked unheard; asked for again, it says which session it made.
		agent, err := s.open(ctx, sb, m)
		if hosts.Disconnected(err) {
			return err
		} else if err != nil {
			return nil
		}
		sb.Agent = agent
	}
	if at := s.place(ctx, sb.ID, sb.Agent); at != "" {
		sb.Place = at
	}
	if err := s.Machines.Close(ctx, sb.Agent); err != nil {
		return err
	}
	if sb.Place == "" {
		return nil
	}
	if shared, err := s.shared(ctx, sb, m.Host); err != nil || shared {
		return err
	}
	d := hosts.Deletion{DeleteBranch: true, Force: true, Teardown: true, TeardownSecs: teardownSecs}
	err := s.Machines.DeleteWorktree(ctx, m.Host, sb.Place, nil, d)
	if err != nil && ctx.Err() == nil {
		logged("teardown", err)
		d.Teardown = false
		err = s.Machines.DeleteWorktree(ctx, m.Host, sb.Place, nil, d)
	}
	if err != nil {
		return err
	}
	return s.changeMachine(m.ID, func(m *Machine) { m.Work = nil })
}

// place saves the worktree the session's agent works in, and is "" when the machine doesn't say.
func (s *Service) place(ctx context.Context, id, agent string) string {
	at, err := s.Machines.Folder(ctx, agent)
	if err != nil {
		return ""
	}
	if sb, ok := s.Get(id); ok && sb.Place != at {
		logged("folder", s.change(id, func(sb *Sandbox) { sb.Place = at }))
	}
	return at
}

// shared is whether another agent works in sb's worktree, or a session still starting may be about to.
func (s *Service) shared(ctx context.Context, sb Sandbox, host string) (bool, error) {
	s.mu.Lock()
	joined := slices.ContainsFunc(s.on(sb.Machine), func(o *Sandbox) bool {
		n := o.Spec.Checkout.New
		opens := o.State == proto.SandboxStarting && o.Place == "" && o.Spec.Project == sb.Spec.Project && (n.Branch != "" || n.PR != "")
		return o.ID != sb.ID && (o.Place == sb.Place || opens)
	})
	s.mu.Unlock()
	if joined {
		return true, nil
	}
	agents, err := s.Machines.Agents(ctx, host)
	return slices.ContainsFunc(agents, func(a proto.AgentSummary) bool {
		return hosts.Tag(host, a.ID) != sb.Agent && a.Status != "closed" && (a.Cwd == sb.Place || strings.HasPrefix(a.Cwd, sb.Place+"/"))
	}), err
}

// Check looks at what the session's machine holds that is nowhere else, when it is up; one that is paused keeps what
// the look before the pause found.
func (s *Service) Check(ctx context.Context, id string) (proto.Sandbox, error) {
	sb, ok := s.Get(id)
	if !ok {
		return proto.Sandbox{}, ErrUnknown
	}
	m, _ := s.getMachine(sb.Machine)
	if e, _ := s.entry(m.Host); e.Link.State == hosts.StateOnline {
		total, each, err := s.unpushed(ctx, m)
		if err != nil {
			total, each = nil, nil
		}
		if err := s.saw(m.ID, each, func(m *Machine) { m.Work = total }); err != nil {
			return proto.Sandbox{}, err
		}
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if sb := s.find(id); sb != nil {
		return s.wire(sb), nil
	}
	return proto.Sandbox{}, ErrUnknown
}

// saw saves what each session's worktree was last seen to hold, by the session's id, and what f does to the machine.
func (s *Service) saw(id string, each map[string]*proto.SandboxWork, f func(*Machine)) error {
	s.mu.Lock()
	for _, sb := range s.on(id) {
		if next := *sb; next.Work != each[sb.ID] {
			next.Work = each[sb.ID]
			if err := s.save(&next); err != nil {
				s.mu.Unlock()
				return err
			}
			*sb = next
		}
	}
	s.mu.Unlock()
	return s.changeMachine(id, f)
}
