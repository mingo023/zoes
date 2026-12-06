package botstore

import (
	"io/fs"
	"os"
	"path/filepath"
	"reflect"
	"testing"
)

// team0181 is a Team as 009 copies it from 0.1.81's teams table, with the folder and notes it had.
func team0181(t *testing.T, f *fixture) {
	t.Helper()
	if _, err := f.db.Exec(`INSERT INTO bot_groups (id, name, project_id, template, folder, pm, terminal, created_at, position)
VALUES ('team-a', 'Software house', 'p1', 'software-house', 'teams/team-a', 'agent-1', 'term-1', 3, 0)`); err != nil {
		t.Fatal(err)
	}
	dir := filepath.Join(f.state, "teams", "team-a")
	os.MkdirAll(filepath.Join(dir, "requests"), 0o700)
	os.WriteFile(filepath.Join(dir, "NOTES.md"), []byte("Prefers Go."), 0o600)
}

// snapshot is every bot, group, membership and file under state.
func snapshot(t *testing.T, f *fixture) []any {
	t.Helper()
	bs, _ := f.s.Bots()
	gs, _ := f.s.Groups()
	var ms [][]Bot
	for _, g := range gs {
		m, _ := f.s.Members(g.ID)
		ms = append(ms, m)
	}
	var files []string
	filepath.WalkDir(f.state, func(path string, _ fs.DirEntry, err error) error {
		files = append(files, path)
		return err
	})
	return []any{bs, gs, ms, files}
}

// A 0.1.81 Team gets the template's five bots, the PM as lead on the Team's PM session, and keeps its notes.
func TestATeamFrom0181GetsItsBotsWithThePMLeadingOnItsSession(t *testing.T) {
	f := newStore(t)
	team0181(t, f)
	if err := MigrateTeams(f.s, softwareHouse(), 9); err != nil {
		t.Fatal(err)
	}
	ms, _ := f.s.Members("team-a")
	g, _ := f.s.Group("team-a")
	if !reflect.DeepEqual(keys(ms), []string{"pm", "tech-lead", "designer", "qa", "devops"}) || g.LeadBot != ms[0].ID {
		t.Fatalf("%+v %+v", g, ms)
	}
	if ms[0].Terminal != "term-1" || ms[1].Terminal != "" || ms[0].Project != "p1" {
		t.Fatalf("%+v", ms[0])
	}
	if g.PM != "agent-1" || g.Terminal != "term-1" || g.GitHubIdentity != "app" {
		t.Fatalf("%+v", g)
	}
	if notes, _ := os.ReadFile(filepath.Join(f.state, "teams", "team-a", "NOTES.md")); string(notes) != "Prefers Go." {
		t.Fatalf("%q", notes)
	}
	var at string
	if err := f.db.QueryRow(`SELECT value FROM meta WHERE key = ?`, MetaMigrated).Scan(&at); err != nil || at != "9" {
		t.Fatalf("%q %v", at, err)
	}
}

// Running the step again, even after the done mark was lost, leaves the same rows and folders.
func TestMigratingTwiceLeavesTheSameRowsAndFolders(t *testing.T) {
	f := newStore(t)
	team0181(t, f)
	if err := MigrateTeams(f.s, softwareHouse(), 9); err != nil {
		t.Fatal(err)
	}
	want := snapshot(t, f)
	if err := MigrateTeams(f.s, softwareHouse(), 10); err != nil {
		t.Fatal(err)
	}
	if _, err := f.db.Exec(`DELETE FROM meta WHERE key = ?`, MetaMigrated); err != nil {
		t.Fatal(err)
	}
	if err := MigrateTeams(f.s, softwareHouse(), 11); err != nil {
		t.Fatal(err)
	}
	if got := snapshot(t, f); !reflect.DeepEqual(got, want) {
		t.Fatalf("after a second run:\n%+v\nwant\n%+v", got, want)
	}
}

// A pocketd rolled back to 0.1.81 after 009 ran still writes Teams to the frozen teams table, and 009 does not run
// again on the next upgrade. That start copies the Team made on main into bot_groups with the template's bots, the
// PM leading on its session, and a second start changes nothing.
func TestATeamMadeOnMainAfterARollbackComesBackOnTheNextUpgrade(t *testing.T) {
	f := newStore(t)
	team0181(t, f)
	if err := MigrateTeams(f.s, softwareHouse(), 9); err != nil {
		t.Fatal(err)
	}
	if _, err := f.db.Exec(`INSERT INTO teams (id, project_id, kind, pm, terminal, created_at, position)
VALUES ('team-onmain', 'p1', 'software-house', 'agent-2', 'term-2', 12, 0)`); err != nil {
		t.Fatal(err)
	}
	if err := MigrateTeams(f.s, softwareHouse(), 13); err != nil {
		t.Fatal(err)
	}
	g, err := f.s.Group("team-onmain")
	if err != nil {
		t.Fatalf("the Team made on main is not a group after the upgrade: %v", err)
	}
	ms, _ := f.s.Members(g.ID)
	if !reflect.DeepEqual(keys(ms), []string{"pm", "tech-lead", "designer", "qa", "devops"}) || g.LeadBot != ms[0].ID || ms[0].Terminal != "term-2" {
		t.Fatalf("%+v %+v", g, ms)
	}
	if g.Name != "Software house" || g.Folder != "teams/team-onmain" || g.PM != "agent-2" || g.Project != "p1" {
		t.Fatalf("%+v", g)
	}
	want := snapshot(t, f)
	if err := MigrateTeams(f.s, softwareHouse(), 14); err != nil {
		t.Fatal(err)
	}
	if got := snapshot(t, f); !reflect.DeepEqual(got, want) {
		t.Fatalf("after a second start:\n%+v\nwant\n%+v", got, want)
	}
}
