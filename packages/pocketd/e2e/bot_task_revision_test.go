//go:build unix

package e2e

import (
	"os"
	"path/filepath"
	"testing"

	"pocketd/internal/proto"
)

func TestAStopOrCloseDecidedOnAnOldReadingOfATaskIsRefused(t *testing.T) {
	h := Start(t, launchReady(""))
	dir := filepath.Join(h.Home, "fake-script")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	for name, script := range map[string]string{"hold-first": "await gate", "hold-second": "await gate"} {
		if err := os.WriteFile(filepath.Join(dir, name), []byte(script+"\n"), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	phone := h.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot, _ := startBot(phone, h, "Scout")
	create := func(text string) string {
		return work[proto.WorkDone](phone, "bottask.create", bot, map[string]any{"project": h.Repo, "text": text}).TaskID
	}
	create("hold-first")
	task := create("hold-second")
	get := func() proto.WorkGet {
		return work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": task})
	}
	queued := get()
	if queued.Row.State != proto.WorkStatePlanned {
		t.Fatalf("the second task = %s/%s, want it waiting its turn", queued.Row.State, queued.Row.Reason)
	}
	work[proto.WorkDone](phone, "bottask.start", bot, map[string]any{"taskId": task})

	refused := func(verb, revision, state string) {
		t.Helper()
		if code, message := workRefused(phone, verb, bot, map[string]any{"taskId": task, "revision": revision}); code != proto.CodeStale {
			t.Fatalf("%s on an old reading = %q %q", verb, code, message)
		}
		if got := get().Row.State; got != state {
			t.Fatalf("after the refused %s the task is %s, want %s", verb, got, state)
		}
	}
	decide := func(verb, revision, state string) {
		t.Helper()
		work[proto.WorkDone](phone, verb, bot, map[string]any{"taskId": task, "revision": revision})
		h.eventually("the task "+state+" after "+verb, func() bool { return get().Row.State == state })
	}
	refused("bottask.stop", queued.Revision, proto.WorkStateWorking)
	refused("bottask.close", queued.Revision, proto.WorkStateWorking)
	running := get()
	decide("bottask.stop", running.Revision, proto.WorkStateNeeds)
	refused("bottask.close", running.Revision, proto.WorkStateNeeds)
	decide("bottask.close", get().Revision, proto.WorkStateClosed)
}
