package botstore

import (
	"os"
	"path/filepath"
	"reflect"
	"testing"
)

// softwareHouse is a template shaped like the shipped one: five members, the PM leading.
func softwareHouse() Template {
	m := func(key, name string) TemplateMember {
		return TemplateMember{Key: key, Name: name, Access: "full", Soul: []byte("I am the " + key + ".")}
	}
	pm, tl := m("pm", "PM"), m("tech-lead", "Tech Lead")
	pm.Skills = map[string][]byte{"agency-process/SKILL.md": []byte("# Process")}
	tl.Model, tl.Tools = "opus", []string{"Read", "Bash"}
	return Template{ID: "software-house", Name: "Software house", Lead: "pm", Identity: "app", Notes: []byte("# Notes\n"),
		Members: []TemplateMember{pm, tl, m("designer", "Designer"), m("qa", "QA"), m("devops", "DevOps")}}
}

func keys(bs []Bot) []string {
	var out []string
	for _, b := range bs {
		out = append(out, b.TemplateKey)
	}
	return out
}

// A group from a template has one bot per member, in order, the PM as lead, and every folder seeded.
func TestAGroupFromATemplateHasOneBotPerMemberAndItsLead(t *testing.T) {
	f := newStore(t)
	g, made, err := f.s.CreateFromTemplate(softwareHouse(), "team-a", "p1", 7)
	if err != nil {
		t.Fatal(err)
	}
	if g.Folder != "teams/team-a" || g.Template != "software-house" || g.Name != "Software house" || g.GitHubIdentity != "app" || g.LeadBot != made[0].ID {
		t.Fatalf("%+v", g)
	}
	ms, _ := f.s.Members("team-a")
	if !reflect.DeepEqual(ms, made) || !reflect.DeepEqual(keys(ms), []string{"pm", "tech-lead", "designer", "qa", "devops"}) {
		t.Fatalf("%+v", ms)
	}
	if tl := ms[1]; tl.Name != "Tech Lead" || tl.Model != "opus" || !reflect.DeepEqual(tl.Tools, []string{"Read", "Bash"}) ||
		tl.Access != "full" || tl.Project != "p1" || !tl.FirstRun || tl.Template != "software-house" {
		t.Fatalf("%+v", tl)
	}
	for _, b := range ms {
		if soul, _ := os.ReadFile(filepath.Join(BotDir(f.state, b.ID), "SOUL.md")); string(soul) != "I am the "+b.TemplateKey+"." {
			t.Errorf("%s: %q", b.TemplateKey, soul)
		}
	}
	if _, err := os.Stat(filepath.Join(SkillsDir(f.state, made[0].ID), "agency-process", "SKILL.md")); err != nil {
		t.Fatal(err)
	}
	if notes, _ := os.ReadFile(filepath.Join(f.state, "teams", "team-a", "NOTES.md")); string(notes) != "# Notes\n" {
		t.Fatalf("%q", notes)
	}
}

// A second group from the template names its bots after the first's.
func TestASecondGroupFromTheTemplateNamesItsBotsAfterTheFirst(t *testing.T) {
	f := newStore(t)
	f.s.CreateFromTemplate(softwareHouse(), "team-a", "p1", 7)
	_, made, err := f.s.CreateFromTemplate(softwareHouse(), "", "p2", 8)
	if err != nil {
		t.Fatal(err)
	}
	if got := names(made); !reflect.DeepEqual(got, []string{"PM 2", "Tech Lead 2", "Designer 2", "QA 2", "DevOps 2"}) {
		t.Fatal(got)
	}
}

// A template whose lead is no member is refused and leaves no row and no folder.
func TestATemplateWithNoLeadMemberMakesNothing(t *testing.T) {
	f := newStore(t)
	tpl := softwareHouse()
	tpl.Lead = "boss"
	if _, _, err := f.s.CreateFromTemplate(tpl, "team-a", "p1", 7); err == nil {
		t.Fatal("made a group with no lead")
	}
	if bs, _ := f.s.Bots(); len(bs) != 0 {
		t.Fatal(names(bs))
	}
	if gs, _ := f.s.Groups(); len(gs) != 0 {
		t.Fatalf("%+v", gs)
	}
	if entries, _ := os.ReadDir(f.state); len(entries) != 0 {
		t.Fatalf("left %v", entries)
	}
}
