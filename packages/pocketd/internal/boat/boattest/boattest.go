// Package boattest is a fake Boat API for tests: sandboxes in memory, with the states and answers the client acts on.
package boattest

import (
	"cmp"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
)

type Sandbox struct {
	ID, Name, State, Type string
	Labels                map[string]string
	Keys                  []string
}

type Server struct {
	*httptest.Server
	Key string
	// Access is what sshkey answers, with the sandbox's id put into HostKey.
	IP, Endpoint, User string
	// HostKey replaces the host key Authorize reports when set.
	HostKey   string
	mu        sync.Mutex
	sandboxes map[string]*Sandbox
	order     []string
	Calls     []string
	pending   bool
}

func New(key string) *Server {
	s := &Server{Key: key, IP: "127.0.0.1", User: "user", sandboxes: map[string]*Sandbox{}}
	s.Server = httptest.NewServer(http.HandlerFunc(s.serve))
	return s
}

// Hold leaves the next created or resumed sandboxes starting until Settle.
func (s *Server) Hold() { s.mu.Lock(); s.pending = true; s.mu.Unlock() }

func (s *Server) Settle() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.pending = false
	for _, b := range s.sandboxes {
		if b.State == "provisioning" {
			b.State = "ready"
		}
	}
}

func (s *Server) Get(id string) (Sandbox, bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	b, ok := s.sandboxes[id]
	if !ok {
		return Sandbox{}, false
	}
	return *b, true
}

func (s *Server) SetState(id, state string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.sandboxes[id].State = state
}

func (s *Server) CallList() []string {
	s.mu.Lock()
	defer s.mu.Unlock()
	return append([]string(nil), s.Calls...)
}

func fail(w http.ResponseWriter, status int, code string) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	json.NewEncoder(w).Encode(map[string]any{"ok": false, "type": "sandbox.error", "status": status, "code": code,
		"error": map[string]any{"code": code, "message": code, "status": status}})
}

func reply(w http.ResponseWriter, status int, v any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	json.NewEncoder(w).Encode(v)
}

func (s *Server) wire(b *Sandbox) map[string]any {
	return map[string]any{"id": b.ID, "name": b.Name, "state": b.State, "type": b.Type, "labels": b.Labels, "desktopAvailable": false, "snapshotAvailable": true}
}

func (s *Server) serve(w http.ResponseWriter, r *http.Request) {
	if r.Header.Get("Authorization") != "Bearer "+s.Key {
		fail(w, http.StatusUnauthorized, "unauthorized")
		return
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	s.Calls = append(s.Calls, r.Method+" "+r.URL.Path)
	parts := strings.Split(strings.Trim(r.URL.Path, "/"), "/")
	if len(parts) < 3 || parts[0] != "api" || parts[1] != "v1" {
		fail(w, http.StatusNotFound, "not_found")
		return
	}
	parts = parts[2:]
	var in map[string]any
	json.NewDecoder(r.Body).Decode(&in)
	switch {
	case r.Method == "GET" && parts[0] == "limits":
		reply(w, 200, map[string]any{"ok": true, "sandboxPlanKey": "plan_20", "wallet": map[string]any{"balanceDollars": 14.8},
			"activeSandboxes": len(s.order), "maxActiveSandboxes": 2, "canStart": true, "billingStatus": "active"})
	case r.Method == "POST" && len(parts) == 1 && parts[0] == "sandboxes":
		id := fmt.Sprintf("bx_%08d", len(s.order)+2)
		labels := map[string]string{}
		if l, ok := in["labels"].(map[string]any); ok {
			for k, v := range l {
				labels[k], _ = v.(string)
			}
		}
		typ, _ := in["type"].(string)
		if typ == "" {
			typ = "default"
		}
		if ttl, ok := in["ttlSeconds"]; !ok || ttl != nil {
			fail(w, 400, "test_wants_no_autostop")
			return
		}
		name, _ := in["name"].(string)
		b := &Sandbox{ID: id, Name: name, State: s.started(), Type: typ, Labels: labels}
		s.sandboxes[id] = b
		s.order = append(s.order, id)
		reply(w, 202, map[string]any{"status": "provisioning", "ttlSeconds": nil, "sandbox": s.wire(b)})
	case parts[0] == "sandboxes" && len(parts) >= 2:
		b, ok := s.sandboxes[parts[1]]
		if !ok {
			fail(w, 404, "sandbox_not_found")
			return
		}
		switch {
		case r.Method == "GET" && len(parts) == 2:
			reply(w, 200, s.wire(b))
		case r.Method == "DELETE" && len(parts) == 2:
			if r.Header.Get("X-Ascii-Confirm-Delete") != b.ID {
				fail(w, 409, "confirm_delete")
				return
			}
			delete(s.sandboxes, b.ID)
			reply(w, 202, map[string]any{"ok": true})
		case r.Method == "POST" && parts[2] == "sshkey":
			if b.State != "ready" && b.State != "running" && b.State != "idle" {
				fail(w, 400, "machine_not_running")
				return
			}
			key, _ := in["key"].(string)
			b.Keys = append(b.Keys, key)
			reply(w, 200, map[string]any{"success": true, "machineIp": s.IP, "sshUser": s.User, "sshEndpoint": nilIfEmpty(s.Endpoint), "hostKey": cmp.Or(s.HostKey, "ssh-ed25519 HOSTKEY"+b.ID)})
		case r.Method == "POST" && parts[2] == "stop":
			b.State = "archived"
			reply(w, 202, map[string]any{"id": b.ID, "status": "archiving"})
		case r.Method == "POST" && parts[2] == "resume":
			b.State = s.started()
			reply(w, 202, map[string]any{"id": b.ID, "status": b.State})
		default:
			fail(w, 404, "not_found")
		}
	default:
		fail(w, 404, "not_found")
	}
}

func (s *Server) started() string {
	if s.pending {
		return "provisioning"
	}
	return "ready"
}

func nilIfEmpty(v string) any {
	if v == "" {
		return nil
	}
	return v
}
