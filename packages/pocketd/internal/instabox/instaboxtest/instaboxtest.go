// Package instaboxtest is a fake Instabox API for tests: sandboxes in memory, with the states and answers the client
// acts on.
package instaboxtest

import (
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"slices"
	"strings"
	"sync"
	"time"
)

type Sandbox struct {
	ID, Name, State string
	VCPUs, MemMiB   int
	Keys            []string
	Started         time.Time
}

type Server struct {
	*httptest.Server
	// Key is the only API key that works.
	Key string
	// Tier is the account's plan; a free one has room for one sandbox.
	Tier string
	// Host and Port are where Connect says ssh reaches a sandbox, and CA what signs the gateway's host key.
	Host string
	Port int
	CA   string

	mu        sync.Mutex
	sandboxes map[string]*Sandbox
	made      map[string]string
	hold      bool
	lost      bool
	refuse    string
	signing   string
	org       string
	calls     []string
}

func New(key string) *Server {
	s := &Server{Key: key, Tier: "pro", Host: "127.0.0.1", Port: 2222, CA: "ssh-ed25519 GATEWAYCA", org: "org_1", sandboxes: map[string]*Sandbox{}, made: map[string]string{}}
	s.Server = httptest.NewServer(http.HandlerFunc(s.serve))
	return s
}

// SetKey changes the only API key that works.
func (s *Server) SetKey(key string) { s.mu.Lock(); s.Key = key; s.mu.Unlock() }

// SetOrg changes whose the key is.
func (s *Server) SetOrg(org string) { s.mu.Lock(); s.org = org; s.mu.Unlock() }

// Refuse turns every create and resume down with a 429 of this code, without a look at its key; "" stops.
func (s *Server) Refuse(code string) { s.mu.Lock(); s.refuse = code; s.mu.Unlock() }

// RefuseKeys answers every Connect with a 503 of this code; "" stops.
func (s *Server) RefuseKeys(code string) { s.mu.Lock(); s.signing = code; s.mu.Unlock() }

// LoseAnswers makes each sandbox asked for, but answers 502.
func (s *Server) LoseAnswers(on bool) { s.mu.Lock(); s.lost = on; s.mu.Unlock() }

// Hold leaves every sandbox created or resumed after it starting.
func (s *Server) Hold() { s.mu.Lock(); s.hold = true; s.mu.Unlock() }

func (s *Server) Get(id string) (Sandbox, bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	b, ok := s.sandboxes[id]
	if !ok {
		return Sandbox{}, false
	}
	return *b, true
}

func (s *Server) Count() int { s.mu.Lock(); defer s.mu.Unlock(); return len(s.sandboxes) }

func (s *Server) SetState(id, state string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.sandboxes[id].State = state
}

// Forget drops a sandbox as if it had been deleted on Instabox's own page.
func (s *Server) Forget(id string) { s.mu.Lock(); delete(s.sandboxes, id); s.mu.Unlock() }

// Calls is each call so far, as "POST start".
func (s *Server) Calls() []string { s.mu.Lock(); defer s.mu.Unlock(); return slices.Clone(s.calls) }

func reply(w http.ResponseWriter, status int, v any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	json.NewEncoder(w).Encode(v)
}

func fail(w http.ResponseWriter, status int, code string) {
	reply(w, status, map[string]any{"error": map[string]any{"code": code, "message": code, "retryable": false}})
}

func (s *Server) wire(b *Sandbox) map[string]any {
	return map[string]any{"id": b.ID, "name": b.Name, "state": b.State, "runtime": map[string]any{"ready": b.State == "running"},
		"spec": map[string]any{"vcpus": b.VCPUs, "memMiB": b.MemMiB, "persistentDiskGiB": 20}, "runStartedAt": b.Started}
}

// fields are the ones each call takes; Instabox refuses any other.
var fields = map[string][]string{
	"machines":    {"name", "vcpus", "memMiB", "metadata", "failFast"},
	"connections": {"publicKey", "ttlSeconds"},
}

func (s *Server) serve(w http.ResponseWriter, r *http.Request) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if r.Header.Get("X-API-Key") != s.Key {
		fail(w, http.StatusUnauthorized, "invalid_key")
		return
	}
	if r.Method != http.MethodGet && r.Header.Get("Idempotency-Key") == "" {
		fail(w, http.StatusBadRequest, "idempotency_key_required")
		return
	}
	parts := strings.Split(strings.Trim(r.URL.Path, "/"), "/")
	last := parts[len(parts)-1]
	s.calls = append(s.calls, r.Method+" "+last)
	in := map[string]any{}
	json.NewDecoder(r.Body).Decode(&in)
	for k := range in {
		if !slices.Contains(fields[last], k) {
			fail(w, http.StatusBadRequest, "unknown_field")
			return
		}
	}
	switch {
	case r.Method == "GET" && r.URL.Path == "/v1/me":
		specs := []map[string]any{{"vcpus": 4, "memMiB": 8192, "persistentDiskGiB": 20}}
		if s.Tier != "free" {
			specs = append(specs, map[string]any{"vcpus": 2, "memMiB": 4096, "persistentDiskGiB": 20}, map[string]any{"vcpus": 8, "memMiB": 16384, "persistentDiskGiB": 20},
				map[string]any{"vcpus": 8, "memMiB": 32768, "persistentDiskGiB": 20, "gpus": 1, "gpuType": "l4"})
		}
		reply(w, 200, map[string]any{"login": "zoes-tester", "userId": 1, "allowedSpecs": specs, "org": map[string]any{"id": s.org, "kind": "personal", "name": "Tester", "tier": s.Tier}})
	case r.Method == "POST" && r.URL.Path == "/v1/machines":
		if s.refuse != "" {
			fail(w, http.StatusTooManyRequests, s.refuse)
			return
		}
		key := r.Header.Get("Idempotency-Key")
		if id, again := s.made[key]; again {
			reply(w, 202, map[string]any{"id": "op_" + id, "machineId": id, "state": "running"})
			return
		}
		if s.Tier == "free" && len(s.sandboxes) > 0 {
			fail(w, http.StatusTooManyRequests, "quota_exceeded")
			return
		}
		b := &Sandbox{ID: fmt.Sprintf("m_%08d", len(s.made)+1), State: s.started(), VCPUs: 4, MemMiB: 8192, Started: time.Now()}
		b.Name, _ = in["name"].(string)
		if v, ok := in["vcpus"].(float64); ok {
			b.VCPUs = int(v)
		}
		if v, ok := in["memMiB"].(float64); ok {
			b.MemMiB = int(v)
		}
		s.sandboxes[b.ID], s.made[key] = b, b.ID
		if s.lost {
			fail(w, http.StatusBadGateway, "bad_gateway")
			return
		}
		reply(w, 202, map[string]any{"id": "op_" + b.ID, "machineId": b.ID, "state": "running"})
	case len(parts) >= 3 && parts[1] == "machines":
		b, ok := s.sandboxes[parts[2]]
		if !ok {
			fail(w, http.StatusNotFound, "machine_not_found")
			return
		}
		s.machine(w, r, b, parts[3:], in)
	default:
		fail(w, http.StatusNotFound, "not_found")
	}
}

func (s *Server) machine(w http.ResponseWriter, r *http.Request, b *Sandbox, rest []string, in map[string]any) {
	switch call := r.Method + " " + strings.Join(rest, "/"); call {
	case "GET ":
		reply(w, 200, s.wire(b))
	case "DELETE ":
		if r.Header.Get("X-Confirm-Delete") != b.ID {
			fail(w, http.StatusBadRequest, "confirm_delete")
			return
		}
		delete(s.sandboxes, b.ID)
		reply(w, 202, map[string]any{"id": "op_d", "machineId": b.ID, "state": "running"})
	case "POST connections":
		if s.signing != "" {
			fail(w, http.StatusServiceUnavailable, s.signing)
			return
		}
		if b.State != "running" {
			fail(w, http.StatusConflict, "machine_not_running")
			return
		}
		key, _ := in["publicKey"].(string)
		b.Keys = append(b.Keys, key)
		reply(w, 201, map[string]any{"id": "cn_1", "machineId": b.ID, "transport": "ssh", "host": s.Host, "port": s.Port, "username": b.ID,
			"certificate": "ssh-ed25519-cert-v01@openssh.com CERT" + b.ID, "expiresAt": time.Now().Add(time.Hour), "hostTrust": map[string]any{"type": "ca", "publicKey": s.CA, "principals": []string{s.Host}}})
	case "POST suspend":
		b.State = "suspended"
		reply(w, 202, map[string]any{"id": "op_s", "machineId": b.ID, "state": "running"})
	case "POST start":
		if s.refuse != "" {
			fail(w, http.StatusTooManyRequests, s.refuse)
			return
		}
		b.State, b.Started = s.started(), time.Now()
		reply(w, 202, map[string]any{"id": "op_r", "machineId": b.ID, "state": "running"})
	default:
		fail(w, http.StatusNotFound, "not_found")
	}
}

func (s *Server) started() string {
	if s.hold {
		return "creating"
	}
	return "running"
}
