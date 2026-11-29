package crashreport

import (
	"bufio"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

const goPanic = `panic: token sk-live-123 for /Users/someone/secret [recovered]
	panic: again

goroutine 42 [running]:
panic({0x1010, 0x1400})
	/opt/go/src/runtime/panic.go:785 +0x124
pocketd/internal/agent.(*Agent).send(0x14000123, {0x1, 0x2})
	/Users/someone/secret/anywhere/packages/pocketd/internal/agent/agent.go:311 +0x1d
created by pocketd/internal/agent.Start in goroutine 1
	/Users/someone/secret/anywhere/packages/pocketd/internal/agent/start.go:20 +0x2c

goroutine 1 [select]:
main.main()
	/Users/someone/secret/anywhere/packages/pocketd/main.go:9 +0x10
`

const goFatal = `fatal error: concurrent map writes

goroutine 7 [running]:
pocketd/internal/hub.(*Hub).add(...)
	/Users/someone/hub/hub.go:50
`

func TestAPanicKeepsFileNamesAndDropsItsMessage(t *testing.T) {
	crashes := Parse(goPanic)
	if len(crashes) != 1 {
		t.Fatalf("crashes = %+v", crashes)
	}
	c := crashes[0]
	want := []Frame{
		{"panic", "panic.go", 785},
		{"pocketd/internal/agent.(*Agent).send", "agent.go", 311},
		{"pocketd/internal/agent.Start", "start.go", 20},
	}
	if c.Kind != "panic" || c.Where != "agent.go:311" || len(c.Frames) != len(want) {
		t.Fatalf("crash = %+v", c)
	}
	for i := range want {
		if c.Frames[i] != want[i] {
			t.Errorf("frame %d = %+v, want %+v", i, c.Frames[i], want[i])
		}
	}
	out, _ := json.Marshal(c.Payload("macOS 26.1"))
	for _, leak := range []string{"someone", "secret", "sk-live", "0x1400", "main.main"} {
		if strings.Contains(string(out), leak) {
			t.Errorf("payload carries %q: %s", leak, out)
		}
	}
}

func TestAFatalErrorKeepsTheRuntimesWords(t *testing.T) {
	crashes := Parse("pocketd 0.1.69\n" + goFatal + "\npocketd 0.1.70\n" + goPanic)
	if len(crashes) != 2 || crashes[0].Kind != "fatal error" || crashes[0].Where != "concurrent map writes" || crashes[1].Kind != "panic" {
		t.Fatalf("crashes = %+v", crashes)
	}
	if crashes[0].Payload("macOS 26.1")["app"] != "0.1.69" || crashes[1].Version != "0.1.70" {
		t.Fatalf("each crash should carry the version that wrote it: %+v", crashes)
	}
	if f := crashes[0].Frames; len(f) != 1 || f[0] != (Frame{"pocketd/internal/hub.(*Hub).add", "hub.go", 50}) {
		t.Fatalf("frames = %+v", f)
	}
}

func home(t *testing.T, log string) string {
	h := t.TempDir()
	os.MkdirAll(filepath.Join(h, "logs"), 0o700)
	if err := os.WriteFile(filepath.Join(h, "logs", "launchd.log"), []byte(log), 0o600); err != nil {
		t.Fatal(err)
	}
	return h
}

func records(t *testing.T, h string) []map[string]any {
	b, _ := os.ReadFile(filepath.Join(h, "logs", "telemetry.jsonl"))
	var out []map[string]any
	for _, l := range strings.Split(strings.TrimSpace(string(b)), "\n") {
		if l == "" {
			continue
		}
		var r map[string]any
		if err := json.Unmarshal([]byte(l), &r); err != nil {
			t.Fatal(err)
		}
		out = append(out, r)
	}
	return out
}

func TestACrashFromWhileReportsWereOffIsNeverSent(t *testing.T) {
	h := home(t, goPanic)
	Replay(h, false)
	Replay(h, true)
	if r := records(t, h); len(r) != 0 {
		t.Fatalf("records = %v", r)
	}
}

func TestEachCrashIsRecordedOnceAndAgainAfterTheLogStartsOver(t *testing.T) {
	h := home(t, goPanic)
	Replay(h, true)
	Replay(h, true)
	r := records(t, h)
	if len(r) != 1 || r[0]["outcome"] != "no_key" || r[0]["from"] != "pocketd" || r[0]["kind"] != "crash" {
		t.Fatalf("records = %v", r)
	}
	os.WriteFile(filepath.Join(h, "logs", "launchd.log"), []byte(goFatal), 0o600)
	Replay(h, true)
	if r := records(t, h); len(r) != 2 || r[1]["payload"].(map[string]any)["where"] != "concurrent map writes" {
		t.Fatalf("records = %v", r)
	}
}

func TestACrashGoesToSentryAsAnEnvelope(t *testing.T) {
	var path string
	var lines []string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		path = r.URL.String()
		body, _ := io.ReadAll(r.Body)
		s := bufio.NewScanner(strings.NewReader(string(body)))
		for s.Scan() {
			lines = append(lines, s.Text())
		}
	}))
	defer srv.Close()
	dsn := strings.Replace(srv.URL, "://", "://pub@", 1) + "/7"
	if got := send(dsn, Parse(goPanic)[0].Payload("macOS 26.1")); got != "sent" {
		t.Fatalf("send = %s", got)
	}
	if !strings.HasPrefix(path, "/api/7/envelope/?sentry_key=pub&") || len(lines) != 3 {
		t.Fatalf("path %s, %d lines", path, len(lines))
	}
	var event map[string]any
	json.Unmarshal([]byte(lines[2]), &event)
	frames := event["exception"].(map[string]any)["values"].([]any)[0].(map[string]any)["stacktrace"].(map[string]any)["frames"].([]any)
	if event["platform"] != "go" || frames[0].(map[string]any)["filename"] != "start.go" || event["user"] != nil || event["server_name"] != nil {
		t.Fatalf("event = %v", event)
	}
	if send("", nil) != "no_key" || send("https://host/7", nil) != "no_key" {
		t.Fatal("a missing or keyless DSN didn't read as no_key")
	}
}
