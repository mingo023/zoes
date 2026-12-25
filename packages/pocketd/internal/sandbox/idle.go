package sandbox

import (
	"context"
	"errors"
	"strconv"
	"strings"
	"time"

	"pocketd/internal/hosts"
	"pocketd/internal/instabox"
	"pocketd/internal/move"
	"pocketd/internal/ops"
	"pocketd/internal/proto"
)

const (
	// PauseAfter is how long a sandbox may sit idle before it is paused, and DeleteAfter before it is deleted.
	PauseAfter  = 10 * time.Minute
	DeleteAfter = 12 * time.Hour

	lookEvery = 30 * time.Second
	// rouseWithin is how long a paused sandbox roused for a last look gets before another try.
	rouseWithin = time.Hour
	lookWithin  = 2 * time.Minute
	// unreachedLooks is how many looks in a row may find a sandbox unreachable before it is paused.
	unreachedLooks = 60
)

// scanWithin bounds reading a sandbox's repositories, and leaves the look time to pause it when they take longer.
var scanWithin = time.Minute

type act int

const (
	leave act = iota
	// settle looks at what the sandbox holds, then pauses it, or deletes it when it has been idle long enough and
	// nothing would be lost.
	settle
	// rouse wakes a paused sandbox so settle can look at it: what was seen before the pause may be out of date.
	rouse
)

// next is what to do with a sandbox that has been idle for that long; kept is one settle has already spared.
func next(state hosts.LinkState, idle time.Duration, kept bool) act {
	switch {
	case state == hosts.StateOnline && idle >= PauseAfter:
		return settle
	case state == hosts.StateAsleep && idle >= DeleteAfter && !kept:
		return rouse
	}
	return leave
}

// look goes over every sandbox once, but those still starting and those gone.
func (s *Service) look(ctx context.Context, now time.Time) {
	// Drops the monotonic reading, which stands still while this machine sleeps.
	now = now.Round(0)
	s.mu.Lock()
	var up []Sandbox
	for _, sb := range s.all {
		if sb.State == proto.SandboxStarted || sb.State == proto.SandboxFailed && (sb.Host != "" || sb.Lost) {
			up = append(up, *sb)
		}
	}
	s.mu.Unlock()
	for _, sb := range up {
		ctx, cancel := context.WithTimeout(ctx, lookWithin)
		logged("look", s.lookAt(ctx, sb, now))
		cancel()
	}
}

func (s *Service) lookAt(ctx context.Context, sb Sandbox, now time.Time) error {
	if sb.Host == "" {
		if now.Sub(sb.Used) >= DeleteAfter {
			return s.deleted(sb, "")
		}
		return nil
	}
	e, ok := s.entry(sb.Host)
	if !ok {
		return s.forget(sb.ID)
	}
	if used := s.Machines.LastUsed(sb.Host); used.After(sb.Used) {
		// Saved by the minute: one at work is used at every look.
		if used.Sub(sb.Used) >= time.Minute || sb.Kept {
			if err := s.change(sb.ID, func(sb *Sandbox) { sb.Used, sb.Kept = used, false }); err != nil {
				return err
			}
		}
		sb.Used, sb.Kept = used, false
	}
	if e.Link.State == hosts.StateFailed {
		if gone, err := s.missing(ctx, sb, e); gone || err != nil {
			return err
		}
	}
	idle := now.Sub(sb.Used)
	if sb.State == proto.SandboxFailed && sb.Step != proto.SandboxLaunching {
		// No agent has run on it, so there is nothing to lose.
		switch {
		case idle >= DeleteAfter:
			return s.deleted(sb, "")
		case idle >= PauseAfter && e.Link.State != hosts.StateAsleep:
			return s.Machines.Sleep(ctx, sb.Host)
		}
		return nil
	}
	switch e.Link.State {
	case hosts.StateOnline, hosts.StateAsleep, hosts.StateWaking:
		delete(s.unreached, sb.ID)
	default:
		if s.unreached[sb.ID]++; s.unreached[sb.ID] < unreachedLooks {
			return nil
		}
		// Trying to reach it keeps Instabox from pausing it, so it would run for ever.
		delete(s.unreached, sb.ID)
		return s.pause(ctx, sb, nil, idle >= DeleteAfter)
	}
	switch next(e.Link.State, idle, sb.Kept) {
	case settle:
		return s.settle(ctx, sb, now)
	case rouse:
		s.mu.Lock()
		again := now.Sub(s.roused[sb.ID]) >= rouseWithin
		if again {
			s.roused[sb.ID] = now
		}
		s.mu.Unlock()
		if again {
			return s.Machines.Rouse(sb.Host)
		}
	case leave:
		switch {
		case e.Link.State == hosts.StateOnline && sb.Since == 0:
			return s.running(ctx, sb, e)
		case e.Link.State == hosts.StateAsleep && sb.Since != 0:
			// Instabox paused it, and nobody looked at what it held.
			return s.change(sb.ID, func(sb *Sandbox) { sb.Since, sb.Work = 0, nil })
		}
	}
	return nil
}

// running notes when the sandbox's current run began, and that what was seen before it no longer holds.
func (s *Service) running(ctx context.Context, sb Sandbox, e hosts.Entry) error {
	c := s.Store.Client(s.API)
	if c == nil {
		return hosts.ErrNoSandboxAccount
	}
	at, err := c.Get(ctx, e.Sandbox.ID)
	if err != nil {
		return err
	}
	since := at.Started
	if since.IsZero() {
		since = time.Now()
	}
	return s.change(sb.ID, func(sb *Sandbox) { sb.Since, sb.Work, sb.Size = since.UnixMilli(), nil, at.Size })
}

// missing settles a sandbox that was deleted on Instabox's side, and says whether it was.
func (s *Service) missing(ctx context.Context, sb Sandbox, e hosts.Entry) (bool, error) {
	c := s.Store.Client(s.API)
	if c == nil {
		return false, nil
	}
	at, err := c.Get(ctx, e.Sandbox.ID)
	if !instabox.NotFound(err) && (err != nil || at.State() != instabox.Gone) {
		return false, nil
	}
	return true, s.deleted(sb, "It was deleted on Instabox")
}

func (s *Service) settle(ctx context.Context, sb Sandbox, now time.Time) error {
	work, err := s.unpushed(ctx, sb.Host)
	if err != nil {
		logged("unpushed work", err)
		work = nil
	}
	// Asked last, and of the sandbox: what is known here is out of date once this machine has slept.
	idle, used, err := s.idle(ctx, sb.Host)
	if err != nil {
		return err
	}
	if used {
		if at := now.Add(-idle); at.After(sb.Used) {
			sb.Used = at
		}
	}
	if idle < PauseAfter || s.Machines.LastUsed(sb.Host).After(sb.Used) {
		return nil
	}
	if at, ok := s.Get(sb.ID); !ok || at.State != sb.State {
		return nil
	}
	old := now.Sub(sb.Used) >= DeleteAfter
	if old && work != nil && *work == (proto.SandboxWork{}) {
		return s.deleted(sb, "")
	}
	return s.pause(ctx, sb, work, old)
}

func (s *Service) pause(ctx context.Context, seen Sandbox, work *proto.SandboxWork, kept bool) error {
	if err := s.Machines.Sleep(ctx, seen.Host); err != nil {
		return err
	}
	return s.change(seen.ID, func(sb *Sandbox) { sb.Since, sb.Work, sb.Kept, sb.Used = 0, work, kept, seen.Used })
}

// idle is how long nothing has run or been typed on the host, and whether anything has since its pocketd started.
func (s *Service) idle(ctx context.Context, host string) (idle time.Duration, used bool, err error) {
	h, err := s.Machines.Host(ctx, host)
	if err != nil {
		return 0, false, err
	}
	r, err := h.Call(ops.Msg{Op: "status"})
	if err == nil && r.Status == nil {
		err = errors.New("no status")
	}
	if err != nil {
		return 0, false, err
	}
	return time.Duration(r.Status.IdleSecs) * time.Second, r.Status.IdleSecs < r.Status.Uptime, nil
}

// deleted removes the sandbox and keeps the record, so the user hears of it.
func (s *Service) deleted(sb Sandbox, reason string) error {
	if err := s.remove(sb); err != nil {
		return err
	}
	return s.change(sb.ID, func(sb *Sandbox) { sb.State, sb.Reason, sb.Since = proto.SandboxDeleted, reason, 0 })
}

// unpushedScript prints, for the repositories holding the folders in its arguments and every other one in the home that
// is its first, how many files are uncommitted in its worktrees and how many commits and stashes neither a remote nor
// the machine they were copied from has. It fails if any of it can't be read. Hidden folders are left out: tools keep
// clones of their own there.
const unpushedScript = `set -e
home=$1; shift
count() {
  local trees heads changed t
  trees=$(git -C "$1" worktree list --porcelain)
  heads=$(printf '%s\n' "$trees" | sed -n 's/^HEAD //p' | grep -v '^0*$' || true)
  printf '%s\n' "$trees" | sed -n 's/^worktree //p' | while IFS= read -r t; do
    [ -d "$t" ] && [ "$(git -C "$t" rev-parse --is-inside-work-tree)" = true ] || continue
    changed=$(git -C "$t" status --porcelain)
    [ -z "$changed" ] || printf 'files %s\n' "$(printf '%s\n' "$changed" | wc -l)"
    git -C "$t" submodule --quiet foreach 'pwd' | while IFS= read -r t; do count "$t"; done
  done
  printf 'commits %s\n' "$(git -C "$1" rev-list --count --branches $heads --not --remotes --glob=` + move.CopiedRefs + `)"
  if git -C "$1" show-ref -q --verify refs/stash; then printf 'commits %s\n' "$(git -C "$1" rev-list --walk-reflogs --count refs/stash)"; fi
}
{
  for p in "$@"; do (cd "$p" && cd "$(git rev-parse --git-common-dir)" && pwd -P); done
  find "$(cd "$home" && pwd -P)" -mindepth 1 -name '*.git' -type d -exec test -f '{}/HEAD' ';' -prune -print -o -name '.*' -prune -o -name node_modules -prune 2>/dev/null || true
} | sort -u | while IFS= read -r p; do count "$p"; done
echo done`

// unpushed is the work on the host that is only there.
func (s *Service) unpushed(ctx context.Context, host string) (*proto.SandboxWork, error) {
	ctx, cancel := context.WithTimeout(ctx, scanWithin)
	defer cancel()
	projects, err := s.Machines.Projects(ctx, host)
	if err != nil {
		return nil, err
	}
	h, err := s.Machines.Host(ctx, host)
	if err != nil {
		return nil, err
	}
	r, err := h.Call(ops.Msg{Op: "exec", Cwd: h.Home, Argv: append([]string{"bash", "-o", "pipefail", "-c", unpushedScript, "unpushed", h.Home}, projects...), TimeoutMs: int(scanWithin.Milliseconds())})
	if err != nil {
		return nil, err
	}
	return countWork(string(r.Stdout))
}

func countWork(out string) (*proto.SandboxWork, error) {
	lines := strings.Split(strings.TrimSpace(out), "\n")
	if lines[len(lines)-1] != "done" {
		return nil, errors.New("Couldn't read the sandbox's repositories")
	}
	var w proto.SandboxWork
	for _, line := range lines[:len(lines)-1] {
		kind, count, _ := strings.Cut(line, " ")
		n, err := strconv.Atoi(strings.TrimSpace(count))
		if err != nil {
			return nil, err
		}
		if kind == "files" {
			w.Files += n
		} else {
			w.Commits += n
		}
	}
	return &w, nil
}
