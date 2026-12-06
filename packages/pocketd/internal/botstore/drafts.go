package botstore

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"time"
	"unicode/utf8"
)

// Draft kinds and states. A draft is open until the owner accepts or dismisses it, or DraftTTL passes.
const (
	DraftBot, DraftGroup, DraftSkill = "bot", "group", "skill"

	DraftOpen, DraftAccepted, DraftDismissed, DraftExpired = "open", "accepted", "dismissed", "expired"

	// DraftTTL is how long a draft stays open: 14 days, in milliseconds.
	DraftTTL int64 = 14 * 24 * 60 * 60 * 1000
)

// ErrDraftGone refuses a draft that is no longer open: accepted, dismissed, expired or never made.
var ErrDraftGone = errors.New("This proposal was already accepted, dismissed or has expired")

// errNoChange ends a change that wrote nothing, so subscribers aren't told of it.
var errNoChange = errors.New("nothing changed")

const (
	maxDraftName  = 64
	maxDraftBody  = 64 << 10
	maxSkills     = 20
	maxConnectors = 20
	minMembers    = 2
	maxMembers    = 12
)

// Draft is a row of bot_drafts: something a bot proposed, waiting for the owner. Body is the JSON of the one field
// of proto.DraftBody that Kind names (a BotDraft, GroupDraft or SkillDraft).
type Draft struct {
	ID, Proposer, Kind, Status, Why string // Proposer: the proposing bot's id (for a skill, the bot that gets it)
	Body                            json.RawMessage
	CreatedAt, ExpiresAt, ClosedAt  int64 // ClosedAt: when it left open, 0 while open
	Result                          DraftResult
}

// DraftResult is what accepting a draft made: the new bots (for a skill, the bot that got it) and the new group.
type DraftResult struct {
	BotIDs  []string `json:"botIds"`
	GroupID string   `json:"groupId,omitempty"`
}

// draftAcceptor makes what an open draft of one kind proposes from body (the draft as the owner accepts it),
// writing rows through tx only; proposer is the bot that proposed it (for a skill, the bot that gets it). It returns
// what it made and every path it made, even when it fails, so a failed accept can remove them. A file that replaces
// one already in a folder goes into show instead, staged, and is put in place only once the rows commit.
type draftAcceptor func(s *Store, tx *sql.Tx, proposer string, body json.RawMessage, now int64, show *[]stagedFile) (DraftResult, []string, error)

// draftAcceptors by draft kind: task 17 adds DraftBot and DraftGroup, slice D adds DraftSkill from skills.go's init.
var draftAcceptors = map[string]draftAcceptor{}

// SkillDraft is a skill a draft carries: its folder name under skills/ and its SKILL.md. Why is a skill draft's
// reason, which slice D writes into SKILL.md's description; a bot draft's skills leave it out.
type SkillDraft struct {
	Name string `json:"name"`
	Body string `json:"body"`
	Why  string `json:"why,omitempty"`
}

// BotDraft is a proposed bot (W's proto.BotDraft). Connectors are names only, never secrets.
type BotDraft struct {
	Name       string       `json:"name"`
	Soul       string       `json:"soul"`
	Skills     []SkillDraft `json:"skills"`
	Connectors []string     `json:"connectors"`
}

// DraftMember is one member of a proposed group: an existing bot (BotID) or a new one (Bot), never both. Key names
// it inside the draft, so Lead still points at the same member after the owner removes another.
type DraftMember struct {
	Key   string    `json:"key"`
	BotID string    `json:"botId,omitempty"`
	Bot   *BotDraft `json:"bot,omitempty"`
}

// GroupDraft is a proposed group (W's proto.GroupDraft). Lead is a member's Key; "" proposes no lead.
type GroupDraft struct {
	Name    string        `json:"name"`
	Members []DraftMember `json:"members"`
	Lead    string        `json:"lead,omitempty"`
}

// Bot is d's body as a bot draft.
func (d Draft) Bot() (BotDraft, error) {
	var b BotDraft
	return b, json.Unmarshal(d.Body, &b)
}

// Group is d's body as a group draft.
func (d Draft) Group() (GroupDraft, error) {
	var g GroupDraft
	return g, json.Unmarshal(d.Body, &g)
}

var skillName = regexp.MustCompile(`^[a-z0-9][a-z0-9-]{0,62}$`)

// ValidSkillName says whether name can be a skill's folder: lower-case letters, digits and dashes, at most 63.
func ValidSkillName(name string) bool { return skillName.MatchString(name) }

func checkName(what, name string) error {
	switch n := utf8.RuneCountInString(strings.TrimSpace(name)); {
	case n == 0:
		return fmt.Errorf("a %s needs a name", what)
	case n > maxDraftName:
		return fmt.Errorf("a %s's name is at most %d characters", what, maxDraftName)
	}
	return nil
}

// check refuses a bot draft no bot could be made from.
func (b BotDraft) check() error {
	if err := checkName("bot", b.Name); err != nil {
		return err
	}
	if strings.TrimSpace(b.Soul) == "" || len(b.Soul) > maxDraftBody {
		return fmt.Errorf("%s needs a soul of at most %d KiB", b.Name, maxDraftBody>>10)
	}
	if len(b.Skills) > maxSkills || len(b.Connectors) > maxConnectors {
		return fmt.Errorf("%s may carry at most %d skills and %d connectors", b.Name, maxSkills, maxConnectors)
	}
	seen := map[string]bool{}
	for _, sk := range b.Skills {
		switch {
		case !ValidSkillName(sk.Name):
			return fmt.Errorf("%q isn't a skill name: use lower-case letters, digits and dashes", sk.Name)
		case seen[sk.Name]:
			return fmt.Errorf("%s has two skills called %s", b.Name, sk.Name)
		case strings.TrimSpace(sk.Body) == "" || len(sk.Body) > maxDraftBody:
			return fmt.Errorf("skill %s needs a body of at most %d KiB", sk.Name, maxDraftBody>>10)
		}
		seen[sk.Name] = true
	}
	for _, c := range b.Connectors {
		if strings.TrimSpace(c) == "" {
			return errors.New("a connector needs a name")
		}
	}
	return nil
}

// memberNames is the name of each member of g, in order: an existing bot's from q, a new one's from its draft.
// A member with no key or a key used twice, one that is both or neither, an existing bot that is gone, or a new one
// that can't be made is refused.
func memberNames(q querier, g GroupDraft) ([]string, error) {
	keys := map[string]bool{}
	var out []string
	for _, m := range g.Members {
		switch {
		case m.Key == "" || keys[m.Key]:
			return nil, fmt.Errorf("each member needs a key of its own (%q)", m.Key)
		case (m.BotID == "") == (m.Bot == nil):
			return nil, errors.New("each member is either an existing bot or a new one")
		case m.Bot != nil:
			if err := m.Bot.check(); err != nil {
				return nil, err
			}
			out = append(out, strings.TrimSpace(m.Bot.Name))
		default:
			var name string
			if err := q.QueryRow(`SELECT name FROM bots WHERE id = ?`, m.BotID).Scan(&name); errors.Is(err, sql.ErrNoRows) {
				return nil, fmt.Errorf("bot %s: %w", m.BotID, ErrUnknown)
			} else if err != nil {
				return nil, err
			}
			out = append(out, name)
		}
		keys[m.Key] = true
	}
	return out, nil
}

// check refuses a group draft no group could be made from; q reads the existing members.
func (g GroupDraft) check(q querier) error {
	if err := checkName("group", g.Name); err != nil {
		return err
	}
	if len(g.Members) < minMembers || len(g.Members) > maxMembers {
		return fmt.Errorf("a group has %d to %d bots", minMembers, maxMembers)
	}
	names, err := memberNames(q, g)
	if err != nil {
		return err
	}
	for i, n := range names {
		if slices.ContainsFunc(names[:i], func(o string) bool { return strings.EqualFold(o, n) }) {
			return fmt.Errorf("two members are called %s", n)
		}
	}
	if g.Lead != "" && !slices.ContainsFunc(g.Members, func(m DraftMember) bool { return m.Key == g.Lead }) {
		return fmt.Errorf("lead %s: %w", g.Lead, ErrNotMember)
	}
	return nil
}

// ProposeBot saves d, proposed by bot proposer for the reason why, as an open bot draft. No bot, folder or
// permission changes.
func (s *Store) ProposeBot(proposer string, d BotDraft, why string, now int64) (Draft, error) {
	body, err := json.Marshal(d)
	if err != nil {
		return Draft{}, err
	}
	return s.Propose(proposer, DraftBot, body, why, now)
}

// ProposeGroup saves d, proposed by bot proposer for the reason why, as an open group draft. Its existing members
// must exist now.
func (s *Store) ProposeGroup(proposer string, d GroupDraft, why string, now int64) (Draft, error) {
	body, err := json.Marshal(d)
	if err != nil {
		return Draft{}, err
	}
	return s.Propose(proposer, DraftGroup, body, why, now)
}

// Propose saves body, proposed by bot proposer for the reason why, as an open draft of kind. A bot or group body
// is checked here, under the store's lock, and stored in W's shape; a skill body is stored as sent (slice D's
// propose_skill checks it with CheckSkill, and its accept checks it again). Nothing but the draft changes.
func (s *Store) Propose(proposer, kind string, body json.RawMessage, why string, now int64) (Draft, error) {
	var check func() error
	switch kind {
	case DraftBot:
		var b BotDraft
		if err := json.Unmarshal(body, &b); err != nil {
			return Draft{}, fmt.Errorf("reading the bot draft: %w", err)
		}
		check, body = b.check, mustJSON(b)
	case DraftGroup:
		var g GroupDraft
		if err := json.Unmarshal(body, &g); err != nil {
			return Draft{}, fmt.Errorf("reading the group draft: %w", err)
		}
		check, body = func() error { return g.check(s.db) }, mustJSON(g)
	case DraftSkill:
	default:
		return Draft{}, fmt.Errorf("%q isn't a kind of draft", kind)
	}
	d := Draft{ID: NewID("drf_", 10), Proposer: proposer, Kind: kind, Status: DraftOpen, Why: strings.TrimSpace(why),
		Body: body, CreatedAt: now, ExpiresAt: now + DraftTTL}
	err := s.change(func() error {
		if check != nil {
			if err := check(); err != nil {
				return err
			}
		}
		_, err := s.db.Exec(`INSERT INTO bot_drafts (id, proposer_bot, kind, body, why, created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?, ?)`,
			d.ID, proposer, kind, string(body), d.Why, now, d.ExpiresAt)
		return err
	})
	if err != nil {
		return Draft{}, err
	}
	return d, nil
}

// mustJSON is v as JSON; the draft types always marshal.
func mustJSON(v any) json.RawMessage {
	raw, err := json.Marshal(v)
	if err != nil {
		panic(err)
	}
	return raw
}

const draftCols = `id, proposer_bot, kind, body, why, status, created_at, expires_at, closed_at, result`

func scanDraft(row scanner, now int64) (Draft, error) {
	var d Draft
	var body, result string
	if err := row.Scan(&d.ID, &d.Proposer, &d.Kind, &body, &d.Why, &d.Status, &d.CreatedAt, &d.ExpiresAt, &d.ClosedAt, &result); err != nil {
		return Draft{}, err
	}
	d.Body = json.RawMessage(body)
	if err := json.Unmarshal([]byte(result), &d.Result); err != nil {
		return Draft{}, fmt.Errorf("draft %s: %w", d.ID, err)
	}
	if d.Status == DraftOpen && d.ExpiresAt <= now {
		d.Status, d.ClosedAt = DraftExpired, d.ExpiresAt
	}
	return d, nil
}

// Drafts is every draft made in the last 28 days, newest first, in its state at now.
func (s *Store) Drafts(now int64) ([]Draft, error) {
	rows, err := s.db.Query(`SELECT `+draftCols+` FROM bot_drafts WHERE expires_at > ? ORDER BY created_at DESC, id DESC`, now-DraftTTL)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []Draft
	for rows.Next() {
		d, err := scanDraft(rows, now)
		if err != nil {
			return nil, err
		}
		out = append(out, d)
	}
	return out, rows.Err()
}

// DismissDraft closes open draft id without making anything.
func (s *Store) DismissDraft(id string, now int64) error {
	err := s.change(func() error {
		return updateOne(s.db, `UPDATE bot_drafts SET status = 'dismissed', closed_at = ? WHERE id = ? AND status = 'open' AND expires_at > ?`, now, id, now)
	})
	if errors.Is(err, ErrUnknown) {
		return ErrDraftGone
	}
	return err
}

// ExpireDrafts marks the open drafts past their time as expired, and says how many.
func (s *Store) ExpireDrafts(now int64) (int, error) {
	var n int64
	err := s.change(func() error {
		res, err := s.db.Exec(`UPDATE bot_drafts SET status = 'expired', closed_at = expires_at WHERE status = 'open' AND expires_at <= ?`, now)
		if err != nil {
			return err
		}
		if n, err = res.RowsAffected(); err == nil && n == 0 {
			return errNoChange
		}
		return err
	})
	if errors.Is(err, errNoChange) {
		err = nil
	}
	return int(n), err
}

// ExpireDraftsEvery runs ExpireDrafts now and then every interval until ctx ends; clock is the time in ms.
func (s *Store) ExpireDraftsEvery(ctx context.Context, every time.Duration, clock func() int64) {
	t := time.NewTicker(every)
	defer t.Stop()
	for {
		if _, err := s.ExpireDrafts(clock()); err != nil {
			log.Printf("bots: expiring drafts: %v", err)
		}
		select {
		case <-ctx.Done():
			return
		case <-t.C:
		}
	}
}

// Bot and group drafts are accepted here; slice D registers DraftSkill from skills.go.
func init() {
	draftAcceptors[DraftBot] = acceptBot
	draftAcceptors[DraftGroup] = acceptGroup
}

// AcceptDraft makes what open draft id proposes and closes the draft, all in one transaction: of two accepts of one
// draft one makes everything and the other gets ErrDraftGone. edits, when given, is a proto.DraftBody's JSON whose
// one field, of the draft's kind, replaces the body whole. A failed accept leaves no row and its folders and files
// as they were, and the draft open. A staged file that can't be put in place after the commit is the one error
// that comes after the draft is accepted.
func (s *Store) AcceptDraft(id string, edits json.RawMessage, now int64) (DraftResult, error) {
	var res DraftResult
	var made []string
	var staged []stagedFile
	committed := false
	err := s.change(func() error {
		d, err := scanDraft(s.db.QueryRow(`SELECT `+draftCols+` FROM bot_drafts WHERE id = ?`, id), now)
		switch {
		case errors.Is(err, sql.ErrNoRows):
			return ErrDraftGone
		case err != nil:
			return err
		case d.Status != DraftOpen:
			return ErrDraftGone
		}
		accept := draftAcceptors[d.Kind]
		if accept == nil {
			return fmt.Errorf("a %s draft can't be accepted by this pocketd", d.Kind)
		}
		body, err := editedBody(d, edits)
		if err != nil {
			return err
		}
		err = s.inTx(func(tx *sql.Tx) error {
			var err error
			if res, made, err = accept(s, tx, d.Proposer, body, now, &staged); err != nil {
				return err
			}
			out, err := json.Marshal(res)
			if err != nil {
				return err
			}
			err = updateOne(tx, `UPDATE bot_drafts SET status = 'accepted', body = ?, result = ?, closed_at = ? WHERE id = ? AND status = 'open' AND expires_at > ?`,
				string(body), string(out), now, id, now)
			if errors.Is(err, ErrUnknown) {
				return ErrDraftGone
			}
			return err
		})
		if err != nil {
			return err
		}
		committed = true
		for _, f := range staged {
			if err := f.show(); err != nil {
				return fmt.Errorf("the draft was accepted, but %s couldn't be put in place: %w", filepath.ToSlash(f.name), err)
			}
		}
		return nil
	})
	if err != nil && !committed {
		for _, path := range made {
			os.RemoveAll(path)
		}
		return DraftResult{}, err
	}
	return res, err
}

// editedBody is d's body as the owner accepts it: edits, when given, is a proto.DraftBody's JSON whose one field,
// of d's kind, replaces the body whole.
func editedBody(d Draft, edits json.RawMessage) (json.RawMessage, error) {
	if len(edits) == 0 || string(edits) == "null" {
		return d.Body, nil
	}
	var e map[string]json.RawMessage
	if err := json.Unmarshal(edits, &e); err != nil {
		return nil, fmt.Errorf("the edits aren't a draft: %w", err)
	}
	body, ok := e[d.Kind]
	if len(e) != 1 || !ok {
		return nil, fmt.Errorf("this is a %s draft: the edits must be one too", d.Kind)
	}
	return body, nil
}

func acceptBot(s *Store, tx *sql.Tx, _ string, body json.RawMessage, now int64, _ *[]stagedFile) (DraftResult, []string, error) {
	var d BotDraft
	if err := json.Unmarshal(body, &d); err != nil {
		return DraftResult{}, nil, err
	}
	b, made, err := s.makeDraftBot(tx, d, now)
	if err != nil {
		return DraftResult{}, made, err
	}
	return DraftResult{BotIDs: []string{b.ID}}, made, nil
}

// makeDraftBot makes the bot d proposes inside tx: its row (first run, no project, its identity inherited), its
// folder with SOUL.md, and its skills, approved as the owner accepted them (D's approveSeeded). It returns the
// folder it made, even when it fails.
func (s *Store) makeDraftBot(tx *sql.Tx, d BotDraft, now int64) (Bot, []string, error) {
	if err := d.check(); err != nil {
		return Bot{}, nil, err
	}
	b, err := prepareBot(Bot{Name: d.Name, FirstRun: true}, now)
	if err != nil {
		return Bot{}, nil, err
	}
	if taken, err := nameTaken(tx, b.Host, b.Name); err != nil {
		return Bot{}, nil, err
	} else if taken {
		return Bot{}, nil, fmt.Errorf("%s: %w", b.Name, ErrNameTaken)
	}
	skills := make(map[string][]byte, len(d.Skills))
	for _, sk := range d.Skills {
		skills[sk.Name+"/SKILL.md"] = []byte(sk.Body)
	}
	made := []string{BotDir(s.state, b.ID)}
	if err := seedBot(s.state, b.ID, []byte(d.Soul), skills); err != nil {
		return Bot{}, made, err
	}
	if err := insertBot(tx, &b); err != nil {
		return Bot{}, made, err
	}
	if err := approveSeeded(tx, b.ID, skills, now); err != nil {
		return Bot{}, made, err
	}
	return b, made, nil
}

// acceptGroup makes the group d proposes inside tx: its row and folder (by B's prepareGroup), each new member, the
// members in order and the lead (checked by B's checkRoster once the new bots exist).
func acceptGroup(s *Store, tx *sql.Tx, _ string, body json.RawMessage, now int64, _ *[]stagedFile) (DraftResult, []string, error) {
	var d GroupDraft
	if err := json.Unmarshal(body, &d); err != nil {
		return DraftResult{}, nil, err
	}
	if err := d.check(tx); err != nil {
		return DraftResult{}, nil, err
	}
	g, err := prepareGroup(tx, Group{Name: d.Name}, now)
	if err != nil {
		return DraftResult{}, nil, err
	}
	made := []string{GroupDir(s.state, g)}
	if err := seedGroup(s.state, g, []byte(groupNotes)); err != nil {
		return DraftResult{}, made, err
	}
	if err := insertGroup(tx, &g); err != nil {
		return DraftResult{}, made, err
	}
	res := DraftResult{GroupID: g.ID}
	ids := make([]string, 0, len(d.Members))
	lead := ""
	for _, m := range d.Members {
		id := m.BotID
		if m.Bot != nil {
			b, dirs, err := s.makeDraftBot(tx, *m.Bot, now)
			made = append(made, dirs...)
			if err != nil {
				return DraftResult{}, made, err
			}
			id = b.ID
			res.BotIDs = append(res.BotIDs, id)
		}
		ids = append(ids, id)
		if m.Key == d.Lead {
			lead = id
		}
	}
	if err := checkRoster(tx, ids, lead); err != nil {
		return DraftResult{}, made, err
	}
	if err := addMembers(tx, g.ID, ids); err != nil {
		return DraftResult{}, made, err
	}
	if lead != "" {
		if err := setLead(tx, g.ID, lead); err != nil {
			return DraftResult{}, made, err
		}
	}
	return res, made, nil
}
