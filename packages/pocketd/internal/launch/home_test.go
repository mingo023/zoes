package launch

import (
	"path/filepath"
	"reflect"
	"testing"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/statedb/dbtest"
)

func TestABotsHomeChatRunsAsTheBotInItsProjectAtItsAccess(t *testing.T) {
	b := botstore.Bot{ID: "bot_scout", Name: "Scout", TemplateKey: "qa", Access: "edits"}
	spec := HomeSpec(b, "/p", "")
	if spec.Project != "/p" || spec.Checkout.Worktree != "/p" || !spec.Chat || spec.Access != "edits" || spec.Prompt != "" || spec.Provider != "claude" {
		t.Fatalf("spec = %+v; a bot past setup waits for its owner, with no first turn", spec)
	}
	b.FirstRun = true
	if first := HomeSpec(b, "/p", ""); first.Prompt != BotKickoff {
		t.Fatalf("a first-run bot's new chat prompt = %q, want the kickoff turn", first.Prompt)
	}
	b.FirstRun = false
	want := bots.Bot{Role: bots.Role("qa"), ID: "bot_scout", Name: "Scout", Kind: botstore.KindChat, Approver: botstore.Owner}
	if spec.Bot == nil || !reflect.DeepEqual(*spec.Bot, want) {
		t.Fatalf("bot = %+v", spec.Bot)
	}
	if through := HomeSpec(b, "/p", "grp_seo"); through.Bot == nil || through.Bot.Group != "grp_seo" {
		t.Fatalf("opened through a group = %+v", through.Bot)
	}
}

func TestABotOfNoProjectOpensItsHomeChatInItsOwnFolder(t *testing.T) {
	state := filepath.Join(t.TempDir(), "state")
	l := &Launcher{Bots: Bots{Store: botstore.Open(dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db")), state, nil)}} // no registry: no project is listed
	if got, want := l.BotFolder(botstore.Bot{ID: "bot_seo", Name: "SEO watcher"}), botstore.BotDir(state, "bot_seo"); got != want {
		t.Fatalf("folder = %q, want %q", got, want)
	}
	if got, want := l.BotFolder(botstore.Bot{ID: "bot_gone", Name: "Gone", Project: "p_not_listed"}), botstore.BotDir(state, "bot_gone"); got != want {
		t.Fatalf("a project no longer listed = %q, want %q", got, want)
	}
}
