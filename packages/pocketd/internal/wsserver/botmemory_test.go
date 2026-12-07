package wsserver

import (
	"fmt"
	"testing"

	"pocketd/internal/botstore"
	"pocketd/internal/proto"
)

// pushedMemory is the next bot.memory the feed pushes with changes changes, skipping the other lists and the pushes
// of changes made before.
func (h *botsHost) pushedMemory(changes int) map[string]any {
	h.t.Helper()
	for range 40 {
		if m := h.p.recv(); m["type"] == "bot.memory" && m["id"] == nil && len(m["history"].([]any)) == changes {
			return m
		}
	}
	h.t.Fatal("no bot.memory pushed")
	return nil
}

// A conn that asked for a bot's memory is sent it again when the bot remembers a fact and when the owner keeps it,
// and Undo takes back only the latest change to a fact.
func TestAnAskedForMemoryIsSentAgainOnEachChangeAndUndoTakesOnlyTheLatest(t *testing.T) {
	h := newBotsHost(t)
	h.ask("c1", map[string]any{"type": "bot.create", "name": "CI Watch"})
	id := h.bot("CI Watch").ID
	if m := h.ask("m1", map[string]any{"type": "bot.memory", "botId": id}); m["type"] != "bot.memory" || fmt.Sprint(m["facts"]) != "[]" {
		t.Fatalf("bot.memory = %v", m)
	}
	fact, _, err := h.store.Remember(id, "login.spec.ts is flaky", botstore.SourceChat, "home chat", 1)
	if err != nil {
		t.Fatal(err)
	}
	if m := h.pushedMemory(1); fmt.Sprint(m["facts"]) != "[map[changedAt:1 createdAt:1 id:"+fact.ID+" source:map[kind:chat label:home chat] state:new text:login.spec.ts is flaky]]" {
		t.Fatalf("pushed = %v", m)
	}
	if m := h.ask("s1", map[string]any{"type": "bot.memory.set", "botId": id, "factId": fact.ID, "state": "kept"}); m["type"] != "ack" {
		t.Fatalf("keep = %v", m)
	}
	pushed := h.pushedMemory(2)
	history := pushed["history"].([]any)
	kept, added := history[0].(map[string]any), history[1].(map[string]any)
	if kept["change"] != "kept" || kept["undoable"] != true || added["undoable"] != false {
		t.Fatalf("history = %v", history)
	}
	if m := h.ask("u1", map[string]any{"type": "bot.memory.undo", "botId": id, "entryId": added["id"]}); m["code"] != proto.CodeNotUndoable {
		t.Fatalf("undo of an earlier change = %v", m)
	}
	if m := h.ask("u2", map[string]any{"type": "bot.memory.undo", "botId": id, "entryId": kept["id"]}); m["type"] != "ack" {
		t.Fatalf("undo = %v", m)
	}
	if facts, _, _ := h.store.Memory(id); len(facts) != 1 || facts[0].State != botstore.FactNew {
		t.Fatalf("facts after undo = %+v", facts)
	}
}

// A fact, a change or a bot that isn't there is refused with its code.
func TestAMemoryVerbOnWhatIsGoneIsRefusedWithItsCode(t *testing.T) {
	h := newBotsHost(t)
	h.ask("c1", map[string]any{"type": "bot.create", "name": "CI Watch"})
	id := h.bot("CI Watch").ID
	for _, c := range []struct {
		msg  map[string]any
		code string
	}{
		{map[string]any{"type": "bot.memory", "botId": "bot_gone"}, proto.CodeUnknownBot},
		{map[string]any{"type": "bot.memory.set", "botId": id, "factId": "mem_gone", "forget": true}, proto.CodeUnknownFact},
		{map[string]any{"type": "bot.memory.undo", "botId": id, "entryId": "mch_gone"}, proto.CodeUnknownMemoryEntry},
	} {
		if m := h.ask("r", c.msg); m["code"] != c.code {
			t.Errorf("%v = %v, want %s", c.msg, m, c.code)
		}
	}
}
