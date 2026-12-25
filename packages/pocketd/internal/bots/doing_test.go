package bots

import (
	"encoding/json"
	"fmt"
	"strings"
	"testing"
	"unicode/utf8"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

func call(id, status, command string) proto.Item {
	return proto.Item{ID: id, Kind: "tool", Call: &proto.ToolCall{ToolUseID: id, Name: "Bash", Status: status, Detail: proto.ToolDetail{Kind: "shell", Command: command}, Output: new(string)}}
}

func thinks(id, text string) proto.Item { return proto.Item{ID: id, Kind: "thinking", Text: text} }

// doing is what the bot's sessions do now, each as "thread: thought or command".
func (a *agents) doing(t *testing.T) string {
	t.Helper()
	var out []string
	for _, d := range a.b.Doing() {
		if d.Item.Call != nil {
			if d.Item.Call.Output != nil {
				t.Fatal("what it prints is sent")
			}
			out = append(out, d.ThreadID+": "+d.Item.Call.Detail.Command)
			continue
		}
		out = append(out, d.ThreadID+": "+d.Item.Text)
	}
	return strings.Join(out, ", ")
}

func TestABotShowsItsLatestThoughtOrTheToolItRunsUntilItsTurnIsOver(t *testing.T) {
	a, _, _ := scoutAtWork(t)
	for _, step := range []struct {
		it   proto.Item
		want string
	}{
		{thinks("1", "Read"), ": Read"},
		{thinks("1", "Read the queue"), ": Read the queue"},
		{call("2", "running", "cat queue.ts"), ": cat queue.ts"},
		{call("3", "running", "pnpm test"), ": pnpm test"},
		{call("3", "ok", "pnpm test"), ": cat queue.ts"},
		{call("2", "ok", "cat queue.ts"), ""},
		{thinks("4", "The ack comes late"), ": The ack comes late"},
		{proto.Item{ID: "5", Kind: "assistant", Text: "Found it."}, ""},
		{proto.Item{ID: "6", Kind: "thinking", Text: "a sub-agent's", ParentToolUseID: "2"}, ""},
		{call("7", "running", "git push"), ": git push"},
	} {
		a.b.Heard("main", step.it)
		if got := a.doing(t); got != step.want {
			t.Fatalf("after %s: %q, want %q", step.it.ID, got, step.want)
		}
	}
	a.says("main", "", orch.TurnChange{})
	eventually(t, "end to what it does", func() bool { return a.doing(t) == "" })
}

func TestWhatABotDoesIsSentButIsNoMessage(t *testing.T) {
	a, bot, _ := scoutAtWork(t)
	msgs, stop := a.b.Subscribe()
	defer stop()
	a.b.Heard("main", thinks("1", "Hm"))
	a.b.Flush()
	a.b.Heard("main", thinks("1", "Hm"))
	a.b.Flush()
	a.b.rests("main", member{bot: bot})
	for _, want := range []string{"Hm", ""} {
		var got struct {
			Type, BotID string
			Item        struct{ Text string }
		}
		if json.Unmarshal(<-msgs, &got); got.Type != "bots.doing" || got.BotID != bot || got.Item.Text != want {
			t.Fatalf("%+v, want %q", got, want)
		}
	}
	if page, _, _ := a.b.Chat(bot, "", 0, 0); len(page) != 0 {
		t.Fatalf("%+v", page)
	}
}

func TestAThoughtIsItsLastParagraphAsPlainTextThatFitsTwoLines(t *testing.T) {
	for text, want := range map[string]string{
		"**Reading the queue**\n\n":                             "Reading the queue",
		"First.\n\n- look at [`queue.ts`](/src/queue.ts:4) now": "look at queue.ts now",
		"  \n": "",
		strings.Repeat("An old one. ", 30) + "The new one": strings.Repeat("An old one. ", 19) + "The new one",
	} {
		if got := thought(text); got != want {
			t.Errorf("%q, want %q", got, want)
		}
	}
	long := thought(strings.Repeat("chữ ", 200) + "cuối")
	if utf8.RuneCountInString(long) > maxThought || !strings.HasPrefix(long, "…chữ") || !strings.HasSuffix(long, "cuối") {
		t.Errorf("%q", long)
	}
}

func TestALongCommandIsCutShort(t *testing.T) {
	a, _, _ := scoutAtWork(t)
	a.b.Heard("main", call("1", "running", fmt.Sprintf("cat <<E\n%s", strings.Repeat("ữ", 9000))))
	if got := a.doing(t); len(got) > maxShown+10 || !utf8.ValidString(got) {
		t.Fatalf("%d bytes", len(got))
	}
}
