package bots

import (
	"bytes"
	"regexp"
	"slices"
	"strings"
	"testing"

	"pocketd/internal/botstore"
)

// The Software house is five members led by the PM, on today's models, at Full access, in App identity. No member
// is a Dev: code is worker work.
func TestTheSoftwareHouseTemplateMakesFiveMembersLedByThePM(t *testing.T) {
	tpl, err := Builtin(SoftwareHouse)
	if err != nil {
		t.Fatal(err)
	}
	if tpl.ID != SoftwareHouse || tpl.Name != "Software house" || tpl.Lead != "pm" || tpl.Identity != botstore.IdentityApp {
		t.Fatalf("id %q name %q lead %q identity %q", tpl.ID, tpl.Name, tpl.Lead, tpl.Identity)
	}
	var keys, names, models []string
	for _, m := range tpl.Members {
		keys, names, models = append(keys, m.Key), append(names, m.Name), append(models, m.Model)
		if m.Access != "full" || m.Tools != nil || len(m.DisallowedTools) != 0 || m.Effort != "" {
			t.Errorf("%s: access %q tools %v disallowed %v effort %q", m.Key, m.Access, m.Tools, m.DisallowedTools, m.Effort)
		}
	}
	if want := []string{"pm", "tech-lead", "designer", "qa", "devops"}; !slices.Equal(keys, want) {
		t.Errorf("keys %v, want %v", keys, want)
	}
	if want := []string{"PM", "Tech Lead", "Designer", "QA", "DevOps"}; !slices.Equal(names, want) {
		t.Errorf("names %v, want %v", names, want)
	}
	if want := []string{"opus", "opus", "opus", "sonnet", "sonnet"}; !slices.Equal(models, want) {
		t.Errorf("models %v, want %v", models, want)
	}
}

// Every soul is plain text that opens with who the bot is: no frontmatter, which could carry tools or a model.
func TestEverySoftwareHouseSoulOpensWithWhoTheBotIsAndHasNoFrontmatter(t *testing.T) {
	tpl, err := Builtin(SoftwareHouse)
	if err != nil {
		t.Fatal(err)
	}
	for _, m := range tpl.Members {
		first, _, _ := strings.Cut(string(m.Soul), "\n")
		if !strings.HasPrefix(first, "You are the "+m.Name+" of an Anywhere Software house") {
			t.Errorf("%s: first line %q", m.Key, first)
		}
		if bytes.HasPrefix(m.Soul, []byte("---")) {
			t.Errorf("%s: SOUL.md has frontmatter", m.Key)
		}
	}
}

// The souls hand work to existing members by name and send code to workers; nobody hires, and the folder is the
// group's. The PM never asks for a token and points at the group's settings for the GitHub identity.
func TestTheSoftwareHouseSoulsHandWorkToMembersAndNeverHire(t *testing.T) {
	tpl, err := Builtin(SoftwareHouse)
	if err != nil {
		t.Fatal(err)
	}
	hire := regexp.MustCompile(`(?i)\bhir(e|es|ed|ing)\b`)
	souls := map[string]string{}
	for _, m := range tpl.Members {
		souls[m.Key] = string(m.Soul)
		if loc := hire.FindIndex(m.Soul); loc != nil {
			t.Errorf("%s says %q", m.Key, m.Soul[loc[0]:loc[1]])
		}
		if bytes.Contains(m.Soul, []byte("team folder")) {
			t.Errorf("%s still names the team folder", m.Key)
		}
	}
	for _, want := range []string{"`delegate_task`", `"bot": "Tech Lead"`, "no `bot`", "Never ask for a token", "the group's settings", "ANYWHERE_BOTS_GITHUB_IDENTITY"} {
		if !strings.Contains(souls["pm"], want) {
			t.Errorf("the PM's soul lacks %q", want)
		}
	}
	for _, key := range []string{"tech-lead", "devops"} {
		if !strings.Contains(souls[key], "anywhere_thread_wait") {
			t.Errorf("%s does not wait for its workers", key)
		}
	}
	if strings.Contains(souls["tech-lead"], "--approve") && !strings.Contains(souls["tech-lead"], "Never `--approve`") {
		t.Error("the Tech Lead approves with --approve")
	}
}

// A new group's NOTES.md starts as a Team's did.
func TestTheSoftwareHouseNotesSeedIsTheTeamsNotes(t *testing.T) {
	tpl, err := Builtin(SoftwareHouse)
	if err != nil {
		t.Fatal(err)
	}
	if want := "# Notes\n\nThe PM's memory of this client and project: preferences, decisions, environments. Never secrets.\n"; string(tpl.Notes) != want {
		t.Fatalf("notes %q", tpl.Notes)
	}
}

// Only a template embedded in pocketd loads, by its exact id; nothing reads outside templates/.
func TestOnlyABuiltinTemplateLoads(t *testing.T) {
	for _, id := range []string{"", "nope", "../plugin", "Software-House", "software-house/members", "software-house/"} {
		if _, err := Builtin(id); err == nil {
			t.Errorf("Builtin(%q) loaded", id)
		}
	}
}
