package bots

import (
	"bytes"
	"encoding/json"
	"io/fs"
	"os"
	"path/filepath"
	"reflect"
	"regexp"
	"slices"
	"strings"
	"testing"

	"pocketd/internal/botstore"
	"pocketd/internal/statedb/dbtest"
)

// The Software house is five members led by the PM, on today's models, at Full access, in App identity. No member
// is a Dev: code is worker work.
func TestTheSoftwareHouseTemplateMakesFiveMembersLedByThePM(t *testing.T) {
	tpl, err := Builtin(SoftwareHouse)
	if err != nil {
		t.Fatal(err)
	}
	if tpl.ID != SoftwareHouse || tpl.Name != "Software house" || tpl.Identity != botstore.IdentityApp {
		t.Fatalf("id %q name %q identity %q", tpl.ID, tpl.Name, tpl.Identity)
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
		if bytes.Contains(m.Soul, []byte("lead your group")) || bytes.Contains(m.Soul, []byte("preamble")) {
			t.Errorf("%s still leads a group from its preamble", m.Key)
		}
	}
	for _, want := range []string{"`delegate_task`", `"bot": "Tech Lead"`, "no `bot`", "Never ask for a token", "the group's settings", "ANYWHERE_BOTS_GITHUB_IDENTITY", "`list_bots`"} {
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

// userTemplate is a saved group: two members, one approved skill, a connector name and a
// paused weekly check.
func userTemplate(id string) botstore.Template {
	return botstore.Template{ID: id, Name: "SEO desk", Description: "Watches a site's search ranking.",
		Identity: botstore.IdentityApp,
		Members: []botstore.TemplateMember{
			{Key: "seo", Name: "SEO", Model: "sonnet", Access: "edits", Tools: []string{"Read", "WebFetch"},
				DisallowedTools: []string{"Bash"}, Soul: []byte("I watch rankings.\n"),
				Skills:     map[string][]byte{"audit/SKILL.md": []byte("---\nname: audit\n---\nCheck titles.\n")},
				Connectors: []string{"search-console"},
				Automations: []botstore.TemplateAutomation{{Name: "Weekly check", Prompt: "Check the ranking.", Provider: "claude",
					Schedule: json.RawMessage(`{"kind":"days","days":[1],"time":"09:00"}`)}}},
			{Key: "content", Name: "Content", Access: "ask", Soul: []byte("I write posts.\n"), Skills: map[string][]byte{}},
		}}
}

// A template written to a folder reads back as it was saved, and the folder holds no NOTES.md.
func TestATemplateWrittenToAFolderReadsBackAsItWasSaved(t *testing.T) {
	dir := filepath.Join(t.TempDir(), "templates", "tpl_abcdefghijklmnop")
	want := userTemplate("tpl_abcdefghijklmnop")
	if err := Write(dir, want); err != nil {
		t.Fatal(err)
	}
	got, err := ReadDir(dir)
	if err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("read back\n%+v\nwant\n%+v", got, want)
	}
	if _, err := os.Stat(filepath.Join(dir, "NOTES.md")); !os.IsNotExist(err) {
		t.Fatalf("a saved template has a NOTES.md: %v", err)
	}
	if err := Write(dir, want); err == nil {
		t.Fatal("wrote over a saved template")
	}
	if left, _ := filepath.Glob(filepath.Join(filepath.Dir(dir), ".save-*")); len(left) != 0 {
		t.Fatalf("left %v", left)
	}
}

// Only a folder named as a saved template's id reads, and Write refuses a folder its template isn't named for.
func TestAUserTemplateIsReadOnlyFromAFolderNamedAsASavedTemplatesID(t *testing.T) {
	root := t.TempDir()
	for _, id := range []string{"software-house", "tpl_ABCDEFGHIJKLMNOP", "tpl_short", "../tpl_abcdefghijklmnop"} {
		if _, err := ReadDir(filepath.Join(root, id)); err == nil {
			t.Errorf("ReadDir(%q) read", id)
		}
	}
	if err := Write(filepath.Join(root, "tpl_abcdefghijklmnop"), userTemplate("tpl_qrstuvwxyz234567")); err == nil {
		t.Fatal("wrote a template into another id's folder")
	}
	bad := userTemplate("tpl_abcdefghijklmnop")
	bad.Members[0].Skills = map[string][]byte{"../escape/SKILL.md": []byte("x")}
	if err := Write(filepath.Join(root, "tpl_abcdefghijklmnop"), bad); err == nil {
		t.Fatal("wrote a skill outside its member's folder")
	}
	if entries, _ := os.ReadDir(root); len(entries) != 0 {
		t.Fatalf("left %v", entries)
	}
}

// pocketd ships one template, the Software house; it says what it does, and its PM asks for Jira.
func TestTheBuiltinsAreTheSoftwareHouseWhichSaysWhatItDoesAndAsksForJira(t *testing.T) {
	ts, err := Builtins()
	if err != nil {
		t.Fatal(err)
	}
	if len(ts) != 1 || ts[0].ID != SoftwareHouse {
		t.Fatalf("builtins = %+v", ts)
	}
	if ts[0].Description == "" || !slices.Equal(ts[0].Members[0].Connectors, []string{"jira"}) {
		t.Fatalf("description %q, pm connectors %v", ts[0].Description, ts[0].Members[0].Connectors)
	}
}

// A group with memory and notes, saved as a template, has neither; it lists after the built-ins and reads back by id.
func TestAGroupSavedAsATemplateHasNoMemoryOrNotesAndListsAfterTheBuiltins(t *testing.T) {
	state := t.TempDir()
	s := botstore.Open(dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db")), state, os.RemoveAll)
	seo, err := s.CreateBot(botstore.Bot{Name: "SEO"}, []byte("I watch rankings."), nil, 1)
	if err != nil {
		t.Fatal(err)
	}
	content, err := s.CreateBot(botstore.Bot{Name: "Content"}, []byte("I write posts."), nil, 1)
	if err != nil {
		t.Fatal(err)
	}
	g, err := s.CreateGroup(botstore.Group{Name: "Marketing"}, []string{seo.ID, content.ID}, 2)
	if err != nil {
		t.Fatal(err)
	}
	for _, p := range []string{filepath.Join(botstore.BotDir(state, seo.ID), "MEMORY.md"), filepath.Join(botstore.GroupDir(state, g), "NOTES.md")} {
		if err := os.WriteFile(p, []byte("The site is example.com."), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	tpl, _, err := s.TemplateOf(g.ID)
	if err != nil {
		t.Fatal(err)
	}
	id, err := Save(s, tpl, " Marketing kit ", 3)
	if err != nil {
		t.Fatal(err)
	}

	dir := filepath.Join(state, "templates", id)
	var files []string
	filepath.WalkDir(dir, func(p string, d fs.DirEntry, err error) error {
		if err == nil && !d.IsDir() {
			rel, _ := filepath.Rel(dir, p)
			files = append(files, filepath.ToSlash(rel))
			if b, _ := os.ReadFile(p); bytes.Contains(b, []byte("example.com")) {
				t.Errorf("%s carries the group's memory or notes", rel)
			}
		}
		return nil
	})
	slices.Sort(files)
	if want := []string{"members/content/SOUL.md", "members/seo/SOUL.md", "template.json"}; !slices.Equal(files, want) {
		t.Fatalf("files %v, want %v", files, want)
	}

	ts, err := List(s)
	if err != nil {
		t.Fatal(err)
	}
	if len(ts) != 2 || ts[0].ID != SoftwareHouse || ts[1].ID != id || ts[1].Name != "Marketing kit" {
		t.Fatalf("list = %+v", ts)
	}
	got, err := Find(s, id)
	if err != nil || string(got.Members[1].Soul) != "I write posts." || got.Notes != nil {
		t.Fatalf("find = %+v, %v", got, err)
	}
	if _, err := Find(s, SoftwareHouse); err != nil {
		t.Fatal(err)
	}
	if _, err := Find(s, "tpl_aaaaaaaaaaaaaaaa"); err == nil {
		t.Fatal("found a template nobody saved")
	}
	if err := s.DeleteTemplate(id); err != nil {
		t.Fatal(err)
	}
	if ts, _ := List(s); len(ts) != 1 {
		t.Fatalf("list after delete = %+v", ts)
	}
}
