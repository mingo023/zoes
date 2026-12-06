package botstore

import (
	"database/sql"
	"encoding/json"
	"fmt"
	"os"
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

func checkTemplate(t Template) error {
	if !slices.ContainsFunc(t.Members, func(m TemplateMember) bool { return m.Key == t.Lead }) {
		return fmt.Errorf("template %s has no member %q to lead", t.ID, t.Lead)
	}
	return nil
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
		if err := seedGroup(s.state, g, t.Notes); err != nil {
			return err
		}
		made, err = s.populate(&g, t, now, true)
		return err
	})
	if err != nil {
		return Group{}, nil, err
	}
	return g, made, nil
}

// populate makes t's bots in group g, seeds their folders, and in one transaction writes them, their
// membership and the lead (and g itself when create). A group with a session (a 0.1.81 Team's PM) gives it to
// its lead as the lead's home chat. On failure the new bots' folders are removed.
func (s *Store) populate(g *Group, t Template, now int64, create bool) ([]Bot, error) {
	var made []Bot
	var taken, ids []string
	lead := ""
	for _, m := range t.Members {
		name, err := uniqueName(s.db, m.Name, taken)
		if err != nil {
			return nil, err
		}
		b, err := prepareBot(Bot{Name: name, Project: g.Project, Template: t.ID, TemplateKey: m.Key, Model: m.Model, Effort: m.Effort,
			Access: m.Access, Tools: slices.Clone(m.Tools), DisallowedTools: slices.Clone(m.DisallowedTools), FirstRun: true}, now)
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
		}
		if err := addMembers(tx, g.ID, ids); err != nil {
			return err
		}
		g.LeadBot = lead
		return setLead(tx, g.ID, lead)
	})
	if err != nil {
		undo()
		return nil, err
	}
	return made, nil
}
