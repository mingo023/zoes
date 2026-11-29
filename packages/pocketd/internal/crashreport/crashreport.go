// Package crashreport sends pocketd's crashes to Sentry. docs/TELEMETRY.md names every field.
package crashreport

import (
	"bytes"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"net/http"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"runtime"
	"strconv"
	"strings"
	"time"
)

// dsn is set at link time by the release scripts: -X pocketd/internal/crashreport.dsn=$ZOES_SENTRY_DSN.
var dsn string

const maxFrames = 40

type Frame struct {
	Function string `json:"function"`
	File     string `json:"file"`
	Line     int    `json:"line"`
}

// Crash drops a panic's message, which can hold anything, but keeps a fatal error's in Where: the runtime writes it.
type Crash struct {
	// Version is the pocketd that wrote it, from the line serve writes before it sets the crash output.
	Version string
	Kind    string
	Where   string
	Frames  []Frame
}

// Replay sends the crashes written to home/logs/launchd.log since the last call, if on, and remembers how far it read
// either way, so turning reports on later never sends an old crash.
func Replay(home string, on bool) {
	logs := filepath.Join(home, "logs")
	text, err := unread(filepath.Join(logs, "launchd.log"), filepath.Join(logs, "launchd.log.reported"))
	if err != nil || !on {
		return
	}
	for _, c := range Parse(text) {
		payload := c.Payload(osVersion())
		outcome := send(dsn, payload)
		appendRecord(filepath.Join(logs, "telemetry.jsonl"), outcome, payload)
	}
}

// unread is what log gained since the offset kept in mark, which it moves to the end. A log shorter than the mark
// was started again, so it reads from the top.
func unread(log, mark string) (string, error) {
	data, err := os.ReadFile(log)
	if err != nil {
		return "", err
	}
	from, _ := strconv.Atoi(strings.TrimSpace(readString(mark)))
	if from < 0 || from > len(data) {
		from = 0
	}
	if err := os.WriteFile(mark, []byte(strconv.Itoa(len(data))), 0o600); err != nil {
		return "", err
	}
	return string(data[from:]), nil
}

func readString(path string) string {
	b, _ := os.ReadFile(path)
	return string(b)
}

var (
	argsRE  = regexp.MustCompile(`\([^()]*\)$`)
	inGorRE = regexp.MustCompile(` in goroutine \d+$`)
	fileRE  = regexp.MustCompile(`^\s+(.+):(\d+)(?: \+0x[0-9a-f]+)?$`)
)

func Parse(text string) []Crash {
	var out []Crash
	var cur *Crash
	stack, version := false, ""
	for _, line := range strings.Split(text, "\n") {
		switch {
		case strings.HasPrefix(line, "pocketd "):
			version, cur = strings.TrimPrefix(line, "pocketd "), nil
		case strings.HasPrefix(line, "panic: "):
			out = append(out, Crash{Version: version, Kind: "panic"})
			cur, stack = &out[len(out)-1], false
		case strings.HasPrefix(line, "fatal error: "):
			out = append(out, Crash{Version: version, Kind: "fatal error", Where: strings.TrimPrefix(line, "fatal error: ")})
			cur, stack = &out[len(out)-1], false
		case cur == nil:
		case strings.HasPrefix(line, "goroutine ") && strings.HasSuffix(line, ":"):
			if len(cur.Frames) > 0 {
				cur = nil
				continue
			}
			stack = true
		case !stack:
		case strings.TrimSpace(line) == "":
			if len(cur.Frames) > 0 {
				cur = nil
			}
		case fileRE.MatchString(line):
			m := fileRE.FindStringSubmatch(line)
			if n := len(cur.Frames); n > 0 && cur.Frames[n-1].File == "" {
				cur.Frames[n-1].File = filepath.Base(m[1])
				cur.Frames[n-1].Line, _ = strconv.Atoi(m[2])
			}
		case len(cur.Frames) < maxFrames:
			fn := strings.TrimPrefix(line, "created by ")
			fn = inGorRE.ReplaceAllString(argsRE.ReplaceAllString(fn, ""), "")
			cur.Frames = append(cur.Frames, Frame{Function: fn})
		}
	}
	for i := range out {
		if out[i].Where == "" {
			out[i].Where = firstOwnFrame(out[i].Frames)
		}
	}
	return out
}

func firstOwnFrame(frames []Frame) string {
	for _, f := range frames {
		if f.File != "" && !strings.HasPrefix(f.Function, "runtime.") && f.Function != "panic" {
			return fmt.Sprintf("%s:%d", f.File, f.Line)
		}
	}
	return ""
}

// Payload has the same shape the desktop sends.
func (c Crash) Payload(os string) map[string]any {
	frames := c.Frames
	if frames == nil {
		frames = []Frame{}
	}
	return map[string]any{"kind": c.Kind, "where": c.Where, "frames": frames, "app": c.Version, "os": os, "from": "pocketd"}
}

func osVersion() string {
	if runtime.GOOS == "darwin" {
		if out, err := exec.Command("sw_vers", "-productVersion").Output(); err == nil && len(bytes.TrimSpace(out)) > 0 {
			return "macOS " + string(bytes.TrimSpace(out))
		}
	}
	return runtime.GOOS
}

func send(dsn string, payload map[string]any) string {
	u, err := url.Parse(strings.TrimSpace(dsn))
	if dsn == "" || err != nil || u.User == nil || u.User.Username() == "" {
		return "no_key"
	}
	base, project := filepath.Split(strings.TrimSuffix(u.Path, "/"))
	if project == "" {
		return "no_key"
	}
	endpoint := fmt.Sprintf("%s://%s%sapi/%s/envelope/?sentry_key=%s&sentry_version=7&sentry_client=pocketd/%s",
		u.Scheme, u.Host, base, project, url.QueryEscape(u.User.Username()), url.QueryEscape(fmt.Sprint(payload["app"])))
	body, err := envelope(payload)
	if err != nil {
		return "failed"
	}
	resp, err := (&http.Client{Timeout: 10 * time.Second}).Post(endpoint, "application/json", bytes.NewReader(body))
	if err != nil {
		return "failed"
	}
	resp.Body.Close()
	if resp.StatusCode/100 != 2 {
		return "failed"
	}
	return "sent"
}

// Sentry lists frames oldest first.
func envelope(payload map[string]any) ([]byte, error) {
	frames := payload["frames"].([]Frame)
	sentry := make([]map[string]any, 0, len(frames))
	for i := len(frames) - 1; i >= 0; i-- {
		f := frames[i]
		sentry = append(sentry, map[string]any{"function": f.Function, "filename": f.File, "lineno": f.Line, "in_app": true})
	}
	osName, osVer, _ := strings.Cut(fmt.Sprint(payload["os"]), " ")
	id := make([]byte, 16)
	rand.Read(id)
	event := map[string]any{
		"event_id":  hex.EncodeToString(id),
		"timestamp": time.Now().Unix(),
		"platform":  "go",
		"level":     "fatal",
		"release":   fmt.Sprintf("zoes@%s", payload["app"]),
		"tags":      map[string]any{"from": "pocketd"},
		"contexts":  map[string]any{"os": map[string]any{"name": osName, "version": osVer}},
		"exception": map[string]any{"values": []any{map[string]any{"type": payload["kind"], "value": payload["where"], "stacktrace": map[string]any{"frames": sentry}}}},
	}
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	for _, v := range []any{map[string]any{"event_id": event["event_id"]}, map[string]any{"type": "event"}, event} {
		if err := enc.Encode(v); err != nil {
			return nil, err
		}
	}
	return buf.Bytes(), nil
}

// appendRecord matches telemetry::log::Record, since the desktop reads this file.
func appendRecord(path, outcome string, payload map[string]any) {
	line, err := json.Marshal(map[string]any{"at": time.Now().Unix(), "kind": "crash", "from": "pocketd", "outcome": outcome, "payload": payload})
	if err != nil {
		return
	}
	f, err := os.OpenFile(path, os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o600)
	if err != nil {
		return
	}
	defer f.Close()
	f.Write(append(line, '\n'))
}
