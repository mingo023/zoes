package orchhost

import (
	"testing"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/timeline"
)

func TestAStoppedTurnOfAHomeChatSaysWhoStoppedIt(t *testing.T) {
	f := newBotsFixture(t)
	store, err := orch.Open(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { store.Close() })
	e := orch.NewEngine(store, f.h)
	t.Cleanup(e.Close)
	f.h.SetEngine(e)
	if err := store.MarkHome("home", f.pm.ID, 1); err != nil {
		t.Fatal(err)
	}
	for _, id := range []string{"home", "worker"} {
		f.h.Registry.Add(id, "/r", "claude", &promptRecorder{}).Working()
	}
	ends := func(id, by string) (notices []string, stopped *proto.Stopped) {
		a, _ := f.h.Registry.Get(id)
		run(t, f.h, id, orch.EffInterrupt, orch.StopPayload{By: by})
		it, _ := a.Timeline.Apply(timeline.Event{Kind: "result", Error: "Interrupted"}, 2)
		_, last := a.Timeline.State()
		for seq := int64(1); seq <= last; seq++ {
			if i, ok := a.Timeline.Item(seq); ok && i.Kind == "notice" {
				notices = append(notices, i.Text)
			}
		}
		return notices, it.Stopped
	}
	if notices, s := ends("home", proto.StoppedByOwner); len(notices) != 0 || s == nil || s.By != "owner" {
		t.Fatalf("by the owner: %v, %+v", notices, s)
	}
	if notices, s := ends("home", f.pm.ID); len(notices) != 0 || s == nil || s.By != f.pm.ID {
		t.Fatalf("by the bot itself: %v, %+v", notices, s)
	}
	if notices, s := ends("home", f.qa.ID); len(notices) != 1 || notices[0] != "QA stopped this" || s == nil || s.By != f.qa.ID {
		t.Fatalf("by QA: %v, %+v", notices, s)
	}
	if notices, s := ends("worker", f.qa.ID); len(notices) != 0 || s != nil {
		t.Fatalf("a session that is no Home chat: %v, %+v", notices, s)
	}
}
