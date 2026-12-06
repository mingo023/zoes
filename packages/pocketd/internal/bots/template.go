package bots

import (
	"bytes"
	"embed"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"log"
	"os"
	"path"
	"path/filepath"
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

// userID is a saved template's id, botstore.NewID("tpl_", 10). It never matches templateKey, so a saved
// template can't shadow a built-in.
var userID = regexp.MustCompile(`^tpl_[a-z2-7]{16}$`)

// templateAccesses are the modes a template member may start in: proto.Accesses without settings.
var templateAccesses = []string{"ask", "edits", "auto", "full"}

// IsUser says whether id names a template an owner saved, as against one pocketd ships.
func IsUser(id string) bool { return userID.MatchString(id) }

// templateFile is template.json; souls, skills and a built-in's NOTES.md sit beside it as files.
type templateFile struct {
	ID             string           `json:"id"`
	Name           string           `json:"name"`
	Description    string           `json:"description,omitempty"`
	Lead           string           `json:"lead"`
	GitHubIdentity string           `json:"githubIdentity"`
	Members        []templateMember `json:"members"`
}

type templateMember struct {
	Key             string                        `json:"key"`
	Name            string                        `json:"name"`
	Model           string                        `json:"model"`
	Effort          string                        `json:"effort"`
	Access          string                        `json:"access"`
	Tools           []string                      `json:"tools"`
	DisallowedTools []string                      `json:"disallowedTools"`
	Connectors      []string                      `json:"connectors,omitempty"`
	Automations     []botstore.TemplateAutomation `json:"automations,omitempty"`
}

// Builtin reads template id from the templates embedded in pocketd. Members keep the order of template.json, which
// is the order their bots are made in.
func Builtin(id string) (botstore.Template, error) {
	if !templateKey.MatchString(id) {
		return botstore.Template{}, fmt.Errorf("no template %q", id)
	}
	sub, err := fs.Sub(templates, "templates/"+id)
	if err != nil {
		return botstore.Template{}, err
	}
	return read(sub, id)
}

// Builtins is every template embedded in pocketd, in id order.
func Builtins() ([]botstore.Template, error) {
	entries, err := templates.ReadDir("templates")
	if err != nil {
		return nil, err
	}
	var out []botstore.Template
	for _, e := range entries {
		if !e.IsDir() {
			continue
		}
		t, err := Builtin(e.Name())
		if err != nil {
			return nil, err
		}
		out = append(out, t)
	}
	return out, nil
}

// ReadDir reads the template an owner saved in dir, a folder named for its id.
func ReadDir(dir string) (botstore.Template, error) {
	id := filepath.Base(dir)
	if !userID.MatchString(id) {
		return botstore.Template{}, fmt.Errorf("no template %q", id)
	}
	return read(os.DirFS(dir), id)
}

// read reads template id from the folder fsys: template.json, an optional NOTES.md, and each member's SOUL.md and
// skills.
func read(fsys fs.FS, id string) (botstore.Template, error) {
	raw, err := fs.ReadFile(fsys, "template.json")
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
	notes, err := fs.ReadFile(fsys, "NOTES.md")
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		return botstore.Template{}, fmt.Errorf("template %s: %w", id, err)
	}
	t := botstore.Template{ID: f.ID, Name: f.Name, Description: f.Description, Lead: f.Lead, Identity: f.GitHubIdentity, Notes: notes}
	for _, m := range f.Members {
		taken := slices.ContainsFunc(t.Members, func(o botstore.TemplateMember) bool { return o.Key == m.Key })
		if !templateKey.MatchString(m.Key) || taken || m.Name == "" || !slices.Contains(templateAccesses, m.Access) ||
			slices.Contains(m.Connectors, "") || slices.ContainsFunc(m.Automations, badAutomation) {
			return botstore.Template{}, fmt.Errorf("template %s: member %q is wrong", id, m.Key)
		}
		dir := "members/" + m.Key
		soul, err := fs.ReadFile(fsys, dir+"/SOUL.md")
		if err != nil || len(bytes.TrimSpace(soul)) == 0 {
			return botstore.Template{}, fmt.Errorf("template %s: member %s has no SOUL.md", id, m.Key)
		}
		skills, err := memberSkills(fsys, dir+"/skills")
		if err != nil {
			return botstore.Template{}, fmt.Errorf("template %s: member %s: %w", id, m.Key, err)
		}
		for i, a := range m.Automations {
			var buf bytes.Buffer // Write indents the schedule with the file; keep it as one line in memory
			if err := json.Compact(&buf, a.Schedule); err != nil {
				return botstore.Template{}, fmt.Errorf("template %s: member %s: %w", id, m.Key, err)
			}
			m.Automations[i].Schedule = buf.Bytes()
		}
		t.Members = append(t.Members, botstore.TemplateMember{
			Key: m.Key, Name: m.Name, Model: m.Model, Effort: m.Effort, Access: m.Access,
			Tools: m.Tools, DisallowedTools: m.DisallowedTools, Soul: soul, Skills: skills,
			Connectors: m.Connectors, Automations: m.Automations,
		})
	}
	if t.Lead != "" && !slices.ContainsFunc(t.Members, func(m botstore.TemplateMember) bool { return m.Key == t.Lead }) {
		return botstore.Template{}, fmt.Errorf("template %s: lead %q is no member", id, t.Lead)
	}
	return t, nil
}

// badAutomation is an automation a template can't make: no name, prompt, provider or schedule.
func badAutomation(a botstore.TemplateAutomation) bool {
	return strings.TrimSpace(a.Name) == "" || a.Prompt == "" || a.Provider == "" || len(a.Schedule) == 0
}

// memberSkills reads a member's skills folder by path under skills/; a member with none gets an empty map.
func memberSkills(fsys fs.FS, dir string) (map[string][]byte, error) {
	out := map[string][]byte{}
	err := fs.WalkDir(fsys, dir, func(p string, d fs.DirEntry, err error) error {
		if p == dir && errors.Is(err, fs.ErrNotExist) {
			return fs.SkipAll
		}
		if err != nil || d.IsDir() {
			return err
		}
		b, err := fs.ReadFile(fsys, p)
		out[strings.TrimPrefix(p, dir+"/")] = b
		return err
	})
	return out, err
}

// Write saves t as an owner's template in dir, a folder named for t's id that must not exist yet: template.json,
// then each member's SOUL.md and skills. It never writes NOTES.md. The folder appears whole or not at all.
func Write(dir string, t botstore.Template) error {
	if filepath.Base(dir) != t.ID || !userID.MatchString(t.ID) {
		return fmt.Errorf("template %q can't be saved as %s", t.ID, filepath.Base(dir))
	}
	if _, err := os.Stat(dir); !errors.Is(err, fs.ErrNotExist) {
		return fmt.Errorf("template %s is already saved", t.ID)
	}
	f := templateFile{ID: t.ID, Name: t.Name, Description: t.Description, Lead: t.Lead, GitHubIdentity: t.Identity}
	files := map[string][]byte{}
	for _, m := range t.Members {
		if !templateKey.MatchString(m.Key) {
			return fmt.Errorf("template %s: member key %q is wrong", t.ID, m.Key)
		}
		f.Members = append(f.Members, templateMember{Key: m.Key, Name: m.Name, Model: m.Model, Effort: m.Effort,
			Access: m.Access, Tools: m.Tools, DisallowedTools: m.DisallowedTools, Connectors: m.Connectors,
			Automations: m.Automations})
		files["members/"+m.Key+"/SOUL.md"] = m.Soul
		for p, b := range m.Skills {
			if !filepath.IsLocal(p) {
				return fmt.Errorf("template %s: member %s: skill %q leaves its folder", t.ID, m.Key, p)
			}
			files[path.Join("members", m.Key, "skills", filepath.ToSlash(p))] = b
		}
	}
	raw, err := json.MarshalIndent(f, "", "  ")
	if err != nil {
		return err
	}
	files["template.json"] = append(raw, '\n')
	if err := os.MkdirAll(filepath.Dir(dir), 0o700); err != nil {
		return err
	}
	tmp, err := os.MkdirTemp(filepath.Dir(dir), ".save-")
	if err != nil {
		return err
	}
	for p, b := range files {
		full := filepath.Join(tmp, filepath.FromSlash(p))
		if err := os.MkdirAll(filepath.Dir(full), 0o700); err != nil {
			os.RemoveAll(tmp)
			return err
		}
		if err := os.WriteFile(full, b, 0o600); err != nil {
			os.RemoveAll(tmp)
			return err
		}
	}
	if err := os.Rename(tmp, dir); err != nil {
		os.RemoveAll(tmp)
		return err
	}
	return nil
}

// Save saves t as the owner's template called name in s and returns its id. t comes from Store.TemplateOf, so it
// holds no memory, notes, drafts, secrets or sessions, and Write adds no NOTES.md.
func Save(s *botstore.Store, t botstore.Template, name string, now int64) (string, error) {
	t.Name = strings.TrimSpace(name)
	return s.SaveTemplate(t.Name, now, func(dir string) error {
		t.ID = filepath.Base(dir)
		return Write(dir, t)
	})
}

// Find is template id: one pocketd ships, or one the owner saved in s.
func Find(s *botstore.Store, id string) (botstore.Template, error) {
	if !IsUser(id) {
		return Builtin(id)
	}
	dir, err := s.TemplateDir(id)
	if errors.Is(err, botstore.ErrUnknown) {
		return botstore.Template{}, fmt.Errorf("no template %q", id)
	}
	if err != nil {
		return botstore.Template{}, err
	}
	return ReadDir(dir)
}

// List is every template a group can be made from: the built-ins, then the owner's, oldest first. A saved
// template whose folder no longer reads is left out and logged.
func List(s *botstore.Store) ([]botstore.Template, error) {
	out, err := Builtins()
	if err != nil {
		return nil, err
	}
	rows, err := s.UserTemplates()
	if err != nil {
		return nil, err
	}
	for _, r := range rows {
		t, err := Find(s, r.ID)
		if err != nil {
			log.Printf("templates: %s (%s): %v", r.Name, r.ID, err)
			continue
		}
		out = append(out, t)
	}
	return out, nil
}
