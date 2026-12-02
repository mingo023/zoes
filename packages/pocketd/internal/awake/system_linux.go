package awake

import (
	"bytes"
	"cmp"
	"context"
	"errors"
	"fmt"
	"io"
	"log"
	"os"
	"os/exec"
	"strings"
	"sync"
	"time"
)

// answerWithin bounds each wait on logind, so a wedged system bus can't stall startup or the Keeper.
var answerWithin = 5 * time.Second

// System is the platform's sleep holder: a logind inhibitor, or none where logind
// doesn't answer (containers, hosts without systemd).
func System() Sleeper {
	path, err := exec.LookPath("systemd-inhibit")
	if err != nil || !answers(path) {
		return none{}
	}
	return &Logind{Path: path, lost: make(chan struct{}, 1)}
}

func answers(path string) bool {
	ctx, cancel := context.WithTimeout(context.Background(), answerWithin)
	defer cancel()
	return exec.CommandContext(ctx, path, "--list").Run() == nil
}

// Logind holds a block inhibitor through systemd-inhibit running cat. cat exits
// when its stdin closes, so logind drops the inhibitor on Release or if pocketd dies.
type Logind struct {
	Path     string
	in       io.WriteCloser
	proc     *os.Process
	done     chan struct{} // closed once the child has exited
	released chan struct{} // closed by Release, so the child's exit isn't reported as lost
	lost     chan struct{}
	mu       sync.Mutex // orders the reaper's loss report against Release closing released
	warned   bool
}

// Lost receives when the child dies while held, so the Keeper stops reporting a hold.
func (s *Logind) Lost() <-chan struct{} { return s.lost }

// Hold blocks sleep and idle. polkit lets a process outside an active local session
// (a lingering user service with nobody at the console) block idle only, so Hold
// falls back to that and says so once.
func (s *Logind) Hold(reason string) error {
	if s.done != nil {
		return nil
	}
	err := s.start("sleep:idle", reason)
	if err == nil {
		return nil
	}
	if !s.warned {
		s.warned = true
		log.Printf("keep awake: %v; blocking idle only", err)
	}
	return s.start("idle", reason)
}

func (s *Logind) start(what, reason string) error {
	var stderr bytes.Buffer
	cmd := exec.Command(s.Path, "--what="+what, "--who=pocketd", "--why="+reason, "--mode=block", "cat")
	cmd.Stderr = &stderr
	// A grandchild still holding stderr mustn't keep Wait, and so the reaper, from returning once the child exits.
	cmd.WaitDelay = answerWithin
	in, err := cmd.StdinPipe()
	if err != nil {
		return err
	}
	out, err := cmd.StdoutPipe()
	if err != nil {
		return err
	}
	if err := cmd.Start(); err != nil {
		return err
	}
	// systemd-inhibit starts cat only once logind grants the inhibitor, so an echoed byte confirms it.
	if _, err = in.Write([]byte{'\n'}); err == nil {
		out.(*os.File).SetReadDeadline(time.Now().Add(answerWithin))
		_, err = out.Read(make([]byte, 1))
	}
	if err != nil {
		in.Close()
		done := make(chan struct{})
		var exit error
		go func() { exit = cmd.Wait(); close(done) }()
		if kerr := kill(cmd.Process, done); kerr != nil {
			return fmt.Errorf("systemd-inhibit --what=%s: %v; %v", what, err, kerr)
		}
		why := cmp.Or(strings.TrimSpace(stderr.String()), err.Error())
		return fmt.Errorf("systemd-inhibit --what=%s: %s (%v)", what, why, exit)
	}
	done, released := make(chan struct{}), make(chan struct{})
	go func() {
		cmd.Wait() // only reaps: once the child is gone, so is the inhibitor
		close(done)
		s.mu.Lock()
		defer s.mu.Unlock()
		select {
		case <-released:
		default:
			select {
			case s.lost <- struct{}{}:
			default:
			}
		}
	}()
	s.in, s.proc, s.done, s.released = in, cmd.Process, done, released
	return nil
}

// Release closes cat's stdin, which ends it and so the inhibitor. A child that is
// stopped or ignores EOF gets answerWithin, then is killed (see kill).
func (s *Logind) Release() error {
	if s.done == nil {
		return nil
	}
	s.mu.Lock()
	close(s.released)
	s.mu.Unlock()
	s.in.Close()
	var err error
	select {
	case <-s.done:
	case <-time.After(answerWithin):
		err = kill(s.proc, s.done)
	}
	s.in, s.proc, s.done, s.released = nil, nil, nil, nil
	// A loss of the hold just let go is moot, and the next Run must not drop its new hold
	// over it. After released is closed under mu, the reaper can't send one any more.
	select {
	case <-s.lost:
	default:
	}
	return err
}

// killChild is (*os.Process).Kill; a test swaps in one that misses, like a kill of a child stuck in the kernel.
var killChild = (*os.Process).Kill

// kill kills p and gives the reaper 2*answerWithin to close done: the kill to take, then
// WaitDelay for Wait to give up on pipes a stopped grandchild holds. A child still not
// reaped (stuck in the kernel) is an error, so no caller waits on it forever; the reaper
// goroutine stays and reaps it whenever it goes.
func kill(p *os.Process, done <-chan struct{}) error {
	if err := killChild(p); err != nil && !errors.Is(err, os.ErrProcessDone) {
		return fmt.Errorf("kill systemd-inhibit: %w", err)
	}
	select {
	case <-done:
		return nil
	case <-time.After(2 * answerWithin):
		return fmt.Errorf("systemd-inhibit (pid %d) not gone %s after its kill", p.Pid, 2*answerWithin)
	}
}
