// Package instabox is a client for Instabox's sandbox API (https://instabox.sh/docs/api), signed in with an API key.
package instabox

import (
	"bytes"
	"cmp"
	"context"
	"crypto/rand"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"regexp"
	"slices"
	"strings"
	"time"
)

const DefaultBase = "https://api.instabox.sh"

// State is what a sandbox is doing, folded from Instabox's states into the ones Zoes acts on.
type State string

const (
	Starting State = "starting"
	Running  State = "running"
	Paused   State = "paused"
	Failed   State = "failed"
	Gone     State = "gone"
)

// codePattern is the shape of an Instabox error code; anything else is dropped, so a body echoing the key never
// reaches a log.
var codePattern = regexp.MustCompile(`^[a-zA-Z][a-zA-Z0-9_]{0,63}$`)

// Error is a refusal, holding Instabox's error code and never its body.
type Error struct {
	Op     string
	Status int
	Code   string
}

func (e *Error) Error() string {
	if e.Status == http.StatusUnauthorized {
		return "Instabox doesn't accept this API key. Check it, or make a new one at instabox.sh."
	}
	switch e.Code {
	case "quota_exceeded":
		return "Your Instabox plan has no room for another sandbox. Delete one, or upgrade at instabox.sh."
	case "card_required":
		return "Instabox needs a card on your account before it makes sandboxes. Add one at instabox.sh."
	case "no_capacity", "host_unavailable":
		return "Instabox has no room for the sandbox right now. Try again in a few minutes."
	case "missing_scope":
		return "Your Instabox API key can't do that. Make one that can read, write and delete machines."
	case "spec_not_allowed":
		return "Your Instabox plan doesn't include that size. Pick another in Settings › Sandboxes."
	case "machine_cooldown":
		return "Instabox is holding this sandbox paused. Its page on instabox.sh says until when."
	}
	return strings.TrimSpace(fmt.Sprintf("instabox %s: %d %s", e.Op, e.Status, e.Code))
}

func failure(err error) Error {
	if e, ok := errors.AsType[*Error](err); ok {
		return *e
	}
	return Error{}
}

// Unauthorized is a key Instabox no longer takes.
func Unauthorized(err error) bool { return failure(err).Status == http.StatusUnauthorized }

// NotFound is a sandbox Instabox doesn't have.
func NotFound(err error) bool { return failure(err).Status == http.StatusNotFound }

// Refused is a request Instabox turned down, so it did nothing.
func Refused(err error) bool {
	status := failure(err).Status
	return status >= 400 && status < 500 && status != http.StatusRequestTimeout && status != http.StatusConflict
}

// NoneMade is a create that made nothing, whatever an earlier one with its key did: that one's sandbox would have been
// the answer.
func NoneMade(err error) bool {
	return slices.Contains([]string{"quota_exceeded", "card_required", "spec_not_allowed", "no_capacity"}, failure(err).Code)
}

// NotReady is a sandbox still starting, or between two states, which a later try gets past.
func NotReady(err error) bool {
	code := failure(err).Code
	return code == "machine_not_running" || code == "operation_conflict"
}

// Passing is a failure that says nothing of the request itself, so a later try may get past it.
func Passing(err error) bool {
	if _, ok := errors.AsType[*url.Error](err); ok {
		return true
	}
	f := failure(err)
	return f.Status >= 500 || f.Status == http.StatusRequestTimeout || f.Code == "rate_limited"
}

type Client struct {
	Base string
	Key  string
	HTTP *http.Client
}

// New refuses redirects, which would replay the key at another host.
func New(base, key string) *Client {
	return &Client{Base: strings.TrimRight(base, "/"), Key: key, HTTP: &http.Client{Timeout: time.Minute,
		CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}}
}

type Size struct {
	VCPUs  int `json:"vcpus"`
	MemMiB int `json:"memMiB"`
}

// Account is who the key signs in as, the sizes it may make, the first the default, and Free, whose one sandbox costs
// nothing.
type Account struct {
	Name string
	// Org owns the sandboxes the key makes.
	Org   string
	Free  bool
	Sizes []Size
}

func (c *Client) Account(ctx context.Context) (Account, error) {
	var me struct {
		Login        string `json:"login"`
		OrgID        string `json:"orgId"`
		AllowedSpecs []struct {
			Size
			GPUs int `json:"gpus"`
		} `json:"allowedSpecs"`
		Org        org   `json:"org"`
		Workspaces []org `json:"workspaces"`
	}
	if err := c.do(ctx, "GET", "/v1/me", nil, nil, &me); err != nil {
		return Account{}, err
	}
	in := me.Org
	if i := slices.IndexFunc(me.Workspaces, func(o org) bool { return o.ID == me.OrgID }); i >= 0 {
		in = me.Workspaces[i]
	}
	a := Account{Name: me.Login, Org: cmp.Or(me.OrgID, in.ID), Free: in.Tier == "free"}
	for _, s := range me.AllowedSpecs {
		if s.GPUs == 0 {
			a.Sizes = append(a.Sizes, s.Size)
		}
	}
	return a, nil
}

type org struct {
	ID   string `json:"id"`
	Tier string `json:"tier"`
}

type Sandbox struct {
	ID      string `json:"id"`
	Raw     string `json:"state"`
	Runtime struct {
		Ready bool `json:"ready"`
	} `json:"runtime"`
	Size    Size      `json:"spec"`
	Started time.Time `json:"runStartedAt"`
}

func (s Sandbox) State() State {
	switch s.Raw {
	case "running":
		if s.Runtime.Ready {
			return Running
		}
	// One on its way down counts as down: ssh to it is already going away.
	case "suspending", "suspended", "stopping", "stopped":
		return Paused
	case "deleting", "deleted":
		return Gone
	case "error":
		return Failed
	}
	return Starting
}

// Create starts a sandbox and gives its id before it runs. The same key gives the same sandbox, so a create that lost
// its answer can be asked again.
func (c *Client) Create(ctx context.Context, key, name string, size Size) (string, error) {
	body := map[string]any{"name": name, "metadata": map[string]string{"zoes": "1"}, "failFast": true}
	if size != (Size{}) {
		body["vcpus"], body["memMiB"] = size.VCPUs, size.MemMiB
	}
	var op struct {
		MachineID string `json:"machineId"`
	}
	err := c.do(ctx, "POST", "/v1/machines", body, map[string]string{"Idempotency-Key": key}, &op)
	if err == nil && op.MachineID == "" {
		err = errors.New("instabox gave no id for the sandbox")
	}
	return op.MachineID, err
}

func (c *Client) Get(ctx context.Context, id string) (Sandbox, error) {
	var out Sandbox
	err := c.do(ctx, "GET", machine(id), nil, nil, &out)
	return out, err
}

// Access is how ssh reaches a running sandbox: Certificate signs its public key in until it expires, and CA signs the
// gateway's host key.
type Access struct {
	Host        string `json:"host"`
	Port        int    `json:"port"`
	User        string `json:"username"`
	Certificate string `json:"certificate"`
	Trust       struct {
		Type string `json:"type"`
		CA   string `json:"publicKey"`
	} `json:"hostTrust"`
}

// CertificateFor is the longest Instabox signs a key for.
const CertificateFor = 24 * time.Hour

func (c *Client) Connect(ctx context.Context, id string, publicKey []byte) (Access, error) {
	var out Access
	err := c.do(ctx, "POST", machine(id)+"/connections", map[string]any{"publicKey": strings.TrimSpace(string(publicKey)), "ttlSeconds": int(CertificateFor.Seconds())}, nil, &out)
	if err == nil && (out.Host == "" || out.Port == 0 || out.User == "" || out.Certificate == "" || out.Trust.Type != "ca" || out.Trust.CA == "") {
		err = errors.New("instabox gave no way to reach the sandbox")
	}
	return out, err
}

// Pause keeps the sandbox's files and programs; nothing but Resume starts it again.
func (c *Client) Pause(ctx context.Context, id string) error {
	return c.do(ctx, "POST", machine(id)+"/suspend", map[string]any{}, nil, nil)
}

func (c *Client) Resume(ctx context.Context, id string) error {
	return c.do(ctx, "POST", machine(id)+"/start", map[string]any{}, nil, nil)
}

// Delete removes the sandbox and its disk for good. One already gone counts as deleted.
func (c *Client) Delete(ctx context.Context, id string) error {
	err := c.do(ctx, "DELETE", machine(id), nil, map[string]string{"X-Confirm-Delete": id}, nil)
	if NotFound(err) {
		return nil
	}
	return err
}

func machine(id string) string { return "/v1/machines/" + url.PathEscape(id) }

func (c *Client) do(ctx context.Context, method, path string, in any, headers map[string]string, out any) error {
	var body io.Reader
	if in != nil {
		raw, err := json.Marshal(in)
		if err != nil {
			return err
		}
		body = bytes.NewReader(raw)
	}
	req, err := http.NewRequestWithContext(ctx, method, c.Base+path, body)
	if err != nil {
		return err
	}
	if in != nil {
		req.Header.Set("Content-Type", "application/json")
	}
	req.Header.Set("X-API-Key", c.Key)
	if method != http.MethodGet {
		req.Header.Set("Idempotency-Key", rand.Text())
	}
	for k, v := range headers {
		req.Header.Set(k, v)
	}
	resp, err := c.HTTP.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	raw, _ := io.ReadAll(io.LimitReader(resp.Body, 1<<20))
	if resp.StatusCode/100 != 2 {
		var e struct {
			Error struct {
				Code string `json:"code"`
			} `json:"error"`
		}
		json.Unmarshal(raw, &e)
		if !codePattern.MatchString(e.Error.Code) {
			e.Error.Code = ""
		}
		return &Error{Op: method + " " + path[strings.LastIndex(path, "/")+1:], Status: resp.StatusCode, Code: e.Error.Code}
	}
	if out == nil {
		return nil
	}
	return json.Unmarshal(raw, out)
}

// Instabox's running rates, in dollars an hour. A paused sandbox pays only for its disk.
const (
	perVCPU = 0.004
	perGiB  = 0.00225
)

// Hourly is what size costs while it runs, on a paid plan.
func (s Size) Hourly() float64 { return float64(s.VCPUs)*perVCPU + float64(s.MemMiB)/1024*perGiB }
