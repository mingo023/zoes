package awake

import (
	"bytes"
	"cmp"
	"context"
	"fmt"
	"io"
	"log"
	"os"
	"os/exec"
	"strings"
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
		cmd.Process.Kill()
		exit := cmd.Wait()
		why := cmp.Or(strings.TrimSpace(stderr.String()), err.Error())
		return fmt.Errorf("systemd-inhibit --what=%s: %s (%v)", what, why, exit)
	}
	done, released := make(chan struct{}), make(chan struct{})
	go func() {
		cmd.Wait() // only reaps: once the child is gone, so is the inhibitor
		close(done)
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
// stopped or ignores EOF gets answerWithin, then is killed; Release returns once it is reaped.
func (s *Logind) Release() error {
	if s.done == nil {
		return nil
	}
	close(s.released)
	s.in.Close()
	select {
	case <-s.done:
	case <-time.After(answerWithin):
		s.proc.Kill()
		<-s.done
	}
	s.in, s.proc, s.done, s.released = nil, nil, nil, nil
	return nil
}
