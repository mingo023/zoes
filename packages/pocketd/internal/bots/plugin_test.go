package bots

import (
	"encoding/json"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// A bot is its folder and its preamble, not a plugin agent: the plugin ships no agents/ folder, so no session can
// start as --agent software-house:<role>.
func TestThePluginShipsNoAgentFiles(t *testing.T) {
	if _, err := fs.Stat(embedded, "plugin/agents"); !errors.Is(err, fs.ErrNotExist) {
		t.Fatalf("plugin/agents: %v, want it gone", err)
	}
}

// The guard's hook matches every tool, so its folder and token-read rules also cover Read, Grep, Glob and MCP tools.
func TestTheGuardRunsBeforeEveryTool(t *testing.T) {
	dir, err := Extract(t.TempDir(), "guard")
	if err != nil {
		t.Fatal(err)
	}
	raw, err := os.ReadFile(filepath.Join(dir, hooksFile))
	if err != nil {
		t.Fatal(err)
	}
	var hooks struct {
		Hooks map[string][]struct{ Matcher string }
	}
	if err := json.Unmarshal(raw, &hooks); err != nil {
		t.Fatal(err)
	}
	if pre := hooks.Hooks["PreToolUse"]; len(pre) != 1 || pre[0].Matcher != "*" {
		t.Fatalf("%s", raw)
	}
}

// The plugin keeps its name, so skills stay software-house:<skill>, and says it holds shared skills and the guard,
// not a team of agents.
func TestThePluginDescribesSharedSkillsNotATeam(t *testing.T) {
	raw, err := embedded.ReadFile("plugin/.claude-plugin/plugin.json")
	if err != nil {
		t.Fatal(err)
	}
	var m struct{ Name, Description string }
	if err := json.Unmarshal(raw, &m); err != nil {
		t.Fatal(err)
	}
	if m.Name != Plugin {
		t.Errorf("plugin named %q, want %q", m.Name, Plugin)
	}
	if !strings.Contains(m.Description, "shared skills") || strings.Contains(m.Description, "Devs") {
		t.Errorf("description %q", m.Description)
	}
}
