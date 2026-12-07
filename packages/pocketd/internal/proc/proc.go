// Package proc reads the processes behind a PTY from the kernel.
package proc

type Proc struct {
	Pid  int
	Sid  int // set by Orphans only
	Argv []string
	Env  []string
	// Partial is set on Linux when a live process's argv can't be read yet, as for the moment of an exec: Argv is only
	// the kernel's name, and a read a moment later has the rest.
	Partial bool
}
