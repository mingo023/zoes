package bots

import (
	"bytes"
	"embed"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"regexp"
	"slices"
	"strings"

	"pocketd/internal/botstore"
)

// SoftwareHouse is the built-in template a Team is made from.
const SoftwareHouse = "software-house"

// templates are the groups pocketd ships, one folder each: template.json, NOTES.md, and per member
// members/<key>/SOUL.md plus an optional members/<key>/skills/ tree.
//
//go:embed all:templates
var templates embed.FS

// templateKey is a template id or a member key: one path segment, safe as a folder name.
var templateKey = regexp.MustCompile(`^[a-z0-9][a-z0-9-]{0,31}$`)

// templateAccesses are the modes a template member may start in: proto.Accesses without settings.
var templateAccesses = []string{"ask", "edits", "auto", "full"}

// templateFile is template.json; souls, notes and skills sit beside it as files.
type templateFile struct {
	ID             string           `json:"id"`
	Name           string           `json:"name"`
	Lead           string           `json:"lead"`
	GitHubIdentity string           `json:"githubIdentity"`
	Members        []templateMember `json:"members"`
}

type templateMember struct {
	Key             string   `json:"key"`
	Name            string   `json:"name"`
	Model           string   `json:"model"`
	Effort          string   `json:"effort"`
	Access          string   `json:"access"`
	Tools           []string `json:"tools"`
	DisallowedTools []string `json:"disallowedTools"`
}

// Builtin reads template id from the templates embedded in pocketd. Members keep the order of template.json, which
// is the order their bots are made in.
func Builtin(id string) (botstore.Template, error) {
	if !templateKey.MatchString(id) {
		return botstore.Template{}, fmt.Errorf("no template %q", id)
	}
	root := "templates/" + id
	raw, err := templates.ReadFile(root + "/template.json")
	if errors.Is(err, fs.ErrNotExist) {
		return botstore.Template{}, fmt.Errorf("no template %q", id)
	}
	if err != nil {
		return botstore.Template{}, err
	}
	var f templateFile
	dec := json.NewDecoder(bytes.NewReader(raw))
	dec.DisallowUnknownFields()
	if err := dec.Decode(&f); err != nil {
		return botstore.Template{}, fmt.Errorf("template %s: %w", id, err)
	}
	if f.ID != id || f.Name == "" || (f.GitHubIdentity != botstore.IdentityApp && f.GitHubIdentity != botstore.IdentityOwner) {
		return botstore.Template{}, fmt.Errorf("template %s: id, name or githubIdentity is wrong", id)
	}
	notes, err := templates.ReadFile(root + "/NOTES.md")
	if err != nil {
		return botstore.Template{}, fmt.Errorf("template %s: %w", id, err)
	}
	t := botstore.Template{ID: f.ID, Name: f.Name, Lead: f.Lead, Identity: f.GitHubIdentity, Notes: notes}
	for _, m := range f.Members {
		taken := slices.ContainsFunc(t.Members, func(o botstore.TemplateMember) bool { return o.Key == m.Key })
		if !templateKey.MatchString(m.Key) || taken || m.Name == "" || !slices.Contains(templateAccesses, m.Access) {
			return botstore.Template{}, fmt.Errorf("template %s: member %q is wrong", id, m.Key)
		}
		dir := root + "/members/" + m.Key
		soul, err := templates.ReadFile(dir + "/SOUL.md")
		if err != nil || len(bytes.TrimSpace(soul)) == 0 {
			return botstore.Template{}, fmt.Errorf("template %s: member %s has no SOUL.md", id, m.Key)
		}
		skills, err := memberSkills(dir + "/skills")
		if err != nil {
			return botstore.Template{}, fmt.Errorf("template %s: member %s: %w", id, m.Key, err)
		}
		t.Members = append(t.Members, botstore.TemplateMember{
			Key: m.Key, Name: m.Name, Model: m.Model, Effort: m.Effort, Access: m.Access,
			Tools: m.Tools, DisallowedTools: m.DisallowedTools, Soul: soul, Skills: skills,
		})
	}
	if t.Lead != "" && !slices.ContainsFunc(t.Members, func(m botstore.TemplateMember) bool { return m.Key == t.Lead }) {
		return botstore.Template{}, fmt.Errorf("template %s: lead %q is no member", id, t.Lead)
	}
	return t, nil
}

// memberSkills reads a member's skills folder by path under skills/; a member with none gets an empty map.
func memberSkills(dir string) (map[string][]byte, error) {
	out := map[string][]byte{}
	err := fs.WalkDir(templates, dir, func(path string, d fs.DirEntry, err error) error {
		if path == dir && errors.Is(err, fs.ErrNotExist) {
			return fs.SkipAll
		}
		if err != nil || d.IsDir() {
			return err
		}
		b, err := templates.ReadFile(path)
		out[strings.TrimPrefix(path, dir+"/")] = b
		return err
	})
	return out, err
}
