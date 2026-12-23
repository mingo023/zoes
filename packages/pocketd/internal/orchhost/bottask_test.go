package orchhost

import (
	"context"
	"reflect"
	"testing"

	"pocketd/internal/botstore"
	"pocketd/internal/bottask"
	"pocketd/internal/launch"
	"pocketd/internal/proto"
)

func TestAReviewStartsAtAskAndATaskAtItsBotsAccess(t *testing.T) {
	f := newBotsFixture(t)
	f.h.Launcher = &launch.Launcher{Bots: launch.Bots{Store: f.h.Bots}}
	var got proto.LaunchSpec
	f.h.startHome = func(spec proto.LaunchSpec) launch.Result {
		got = spec
		return launch.Result{AgentID: "a"}
	}
	for _, agent := range []string{"claude", "codex"} {
		if _, err := f.h.StartSession(context.Background(), bottask.Start{Bot: f.pm, Key: "br_1", Agent: agent, Project: "/p", ReviewOf: "abc"}); err != nil {
			t.Fatal(err)
		}
		if got.Provider != agent || got.Access != "ask" || got.Bot.Kind != botstore.KindReview {
			t.Errorf("a review by %s starts as %+v, a %s run", agent, got, got.Bot.Kind)
		}
	}
	if _, err := f.h.StartSession(context.Background(), bottask.Start{Bot: f.pm, Key: "br_2"}); err != nil {
		t.Fatal(err)
	}
	if got.Access != "full" || got.Bot.Kind != botstore.KindTask {
		t.Errorf("a task starts as %+v, a %s run", got, got.Bot.Kind)
	}
}

func TestAWorkerGoesOnOnItsBranchWhenTheWorktreePickedForItIsGone(t *testing.T) {
	kept := t.TempDir()
	for _, c := range []struct {
		name, tree, branch string
		want               []proto.Checkout
	}{
		{"gone", kept + "/gone", "fix/cart", []proto.Checkout{{Worktree: kept + "/gone"}, {New: &proto.NewWorktree{Branch: "fix/cart", ForAgent: true}}}},
		{"gone, of no branch", kept + "/gone", "", []proto.Checkout{{Worktree: kept + "/gone"}}},
		{"there, failing for another reason", kept, "fix/cart", []proto.Checkout{{Worktree: kept}}},
	} {
		var got []proto.Checkout
		createOnBranch(proto.LaunchSpec{Checkout: proto.Checkout{Worktree: c.tree}}, c.branch, func(s proto.LaunchSpec) launch.Result {
			got = append(got, s.Checkout)
			return launch.Result{Err: &launch.Failure{Code: "unknown_worktree"}}
		})
		if !reflect.DeepEqual(got, c.want) {
			t.Errorf("%s: tried %+v", c.name, got)
		}
	}
}
