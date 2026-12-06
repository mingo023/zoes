package bots

import (
	"regexp"
	"strings"
	"testing"
)

// skill is the text of one embedded plugin skill, as a bot loads it.
func skill(t *testing.T, name string) string {
	t.Helper()
	raw, err := embedded.ReadFile("plugin/skills/" + name + "/SKILL.md")
	if err != nil {
		t.Fatal(err)
	}
	return string(raw)
}

var (
	hireWord   = regexp.MustCompile(`(?i)\bhir(e|es|ed|ing)\b`)
	clientWord = regexp.MustCompile(`(?i)\bclients?\b`)
	devWord    = regexp.MustCompile(`\bDevs?\b`)
)

// Any bot hands work to any other by name: the process names no group membership refusal and no loop refusal.
func TestTheProcessHandsWorkToAnyBotByNameAndRepoWorkToWorkers(t *testing.T) {
	text := skill(t, "agency-process")
	for _, want := range []string{
		`"bot": "Tech Lead"`,
		"no `bot`",
		"anywhere_thread_wait",
		"ANYWHERE_BOTS_GITHUB_IDENTITY",
		"group folder",
	} {
		if !strings.Contains(text, want) {
			t.Errorf("agency-process lacks %q", want)
		}
	}
	for _, gone := range []string{"team folder", `"bot": "dev"`, "`dev`", "not_a_member", "chain_loop", "propose_group"} {
		if strings.Contains(strings.ToLower(text), strings.ToLower(gone)) {
			t.Errorf("agency-process still says %q", gone)
		}
	}
	if m := hireWord.FindString(text); m != "" {
		t.Errorf("agency-process still hires bots: %q", m)
	}
	if m := devWord.FindString(text); m != "" {
		t.Errorf("agency-process still names a Dev role: %q", m)
	}
	if n := len(clientWord.FindAllString(text, -1)); n > 1 {
		t.Errorf("agency-process says client %d times; it speaks of the owner and names the souls' word once", n)
	}
}

var pmWord = regexp.MustCompile(`\bPM\b`)

func TestTheSharedSkillsSpeakOfTheOwnerAndTheGroupFolder(t *testing.T) {
	for _, name := range []string{"spec", "qa-report", "mockups"} {
		text := skill(t, name)
		if !strings.Contains(text, "group folder") {
			t.Errorf("%s does not name the group folder", name)
		}
		if strings.Contains(strings.ToLower(text), "team folder") {
			t.Errorf("%s still says team folder", name)
		}
		for _, w := range []*regexp.Regexp{clientWord, devWord, pmWord, hireWord} {
			if m := w.FindString(text); m != "" {
				t.Errorf("%s still says %q", name, m)
			}
		}
	}
}
