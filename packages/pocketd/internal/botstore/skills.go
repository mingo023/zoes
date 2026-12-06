package botstore

import (
	"crypto/sha256"
	"database/sql"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
)

// MaxSkillBody is the largest SKILL.md a bot may propose.
const MaxSkillBody = 64 << 10

// ErrSkillChanged refuses an approval of a SKILL.md that no longer holds what the owner was shown.
var ErrSkillChanged = errors.New("This skill changed since you looked at it. Review it again")

// Skill is one of a bot's skills as its owner sees it: Sha hashes its SKILL.md as it stands, and Approved says
// the owner approved exactly that file. A run gets only approved ones.
type Skill struct {
	Name     string
	Sha      string
	Approved bool
}

// SkillSHA is the hex sha256 of a SKILL.md, as bot_skills holds it.
func SkillSHA(body []byte) string {
	sum := sha256.Sum256(body)
	return hex.EncodeToString(sum[:])
}

// CheckSkill refuses a draft whose name isn't a skill folder name or whose body is empty or too long.
func CheckSkill(d SkillDraft) error {
	switch {
	case !skillName.MatchString(d.Name):
		return fmt.Errorf("%q isn't a skill name: use lowercase letters, digits and dashes, at most 63", d.Name)
	case strings.TrimSpace(d.Body) == "":
		return errors.New("A skill needs a body")
	case len(d.Body) > MaxSkillBody:
		return fmt.Errorf("A skill is at most %d KiB", MaxSkillBody>>10)
	}
	return nil
}

func skillFile(state, bot, name string) string {
	return filepath.Join(SkillsDir(state, bot), name, "SKILL.md")
}

// skillText is the SKILL.md for d: its body, under a front matter naming it when the body brings none.
func skillText(d SkillDraft) []byte {
	if strings.HasPrefix(d.Body, "---\n") {
		return []byte(d.Body)
	}
	desc := []rune(strings.Join(strings.Fields(d.Why), " "))
	if len(desc) > 200 {
		desc = desc[:200]
	}
	quoted, _ := json.Marshal(string(desc)) // a JSON string is a valid YAML scalar, colons and all
	return []byte(fmt.Sprintf("---\nname: %s\ndescription: %s\n---\n\n%s", d.Name, quoted, d.Body))
}

func approve(q querier, bot, name, sha string, now int64) error {
	_, err := q.Exec(`INSERT INTO bot_skills (bot_id, name, sha256, approved_at) VALUES (?, ?, ?, ?)
ON CONFLICT (bot_id, name) DO UPDATE SET sha256 = excluded.sha256, approved_at = excluded.approved_at`, bot, name, sha, now)
	return err
}

// approvedShas is the hash the owner approved for each of bot's skills, by name.
func approvedShas(q querier, bot string) (map[string]string, error) {
	rows, err := q.Query(`SELECT name, sha256 FROM bot_skills WHERE bot_id = ?`, bot)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	shas := map[string]string{}
	for rows.Next() {
		var name, sha string
		if err := rows.Scan(&name, &sha); err != nil {
			return nil, err
		}
		shas[name] = sha
	}
	return shas, rows.Err()
}

// approveSeeded approves each SKILL.md among the files bot was made with (path under skills/ -> content): the
// owner chose them by making the bot (a template, an accepted bot draft). CreateBot and populate call it in the
// transaction that inserts the bot.
func approveSeeded(q querier, bot string, skills map[string][]byte, now int64) error {
	for path, body := range skills {
		name, rest, ok := strings.Cut(filepath.ToSlash(path), "/")
		if !ok || rest != "SKILL.md" || !skillName.MatchString(name) {
			continue
		}
		if err := approve(q, bot, name, SkillSHA(body), now); err != nil {
			return err
		}
	}
	return nil
}

// Skills is every skill in bot's skills folder, by name, with whether the owner approved its SKILL.md as it
// stands. A folder with no SKILL.md, or named as no skill can be, isn't one.
func (s *Store) Skills(bot string) ([]Skill, error) {
	if _, err := s.Bot(bot); err != nil {
		return nil, err
	}
	shas, err := approvedShas(s.db, bot)
	if err != nil {
		return nil, err
	}
	entries, err := os.ReadDir(SkillsDir(s.state, bot))
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	var skills []Skill
	for _, e := range entries {
		if !e.IsDir() || !skillName.MatchString(e.Name()) {
			continue
		}
		body, err := os.ReadFile(skillFile(s.state, bot, e.Name()))
		if errors.Is(err, fs.ErrNotExist) {
			continue
		}
		if err != nil {
			return nil, err
		}
		sha := SkillSHA(body)
		skills = append(skills, Skill{Name: e.Name(), Sha: sha, Approved: shas[e.Name()] == sha})
	}
	return skills, nil
}

// ApprovedSkills is the SKILL.md of each of bot's skills whose file still hashes to what the owner approved, by
// name. It holds the very bytes it hashed, so a file changed after this read changes nothing a run is given.
func (s *Store) ApprovedSkills(bot string) (map[string][]byte, error) {
	shas, err := approvedShas(s.db, bot)
	if err != nil {
		return nil, err
	}
	approved := map[string][]byte{}
	for name, want := range shas {
		body, err := os.ReadFile(skillFile(s.state, bot, name))
		if errors.Is(err, fs.ErrNotExist) {
			continue
		}
		if err != nil {
			return nil, err
		}
		if SkillSHA(body) == want {
			approved[name] = body
		}
	}
	return approved, nil
}

// ApproveSkill approves bot's skill name as the owner was shown it: sha must hash its SKILL.md as it stands, or
// ErrSkillChanged. ErrUnknown when the bot or the skill isn't there.
func (s *Store) ApproveSkill(bot, name, sha string, now int64) error {
	if !skillName.MatchString(name) {
		return ErrUnknown
	}
	return s.change(func() error {
		if _, err := s.Bot(bot); err != nil {
			return err
		}
		body, err := os.ReadFile(skillFile(s.state, bot, name))
		if errors.Is(err, fs.ErrNotExist) {
			return ErrUnknown
		}
		if err != nil {
			return err
		}
		if SkillSHA(body) != sha {
			return ErrSkillChanged
		}
		return approve(s.db, bot, name, sha, now)
	})
}

// RejectSkill takes bot's skill name away: its folder goes to the trash, then its approval is dropped.
// ErrUnknown when the bot has no such skill, on disk or approved.
func (s *Store) RejectSkill(bot, name string) error {
	if !skillName.MatchString(name) {
		return ErrUnknown
	}
	return s.change(func() error {
		if _, err := s.Bot(bot); err != nil {
			return err
		}
		dir := filepath.Join(SkillsDir(s.state, bot), name)
		var approved bool
		if err := s.db.QueryRow(`SELECT EXISTS (SELECT 1 FROM bot_skills WHERE bot_id = ? AND name = ?)`, bot, name).Scan(&approved); err != nil {
			return err
		}
		if _, err := os.Stat(dir); errors.Is(err, fs.ErrNotExist) && !approved {
			return ErrUnknown
		}
		if err := s.trashDir(dir); err != nil {
			return err
		}
		_, err := s.db.Exec(`DELETE FROM bot_skills WHERE bot_id = ? AND name = ?`, bot, name)
		return err
	})
}

// acceptSkill writes the skill draft body (the owner's edits already merged in) into bot's skills folder and
// approves the file it wrote, through tx. draft.accept calls it under s.change, inside its transaction; it
// returns the skill's name as the draft's result. A file written for a transaction that then rolls back stays
// unapproved, and no run is given an unapproved file.
func (s *Store) acceptSkill(tx *sql.Tx, bot string, body json.RawMessage, now int64) (string, error) {
	var d SkillDraft
	if err := json.Unmarshal(body, &d); err != nil {
		return "", fmt.Errorf("reading the skill draft: %w", err)
	}
	if err := CheckSkill(d); err != nil {
		return "", err
	}
	var exists bool
	if err := tx.QueryRow(`SELECT EXISTS (SELECT 1 FROM bots WHERE id = ?)`, bot).Scan(&exists); err != nil {
		return "", err
	} else if !exists {
		return "", ErrUnknown
	}
	text := skillText(d)
	if err := writeSkill(s.state, bot, d.Name, text); err != nil {
		return "", err
	}
	return d.Name, approve(tx, bot, d.Name, SkillSHA(text), now)
}

// writeSkill replaces bot's skills/<name>/SKILL.md by one rename, so a launch never reads half of it.
func writeSkill(state, bot, name string, text []byte) error {
	dir := filepath.Join(SkillsDir(state, bot), name)
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return err
	}
	f, err := os.CreateTemp(dir, ".SKILL-*.md")
	if err != nil {
		return err
	}
	_, werr := f.Write(text)
	if err := errors.Join(werr, f.Close()); err != nil {
		os.Remove(f.Name())
		return err
	}
	if err := os.Rename(f.Name(), filepath.Join(dir, "SKILL.md")); err != nil {
		os.Remove(f.Name())
		return err
	}
	return nil
}

// A skill draft is accepted through C's draft.accept: it goes to the bot that proposed it.
func init() { draftAcceptors[DraftSkill] = acceptSkillDraft }

// acceptSkillDraft is draft.accept's acceptor for a skill: it writes and approves the skill for proposer, and gives
// that bot as the draft's result. It makes no folder a failed accept must remove (the skill file stays unapproved).
func acceptSkillDraft(s *Store, tx *sql.Tx, proposer string, body json.RawMessage, now int64) (DraftResult, []string, error) {
	if _, err := s.acceptSkill(tx, proposer, body, now); err != nil {
		return DraftResult{}, nil, err
	}
	return DraftResult{BotIDs: []string{proposer}}, nil, nil
}
