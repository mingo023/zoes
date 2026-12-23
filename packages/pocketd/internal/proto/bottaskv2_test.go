package proto

import (
	"encoding/json"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
)

func botTaskGoldens(t *testing.T) map[string]ClientMessage {
	t.Helper()
	out := map[string]ClientMessage{}
	for _, pattern := range []string{"bottask_*.json", "bot_starters.json"} {
		files, _ := filepath.Glob(filepath.Join("testdata", "golden", "client", pattern))
		for _, file := range files {
			m, err := DecodeClient(golden(t, "client", filepath.Base(file)))
			if err != nil || m.BotTask == nil {
				t.Fatalf("%s: %+v, %v", file, m.BotTask, err)
			}
			out[filepath.Base(file)] = m
		}
	}
	return out
}

func TestEveryBotTaskVerbHasAGolden(t *testing.T) {
	seen := map[string]bool{}
	for _, m := range botTaskGoldens(t) {
		seen[m.Type] = true
	}
	for _, verb := range BotTaskVerbs() {
		if !seen[verb] {
			t.Errorf("%s has no golden", verb)
		}
	}
}

func TestABotTaskRequestMarshalsBackToTheSameRequest(t *testing.T) {
	for name, m := range botTaskGoldens(t) {
		raw, err := json.Marshal(m.BotTask)
		if err != nil {
			t.Fatal(err)
		}
		again, err := DecodeClient(raw)
		if err != nil || !reflect.DeepEqual(again.BotTask, m.BotTask) {
			t.Errorf("%s: %s decodes to %+v, %v", name, raw, again.BotTask, err)
		}
	}
}

func TestAMoveKeepsTheEmptyPlaceThatMeansLast(t *testing.T) {
	m := botTaskGoldens(t)["bottask_move_last.json"]
	if m.BotTask.Before == nil || *m.BotTask.Before != "" {
		t.Fatalf("before = %v", m.BotTask.Before)
	}
}

func TestAnEmptyListFilterReadsAsNone(t *testing.T) {
	m, err := DecodeClient([]byte(`{"type":"bottask.list","id":"1","botIds":[],"states":[],"notes":3}`))
	if err != nil || m.BotTask.BotIDs != nil || m.BotTask.States != nil {
		t.Fatalf("%+v, %v", m.BotTask, err)
	}
}

func TestABotTaskVerbWithoutItsPartsIsMalformed(t *testing.T) {
	long := strings.Repeat("a", MaxWorkText+1)
	change := `"id":"1","botId":"b","taskId":"t","requestId":"q"`
	note := `{"branchId":"bb","path":"a.go","side":"new","line":1,"text":"x"}`
	for _, raw := range []string{
		`{"type":"bottask.list","id":"1","limit":201}`,
		`{"type":"bottask.list","id":"1","states":["done"]}`,
		`{"type":"bottask.list","id":"1","botIds":[""]}`,
		`{"type":"bottask.get","id":"1","botId":"b"}`,
		`{"type":"bottask.get","id":"1","botId":"b","taskId":"t","round":-1}`,
		`{"type":"bottask.changes","id":"1","botId":"b","taskId":"t","scope":"last"}`,
		`{"type":"bottask.diff","id":"1","botId":"b","taskId":"t","branchId":"bb","path":"../secret"}`,
		`{"type":"bottask.activity","id":"1","botId":"b","taskId":"t","limit":101}`,
		`{"type":"bottask.create","id":"1","botId":"b","text":"hi"}`,
		`{"type":"bottask.create","id":"1","botId":"b","requestId":"q","text":"  "}`,
		`{"type":"bottask.create","id":"1","botId":"b","requestId":"q","text":"` + long + `"}`,
		`{"type":"bottask.create","id":"1","botId":"b","requestId":"q","text":"hi","fileIds":["f","f"]}`,
		`{"type":"bottask.start","id":"1","botId":"b","taskId":"t"}`,
		`{"type":"bottask.start","id":"1","botId":"b","taskId":"t","requestId":"q/1"}`,
		`{"type":"bottask.move",` + change + `}`,
		`{"type":"bottask.approve",` + change + `}`,
		`{"type":"bottask.sendback",` + change + `,"revision":"r","text":" ","notes":[]}`,
		`{"type":"bottask.sendback",` + change + `,"revision":"r","notes":[{"branchId":"bb","path":"a.go","side":"new","line":0,"text":"x"}]}`,
		`{"type":"bottask.sendback",` + change + `,"revision":"r","notes":[` + strings.Repeat(note+",", MaxWorkNotes) + note + `]}`,
		`{"type":"bottask.comment",` + change + `,"text":""}`,
		`{"type":"bottask.review",` + change + `,"branchId":"bb","agent":"nobody"}`,
		`{"type":"bottask.merge",` + change + `,"revision":"r","branchId":"bb","number":1}`,
		`{"type":"bot.update","id":"1","botId":"b","patch":{"tasksAtOnce":21}}`,
	} {
		if _, err := DecodeClient([]byte(raw)); err == nil {
			t.Errorf("%s decoded", raw)
		}
	}
}

func TestASendBackNeedsOnlyNotes(t *testing.T) {
	raw := `{"type":"bottask.sendback","id":"1","botId":"b","taskId":"t","requestId":"q","revision":"r","notes":[{"branchId":"bb","path":"a.go","side":"old","line":1,"text":"x"}]}`
	if m, err := DecodeClient([]byte(raw)); err != nil || len(m.BotTask.Notes) != 1 {
		t.Fatalf("%+v, %v", m.BotTask, err)
	}
}

func TestALinkedComputerSendsAFiringWithItsAutomation(t *testing.T) {
	sent := BotTaskRequest{Type: "bottask.create", ID: "1", BotID: "b", RequestID: "q", Text: "hi", Automation: &Automation{ID: "a1", Name: "Nightly", Prompt: "hi", WebhookToken: "secret"}}
	raw, _ := json.Marshal(sent)
	m, err := DecodeClient(raw)
	if err != nil || m.BotTask.Automation == nil || m.BotTask.Automation.Name != "Nightly" || strings.Contains(string(raw), "secret") {
		t.Fatalf("%s, %v", raw, err)
	}
}

func TestATaskReplyNeverSendsANullList(t *testing.T) {
	for name, msg := range botTaskServerGolden {
		if !strings.HasPrefix(name, "bottask") {
			continue
		}
		raw, err := json.Marshal(msg)
		if err != nil || strings.Contains(string(raw), ":null") {
			t.Errorf("%s: %s, %v", name, raw, err)
		}
	}
}

func TestAStopOrCloseCarriesWhatItsOwnerSaw(t *testing.T) {
	for _, verb := range []string{"bottask.stop", "bottask.close"} {
		raw := `{"type":"` + verb + `","id":"1","requestId":"q","botId":"bot-1","taskId":"bt_1","revision":"9f2c","runsRevision":"41d0"}`
		if m, err := DecodeClient([]byte(raw)); err != nil || m.BotTask.Revision != "9f2c" || m.BotTask.RunsRevision != "41d0" {
			t.Errorf("%s: %v %+v", verb, err, m.BotTask)
		}
	}
}
