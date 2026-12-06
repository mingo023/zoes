package botstore

import (
	"bytes"
	"cmp"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
)

// Template is a packaged group: its members, which one leads, the group's GitHub identity and the seed of
// its NOTES.md. A group made from it keeps its id as provenance only.
type Template struct {
	ID, Name    string
	Description string // what it does, for the gallery; optional
	Lead        string // member key of the lead; "" for none
	Identity    string // group default: "app" or "owner"
	Notes       []byte // NOTES.md seed; a saved template has none
	Members     []TemplateMember
}

// TemplateMember is one bot of a template, by its key ("pm", "tech-lead").
type TemplateMember struct {
	Key, Name, Model, Effort, Access string
	Tools, DisallowedTools           []string
	Soul                             []byte
	Skills                           map[string][]byte // path under skills/ -> content
	Connectors                       []string          // MCP servers it wants, by name; the owner attaches them
	Automations                      []TemplateAutomation
}

// TemplateAutomation is a scheduled job a member brings. A group made from the template gets it paused: nobody
// has turned it on, so nobody approves its runs yet. It holds no secret, token, bound session or approver.
type TemplateAutomation struct {
	Name        string          `json:"name"`
	Prompt      string          `json:"prompt"`
	Provider    string          `json:"provider"`
	Schedule    json.RawMessage `json:"schedule"` // a proto.Schedule
	Access      string          `json:"access,omitempty"`
	Model       string          `json:"model,omitempty"`
	Effort      string          `json:"effort,omitempty"`
	NewWorktree bool            `json:"newWorktree,omitempty"`
	Webhook     bool            `json:"webhook,omitempty"`
}

// checkTemplate refuses a template whose lead is no member of it. A template may have no lead.
func checkTemplate(t Template) error {
	if t.Lead != "" && !slices.ContainsFunc(t.Members, func(m TemplateMember) bool { return m.Key == t.Lead }) {
		return fmt.Errorf("template %s has no member %q to lead", t.ID, t.Lead)
	}
	return nil
}

// Without is t less the members whose keys omit names: what the owner kept in group.create. A key t has no member
// for, or every member at once, can't be left out. Leaving out the lead leaves the group with no lead (a lead is
// optional). t itself is not changed.
func (t Template) Without(omit []string) (Template, error) {
	for _, key := range omit {
		if !slices.ContainsFunc(t.Members, func(m TemplateMember) bool { return m.Key == key }) {
			return Template{}, fmt.Errorf("%s has no member %q", t.Name, key)
		}
	}
	kept := slices.DeleteFunc(slices.Clone(t.Members), func(m TemplateMember) bool { return slices.Contains(omit, m.Key) })
	if len(kept) == 0 {
		return Template{}, fmt.Errorf("leaving out every member of %s leaves no group", t.Name)
	}
	if slices.Contains(omit, t.Lead) {
		t.Lead = ""
	}
	t.Members = kept
	return t, nil
}

// folderOf is where group id's folder goes: a Team ("team-…") keeps the teams/ folder 0.1.81 gave it, so
// its live sessions' --add-dir stays valid; any other group gets the default.
func folderOf(id string) string {
	if strings.HasPrefix(id, "team-") {
		return "teams/" + id
	}
	return ""
}

// CreateFromTemplate makes group groupID ("" picks an id) from t, in project projectID ("" none): one bot
// per member, named the member's name or the first free "Name 2", the lead set, every folder seeded.
func (s *Store) CreateFromTemplate(t Template, groupID, projectID string, now int64) (Group, []Bot, error) {
	return s.createFromTemplate(t, groupID, projectID, now, true)
}

// CreateTeam makes group groupID from t as CreateFromTemplate does, its bots past their first-run setup: a Team
// (team.create) brings souls already written and sends its PM its own kickoff.
func (s *Store) CreateTeam(t Template, groupID, projectID string, now int64) (Group, []Bot, error) {
	return s.createFromTemplate(t, groupID, projectID, now, false)
}

func (s *Store) createFromTemplate(t Template, groupID, projectID string, now int64, firstRun bool) (Group, []Bot, error) {
	var g Group
	var made []Bot
	err := s.change(func() error {
		if err := checkTemplate(t); err != nil {
			return err
		}
		var err error
		g, err = prepareGroup(s.db, Group{ID: groupID, Name: t.Name, Project: projectID, Template: t.ID, GitHubIdentity: t.Identity, Folder: folderOf(groupID)}, now)
		if err != nil {
			return err
		}
		notes := t.Notes
		if len(notes) == 0 { // a saved template keeps no notes; the group starts with the default ones
			notes = []byte(groupNotes)
		}
		if err := seedGroup(s.state, g, notes); err != nil {
			return err
		}
		made, err = s.populate(&g, t, now, true, firstRun)
		return err
	})
	if err != nil {
		return Group{}, nil, err
	}
	return g, made, nil
}

// populate makes t's bots in group g (first_run set when firstRun), seeds their folders, and in one transaction
// writes them, their membership and the lead (and g itself when create). A group with a session (a 0.1.81 Team's PM) gives it to
// its lead as the lead's home chat. On failure the new bots' folders are removed.
func (s *Store) populate(g *Group, t Template, now int64, create, firstRun bool) ([]Bot, error) {
	var made []Bot
	var taken, ids []string
	lead := ""
	for _, m := range t.Members {
		name, err := uniqueName(s.db, m.Name, taken)
		if err != nil {
			return nil, err
		}
		b, err := prepareBot(Bot{Name: name, Project: g.Project, Template: t.ID, TemplateKey: m.Key, Model: m.Model, Effort: m.Effort,
			Access: m.Access, Tools: slices.Clone(m.Tools), DisallowedTools: slices.Clone(m.DisallowedTools), FirstRun: firstRun}, now)
		if err != nil {
			return nil, fmt.Errorf("template %s, member %s: %w", t.ID, m.Key, err)
		}
		if m.Key == t.Lead {
			lead, b.Terminal = b.ID, g.Terminal // a new group has none; a 0.1.81 Team's PM session is its lead's
		}
		taken, ids, made = append(taken, name), append(ids, b.ID), append(made, b)
	}
	undo := func() {
		for _, b := range made {
			os.RemoveAll(BotDir(s.state, b.ID))
		}
	}
	for i, m := range t.Members {
		if err := seedBot(s.state, made[i].ID, m.Soul, m.Skills); err != nil {
			undo()
			return nil, err
		}
	}
	err := s.inTx(func(tx *sql.Tx) error {
		if create {
			if err := insertGroup(tx, g); err != nil {
				return err
			}
		}
		for i := range made {
			if err := insertBot(tx, &made[i]); err != nil {
				return err
			}
			if err := approveSeeded(tx, made[i].ID, t.Members[i].Skills, now); err != nil {
				return err
			}
		}
		if err := addMembers(tx, g.ID, ids); err != nil {
			return err
		}
		g.LeadBot = lead
		if lead == "" { // a template may have no lead
			return nil
		}
		return setLead(tx, g.ID, lead)
	})
	if err != nil {
		undo()
		return nil, err
	}
	return made, nil
}

// memberKeyPattern is a template member key, as bots.templateKey: one path segment, safe as a folder name.
var memberKeyPattern = regexp.MustCompile(`^[a-z0-9][a-z0-9-]{0,31}$`)

// notKey is what a name loses on its way to a key.
var notKey = regexp.MustCompile(`[^a-z0-9]+`)

// memberKey is b's key in a template: its own template key when that is free, else its name made a key
// ("SEO watcher" -> "seo-watcher"), counted up past taken ("seo-watcher-2").
func memberKey(b Bot, taken []string) string {
	base := b.TemplateKey
	if !memberKeyPattern.MatchString(base) {
		base = strings.Trim(notKey.ReplaceAllString(strings.ToLower(b.Name), "-"), "-")
		if len(base) > 28 { // room for "-99"
			base = strings.TrimRight(base[:28], "-")
		}
		base = cmp.Or(base, "bot")
	}
	key := base
	for n := 2; slices.Contains(taken, key); n++ {
		key = fmt.Sprintf("%s-%d", base, n)
	}
	return key
}

// TemplateOf is what saving group id as a template keeps (decision 21): per member, in order, a key, its name,
// model, effort, access, tools, SOUL.md, approved skills (the bytes approved, unchanged since) and connector names;
// the lead's key and the group's identity default; the group's name. It never reads MEMORY.md, memory/, NOTES.md,
// drafts, connector configs or secrets, nor any session. ids are the members' bot ids, in t.Members' order. The
// template has no id, description or automations yet (the caller adds them).
func (s *Store) TemplateOf(id string) (t Template, ids []string, err error) {
	g, err := s.Group(id)
	if err != nil {
		return Template{}, nil, err
	}
	ms, err := s.Members(id)
	if err != nil {
		return Template{}, nil, err
	}
	if len(ms) == 0 {
		return Template{}, nil, fmt.Errorf("%s has no bots to save", g.Name)
	}
	t = Template{Name: g.Name, Identity: g.GitHubIdentity}
	var taken []string
	for _, b := range ms {
		key := memberKey(b, taken)
		taken = append(taken, key)
		soul, err := os.ReadFile(filepath.Join(BotDir(s.state, b.ID), "SOUL.md"))
		if err != nil {
			return Template{}, nil, fmt.Errorf("reading %s's SOUL.md: %w", b.Name, err)
		}
		if len(bytes.TrimSpace(soul)) == 0 {
			return Template{}, nil, fmt.Errorf("%s's SOUL.md is empty: say who it is before saving the group", b.Name)
		}
		approved, err := s.ApprovedSkills(b.ID)
		if err != nil {
			return Template{}, nil, err
		}
		skills := make(map[string][]byte, len(approved))
		for name, body := range approved {
			skills[name+"/SKILL.md"] = body
		}
		connectors, err := connectorNamesOf(s.db, b.ID)
		if err != nil {
			return Template{}, nil, err
		}
		t.Members = append(t.Members, TemplateMember{Key: key, Name: b.Name, Model: b.Model, Effort: b.Effort, Access: b.Access,
			Tools: slices.Clone(b.Tools), DisallowedTools: slices.Clone(b.DisallowedTools), Soul: soul, Skills: skills,
			Connectors: connectors})
		if b.ID == g.LeadBot {
			t.Lead = key
		}
		ids = append(ids, b.ID)
	}
	return t, ids, nil
}

// connectorNamesOf are bot's connectors by name, in order. Their configs are never read.
func connectorNamesOf(q querier, bot string) ([]string, error) {
	rows, err := q.Query(`SELECT name FROM bot_connectors WHERE bot_id = ? ORDER BY position`, bot)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var names []string
	for rows.Next() {
		var n string
		if err := rows.Scan(&n); err != nil {
			return nil, err
		}
		names = append(names, n)
	}
	return names, rows.Err()
}

// TemplateRow is a template an owner saved, as the templates index lists it.
type TemplateRow struct {
	ID, Name  string
	Path      string // relative to state/, slash-separated
	CreatedAt int64
}

// SaveTemplate saves a template called name and returns its new id: write makes its folder at dir
// (state/templates/<id>, not there yet), then the index gets its row. A row that can't be added takes the folder
// away; a folder with no row is never listed.
func (s *Store) SaveTemplate(name string, now int64, write func(dir string) error) (string, error) {
	name = strings.TrimSpace(name)
	if name == "" {
		return "", errors.New("a template needs a name")
	}
	id := NewID("tpl_", 10)
	rel := "templates/" + id
	dir := filepath.Join(s.state, filepath.FromSlash(rel))
	err := s.change(func() error {
		if err := write(dir); err != nil {
			return err
		}
		if _, err := s.db.Exec(`INSERT INTO templates (id, source, path, name, created_at) VALUES (?, 'user', ?, ?, ?)`, id, rel, name, now); err != nil {
			os.RemoveAll(dir)
			return err
		}
		return nil
	})
	if err != nil {
		return "", err
	}
	return id, nil
}

// UserTemplates are the templates the owner saved, oldest first.
func (s *Store) UserTemplates() ([]TemplateRow, error) {
	rows, err := s.db.Query(`SELECT id, name, path, created_at FROM templates WHERE source = 'user' ORDER BY created_at, id`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []TemplateRow
	for rows.Next() {
		var r TemplateRow
		if err := rows.Scan(&r.ID, &r.Name, &r.Path, &r.CreatedAt); err != nil {
			return nil, err
		}
		out = append(out, r)
	}
	return out, rows.Err()
}

// TemplateDir is the folder of the template the owner saved as id; ErrUnknown when none is (a built-in has no row).
func (s *Store) TemplateDir(id string) (string, error) {
	var rel string
	err := s.db.QueryRow(`SELECT path FROM templates WHERE id = ? AND source = 'user'`, id).Scan(&rel)
	if errors.Is(err, sql.ErrNoRows) {
		return "", ErrUnknown
	}
	if err != nil {
		return "", err
	}
	return filepath.Join(s.state, filepath.FromSlash(rel)), nil
}

// DeleteTemplate moves the saved template id's folder to the trash, then drops its row. Groups made from it keep
// its id as provenance. ErrUnknown when the owner saved no template id; a built-in can't be deleted.
func (s *Store) DeleteTemplate(id string) error {
	return s.change(func() error {
		dir, err := s.TemplateDir(id)
		if err != nil {
			return err
		}
		if err := s.trashDir(dir); err != nil {
			return err
		}
		_, err = s.db.Exec(`DELETE FROM templates WHERE id = ?`, id)
		return err
	})
}
