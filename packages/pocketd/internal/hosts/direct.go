package hosts

import (
	"context"
	"errors"
	"os"
	"os/exec"
	"strconv"
	"strings"

	"pocketd/internal/proto"
)

func (m *Manager) DirectDestination(ctx context.Context, id string) (*proto.DirectDestination, error) {
	var host Host
	for _, h := range m.List() {
		if h.ID == id {
			host = h.Host
		}
	}
	if host.ID == "" || host.Windows || host.Boat != "" {
		return nil, errors.New("Direct links need an SSH host")
	}
	args := []string{"-G"}
	args = append(args, destination(host, "")...)
	cmd := exec.CommandContext(ctx, "ssh", args...)
	cmd.Env = m.env()
	out, err := cmd.Output()
	if err != nil {
		return nil, err
	}
	d := &proto.DirectDestination{}
	for _, line := range strings.Split(string(out), "\n") {
		key, value, ok := strings.Cut(line, " ")
		if !ok {
			continue
		}
		switch key {
		case "hostname":
			d.Address = value
		case "port":
			d.Port, err = strconv.Atoi(value)
			if err != nil {
				return nil, err
			}
		case "user":
			d.User = value
		case "proxycommand", "proxyjump":
			if value != "none" {
				return nil, errors.New("A direct link needs an address reachable without this Mac's SSH proxy")
			}
		}
	}
	data, err := os.ReadFile(m.paths.KnownHosts(id))
	if err != nil {
		return nil, err
	}
	// This file belongs to one host and was pinned by its existing owner connection.
	for _, line := range strings.Split(string(data), "\n") {
		f := strings.Fields(line)
		if len(f) >= 3 && !strings.HasPrefix(f[0], "#") && !strings.HasPrefix(f[0], "@") {
			d.HostKey = f[1] + " " + f[2]
			break
		}
	}
	if d.HostKey == "" {
		return nil, errors.New("The host has no saved SSH host key")
	}
	return d, nil
}
