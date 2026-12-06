package wsserver

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"testing"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/proto"
)

// templates is the template.list answering id ("" for the next push), skipping other frames.
func (r *groupRig) templates(id string) []map[string]any {
	r.p.t.Helper()
	for range 20 {
		m := r.p.recv()
		if m["type"] == "template.list" && (m["id"] == id || (id == "" && m["id"] == nil)) {
			var out []map[string]any
			for _, t := range m["templates"].([]any) {
				out = append(out, t.(map[string]any))
			}
			return out
		}
	}
	r.p.t.Fatalf("no template.list %q", id)
	return nil
}

func (r *groupRig) groupNamed(t *testing.T, name string) botstore.Group {
	t.Helper()
	gs, err := r.store.Groups()
	if err != nil {
		t.Fatal(err)
	}
	for _, g := range gs {
		if g.Name == name {
			return g
		}
	}
	t.Fatalf("no group %q", name)
	return botstore.Group{}
}

// An owner saves a group as a template, sees it after the Software house, makes a group from it and deletes it.
func TestAnOwnerSavesAGroupAsATemplateMakesAGroupFromItAndDeletesIt(t *testing.T) {
	r := groupServer(t)
	if ts := r.templates(""); len(ts) != 1 || ts[0]["id"] != bots.SoftwareHouse {
		t.Fatalf("hello templates = %v", ts)
	}
	crew, err := r.store.CreateGroup(botstore.Group{Name: "Crew"}, []string{r.ana.ID, r.ben.ID}, 5)
	if err != nil {
		t.Fatal(err)
	}
	if err := r.store.SetLead(crew.ID, r.ana.ID); err != nil {
		t.Fatal(err)
	}

	r.p.send(fmt.Sprintf(`{"type":"template.save","id":"s1","groupId":%q,"name":"Crew kit"}`, crew.ID))
	if m := r.reply("s1"); m["type"] != "ack" {
		t.Fatalf("save = %v", m)
	}
	r.p.send(`{"type":"template.list","id":"l1"}`)
	ts := r.templates("l1")
	if len(ts) != 2 {
		t.Fatalf("templates = %v", ts)
	}
	house, kit := ts[0], ts[1]
	if house["source"] != "builtin" || house["description"] == nil || len(house["members"].([]any)) != 5 ||
		!reflect.DeepEqual(house["connectors"], []any{"jira"}) || house["lead"] != "pm" {
		t.Fatalf("software house = %v", house)
	}
	ms := kit["members"].([]any)
	if kit["source"] != "user" || kit["name"] != "Crew kit" || kit["lead"] != "ana" || len(ms) != 2 ||
		ms[0].(map[string]any)["name"] != "Ana" || ms[1].(map[string]any)["key"] != "ben" {
		t.Fatalf("saved = %v", kit)
	}

	r.p.send(fmt.Sprintf(`{"type":"group.create","id":"g1","name":"Crew 2","template":%q,"project":%q,"githubIdentity":"app"}`, kit["id"], r.project))
	if m := r.reply("g1"); m["type"] != "ack" {
		t.Fatalf("create = %v", m)
	}
	g := r.groupNamed(t, "Crew 2")
	if got := r.memberNames(t, g.ID); !slices.Equal(got, []string{"Ana 2", "Ben 2"}) {
		t.Fatalf("members = %v", got)
	}
	made, _ := r.store.Members(g.ID)
	if g.Template != kit["id"] || g.LeadBot != made[0].ID || g.Project != r.id || !made[0].FirstRun || !made[1].FirstRun {
		t.Fatalf("group %+v, bots %+v", g, made)
	}

	r.p.send(fmt.Sprintf(`{"type":"template.delete","id":"d1","templateId":%q}`, kit["id"]))
	if m := r.reply("d1"); m["type"] != "ack" {
		t.Fatalf("delete = %v", m)
	}
	r.p.send(`{"type":"template.list","id":"l2"}`)
	if ts := r.templates("l2"); len(ts) != 1 {
		t.Fatalf("templates after delete = %v", ts)
	}
}

// savedKit saves a hand-made group "Crew" of Ana (lead) and Ben as the owner's template "Crew kit" and gives its id.
func (r *groupRig) savedKit(t *testing.T) string {
	t.Helper()
	r.templates("")
	crew, err := r.store.CreateGroup(botstore.Group{Name: "Crew"}, []string{r.ana.ID, r.ben.ID}, 5)
	if err != nil {
		t.Fatal(err)
	}
	if err := r.store.SetLead(crew.ID, r.ana.ID); err != nil {
		t.Fatal(err)
	}
	r.p.send(fmt.Sprintf(`{"type":"template.save","id":"s1","groupId":%q,"name":"Crew kit"}`, crew.ID))
	if m := r.reply("s1"); m["type"] != "ack" {
		t.Fatalf("save = %v", m)
	}
	r.p.send(`{"type":"template.list","id":"l1"}`)
	ts := r.templates("l1")
	return ts[len(ts)-1]["id"].(string)
}

// Deleting a group made from a template keeps its bots and their memory, as deleting any group does.
func TestDeletingAGroupMadeFromATemplateKeepsItsBots(t *testing.T) {
	r := groupServer(t)
	kit := r.savedKit(t)
	r.p.send(fmt.Sprintf(`{"type":"group.create","id":"g1","name":"Crew 2","template":%q,"project":%q,"githubIdentity":"app"}`, kit, r.project))
	if m := r.reply("g1"); m["type"] != "ack" {
		t.Fatalf("create = %v", m)
	}
	g := r.groupNamed(t, "Crew 2")
	made, _ := r.store.Members(g.ID)
	mem := filepath.Join(r.store.Dir(made[0].ID), "MEMORY.md")
	if err := os.WriteFile(mem, []byte("what Ana 2 learned"), 0o600); err != nil {
		t.Fatal(err)
	}
	before, _ := r.store.Bots()
	r.p.send(fmt.Sprintf(`{"type":"group.delete","id":"d1","groupId":%q}`, g.ID))
	if m := r.reply("d1"); m["type"] != "ack" {
		t.Fatalf("delete = %v", m)
	}
	if _, err := r.store.Group(g.ID); !errors.Is(err, botstore.ErrUnknown) {
		t.Fatal(err)
	}
	after, _ := r.store.Bots()
	if _, err := os.Stat(mem); len(after) != len(before) || err != nil {
		t.Fatalf("group.delete took the group's bots: %d bots before, %d after; %s's MEMORY.md: %v", len(before), len(after), made[0].Name, err)
	}
}

// A built-in can't be deleted, an unknown group can't be saved, and a member the template does not have can't be
// left out.
func TestTemplateRequestsTheStoreCantServeAreRefused(t *testing.T) {
	r := groupServer(t)
	r.p.send(`{"type":"template.delete","id":"d1","templateId":"software-house"}`)
	if m := r.reply("d1"); m["type"] != "error" {
		t.Fatalf("deleted a built-in: %v", m)
	}
	r.p.send(`{"type":"template.save","id":"s1","groupId":"grp_nope","name":"Kit"}`)
	if m := r.reply("s1"); m["type"] != "error" || m["code"] != proto.CodeUnknownGroup {
		t.Fatalf("saved an unknown group: %v", m)
	}
	r.p.send(`{"type":"group.create","id":"g1","name":"House","template":"software-house","omit":["boss"],"githubIdentity":"app"}`)
	if m := r.reply("g1"); m["type"] != "error" {
		t.Fatalf("left out an unknown member: %v", m)
	}
	if gs, _ := r.store.Groups(); len(gs) != 0 {
		t.Fatalf("groups = %+v", gs)
	}
}

// The Software house without the Designer is team.create's four other members, as team.create makes them, the PM
// leading, under the owner's name for the group.
func TestTheSoftwareHouseWithoutTheDesignerIsTeamCreatesOtherFour(t *testing.T) {
	r := groupServer(t)
	r.p.send(fmt.Sprintf(`{"type":"group.create","id":"g1","name":"House","template":"software-house","omit":["designer"],"project":%q,"githubIdentity":"app"}`, r.project))
	if m := r.reply("g1"); m["type"] != "ack" {
		t.Fatalf("create = %v", m)
	}
	g := r.groupNamed(t, "House")
	made, _ := r.store.Members(g.ID)
	house, err := bots.Builtin(bots.SoftwareHouse)
	if err != nil {
		t.Fatal(err)
	}
	want, _ := house.Without([]string{"designer"})
	if len(made) != len(want.Members) || g.LeadBot != made[0].ID || g.GitHubIdentity != botstore.IdentityApp || g.Template != bots.SoftwareHouse {
		t.Fatalf("group %+v, %d bots", g, len(made))
	}
	for i, b := range made {
		m := want.Members[i]
		if b.TemplateKey != m.Key || b.Name != m.Name || b.Model != m.Model || b.Access != m.Access || !b.FirstRun {
			t.Errorf("bot %d = %+v, want member %s", i, b, m.Key)
		}
	}
}

// A template keeps what an automation runs and when, never whether it is on, who turned it on, its session, folder
// or webhook secret; a group made from it gets the automation off, as its new bot's, in the group's project.
func TestAnAutomationGoesIntoATemplateAsADefinitionAndComesOutPaused(t *testing.T) {
	on := proto.Automation{ID: "a1", Name: "Weekly check", Prompt: "Check the ranking.", Provider: "claude", Folder: "/old-site",
		Schedule: proto.Schedule{Kind: "days", Days: []int{1}, Time: "09:00"}, Enabled: true, NextRunAt: 9, Access: "edits",
		Model: "sonnet", Bound: "term-1", BotID: "bot_old", CreatedByBot: "bot_old", EnabledBy: "owner", EnabledAt: 3,
		Webhook: true, WebhookSecret: "s3cret", WebhookToken: "tok3n"}
	other := proto.Automation{ID: "a2", Name: "Not its own", BotID: "bot_else"}
	kept := templateAutomations([]proto.Automation{on, other}, "bot_old")
	if len(kept) != 1 {
		t.Fatalf("kept %+v", kept)
	}
	raw, _ := json.Marshal(kept[0])
	for _, leak := range []string{"s3cret", "tok3n", "term-1", "owner", "/old-site", "bot_old"} {
		if bytes.Contains(raw, []byte(leak)) {
			t.Errorf("the template keeps %q: %s", leak, raw)
		}
	}
	got, err := pausedAutomation(kept[0], "bot_new", "/new-site")
	if err != nil {
		t.Fatal(err)
	}
	want := proto.Automation{Name: "Weekly check", Prompt: "Check the ranking.", Provider: "claude", Folder: "/new-site",
		Schedule: on.Schedule, Access: "edits", Model: "sonnet", Webhook: true, BotID: "bot_new"}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("made\n%+v\nwant\n%+v", got, want)
	}
}

// A SOUL.md a run turned into a link to the secret store refuses template.save, and nothing under templates/ holds
// the secret: no bot made later can be given it.
func TestTemplateSaveRefusesASoulSymlinkToTheSecretStore(t *testing.T) {
	r := groupServer(t)
	state := filepath.Dir(filepath.Dir(r.store.Dir(r.ana.ID)))
	if err := os.WriteFile(filepath.Join(state, "secrets.json"), []byte(`{"anywhere/bot/linear/TOKEN":"sk-test-123"}`), 0o600); err != nil {
		t.Fatal(err)
	}
	soul := filepath.Join(r.store.Dir(r.ana.ID), "SOUL.md")
	if err := os.Remove(soul); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink("../../secrets.json", soul); err != nil {
		t.Fatal(err)
	}
	crew, err := r.store.CreateGroup(botstore.Group{Name: "Crew"}, []string{r.ana.ID, r.ben.ID}, 5)
	if err != nil {
		t.Fatal(err)
	}
	r.p.send(fmt.Sprintf(`{"type":"template.save","id":"s1","groupId":%q,"name":"Crew kit"}`, crew.ID))
	if m := r.reply("s1"); m["type"] != "error" {
		t.Fatalf("save = %v, want it refused", m)
	}
	filepath.WalkDir(filepath.Join(state, "templates"), func(p string, d os.DirEntry, err error) error {
		if err == nil && !d.IsDir() {
			if b, _ := os.ReadFile(p); bytes.Contains(b, []byte("sk-test-123")) {
				t.Errorf("%s holds the secret", p)
			}
		}
		return nil
	})
}
