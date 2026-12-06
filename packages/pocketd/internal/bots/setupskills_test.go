package bots

import (
	"regexp"
	"strings"
	"testing"
)

// The first-run rules point at a skill the plugin ships, and that skill walks the same steps with the same tools.
func TestTheFirstRunRulesPointAtTheBotSetupSkillThePluginShips(t *testing.T) {
	if !strings.Contains(FirstRunRules(), "`"+Plugin+":bot-setup`") {
		t.Fatalf("first-run rules don't name %s:bot-setup", Plugin)
	}
	text := skill(t, "bot-setup")
	for _, want := range []string{"## 1. Greet", "## 2. One small real piece of work", "## 3. Proposals", "## 4. A group", "## 5. Rewrite your soul",
		"`bot_setup_done`", "`propose_skill`", "`propose_group`", "`schedule_task`", "`" + Plugin + ":write-a-skill`", "saved paused", "Connectors tab", "MEMORY.md"} {
		if !strings.Contains(text, want) {
			t.Errorf("bot-setup lacks %q", want)
		}
	}
}

// write-a-skill drafts through propose_skill, never in skills/, and tells the owner the skill waits for approval.
func TestWriteASkillDraftsThroughProposeSkillAndWaitsForTheOwner(t *testing.T) {
	text := skill(t, "write-a-skill")
	for _, want := range []string{"`propose_skill`", "read-only", "waits for their approval", "`bot-skills:<name>`", "Use when", "MEMORY.md", "No secrets"} {
		if !strings.Contains(text, want) {
			t.Errorf("write-a-skill lacks %q", want)
		}
	}
}

// Both skills serve any bot: they speak of the owner, and name no Software house role.
func TestTheSetupSkillsSpeakToAnyBot(t *testing.T) {
	for _, name := range []string{"bot-setup", "write-a-skill"} {
		text := skill(t, name)
		for _, w := range []*regexp.Regexp{clientWord, devWord, pmWord, hireWord} {
			if m := w.FindString(text); m != "" {
				t.Errorf("%s says %q", name, m)
			}
		}
		if !strings.Contains(text, "owner") {
			t.Errorf("%s never names the owner", name)
		}
	}
}
