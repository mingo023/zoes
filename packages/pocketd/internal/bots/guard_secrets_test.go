package bots

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"pocketd/internal/botstore"
)

func TestNoBotReadsPocketdsSecretsFileOrARunsMCPConfig(t *testing.T) {
	state := filepath.Join(t.TempDir(), "state")
	bot := botstore.BotDir(state, "bot_tl")
	for _, d := range []string{filepath.Join(state, "mcp"), bot} {
		if err := os.MkdirAll(d, 0o700); err != nil {
			t.Fatal(err)
		}
	}
	for _, f := range []string{filepath.Join(state, "secrets.json"), filepath.Join(state, "mcp", "t1.json"), filepath.Join(bot, "SOUL.md")} {
		if err := os.WriteFile(f, []byte("{}"), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	SecretsUnder(state)
	t.Cleanup(func() { SecretsUnder("") })
	s := ghSession(botstore.IdentityApp, botstore.KindChat)
	s.Writable = []string{bot}

	for _, cmd := range []string{
		"cat " + filepath.Join(state, "secrets.json"),
		"cat ../../secrets.json",
		"jq . " + filepath.Join(state, "mcp", "t1.json"),
		"grep -r Bearer " + state,
	} {
		if why := ghBash(s, bot, cmd); !strings.Contains(why, denyTokenRead) {
			t.Errorf("%s = %q, want denied as a token read", cmd, why)
		}
	}
	if why := ghTool(s, bot, "Read", map[string]string{"file_path": filepath.Join(state, "mcp", "t1.json")}); !strings.Contains(why, denyTokenRead) {
		t.Errorf("Read of a run's MCP config = %q, want denied", why)
	}
	for _, cmd := range []string{"cat SOUL.md", "grep -r soul ."} {
		if why := ghBash(s, bot, cmd); why != "" {
			t.Errorf("%s in its own folder = %q, want let through", cmd, why)
		}
	}
}
