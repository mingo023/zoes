package botstore

import (
	"errors"
	"fmt"
	"slices"
	"strings"
)

// BotPatch is what bot.update changes; a nil field keeps what the bot has. Project is a project id, "" for none.
// Tools: a pointer to a nil list gives the bot every built-in tool again, a pointer to an empty list none.
type BotPatch struct {
	Name, Project, Model, Effort, Access, GitHubIdentity, Avatar, CodeWork *string
	Tools, DisallowedTools, Askers, QuietTicketChanges                     *[]string
	Paused, TicketOnlyFound                                                *bool
	OpenAtOnce                                                             *int
	BotWakes                                                               *[]BotWake
}

// noJob is a starter soul's first paragraph when the owner gave no job.
const noJob = "What I do isn't written yet: I ask my owner in our first chat and write it here."

// StarterSoul is a new bot's SOUL.md: job, the sentence its owner gave, as the first paragraph (on one line, so it
// stays one paragraph), and a heading the bot's first-run setup fills.
func StarterSoul(job string) []byte {
	job = strings.Join(strings.Fields(job), " ")
	if job == "" {
		job = noJob
	}
	return []byte(job + "\n\n## How I work\n\nNot written yet: I write it here once my first chats show it.\n")
}

// UpdateBot changes what p names on bot id and gives the bot as it now is. A name another bot of its host has,
// ignoring case, is ErrNameTaken; a blank name, or an access or GitHub identity a bot can't have, changes nothing.
func (s *Store) UpdateBot(id string, p BotPatch) (Bot, error) {
	var b Bot
	err := s.change(func() error {
		old, err := s.Bot(id)
		if err != nil {
			return err
		}
		if b, err = patched(old, p); err != nil {
			return err
		}
		if p.BotWakes != nil {
			for _, w := range b.BotWakes {
				if _, err := s.Bot(w.From); err != nil {
					return fmt.Errorf("hand-off rule: %w", err)
				}
			}
		}
		var taken bool
		if err := s.db.QueryRow(`SELECT EXISTS (SELECT 1 FROM bots WHERE host = ? AND name = ? COLLATE NOCASE AND id <> ?)`,
			b.Host, b.Name, b.ID).Scan(&taken); err != nil {
			return err
		}
		if taken {
			return ErrNameTaken
		}
		return updateOne(s.db, `UPDATE bots SET name = ?, project_id = ?, model = ?, effort = ?, tools = ?, disallowed_tools = ?, access = ?, github_identity = ?, askers = ?, avatar = ?, paused = ?, code_work = ?, open_at_once = ?, ticket_quiet = ?, ticket_only_found = ?, bot_wakes = ? WHERE id = ?`,
			b.Name, null(b.Project), null(b.Model), b.Effort, nullList(b.Tools), jsonList(b.DisallowedTools), b.Access,
			null(b.GitHubIdentity), jsonList(b.Askers), b.Avatar, b.Paused, b.CodeWork, b.OpenAtOnce, jsonList(b.QuietTicketChanges), b.TicketOnlyFound, jsonBotWakes(b.BotWakes), b.ID)
	})
	if err != nil {
		return Bot{}, err
	}
	return b, nil
}

// patched is b with p applied, checked as a new bot is.
func patched(b Bot, p BotPatch) (Bot, error) {
	for dst, v := range map[*string]*string{&b.Name: p.Name, &b.Project: p.Project, &b.Model: p.Model, &b.Effort: p.Effort,
		&b.Access: p.Access, &b.GitHubIdentity: p.GitHubIdentity, &b.Avatar: p.Avatar, &b.CodeWork: p.CodeWork} {
		if v != nil {
			*dst = *v
		}
	}
	for dst, v := range map[*[]string]*[]string{&b.Tools: p.Tools, &b.DisallowedTools: p.DisallowedTools, &b.Askers: p.Askers, &b.QuietTicketChanges: p.QuietTicketChanges} {
		if v != nil {
			*dst = *v
		}
	}
	if p.Paused != nil {
		b.Paused = *p.Paused
	}
	if p.OpenAtOnce != nil {
		b.OpenAtOnce = *p.OpenAtOnce
	}
	if p.TicketOnlyFound != nil {
		b.TicketOnlyFound = *p.TicketOnlyFound
	}
	if p.BotWakes != nil {
		b.BotWakes = *p.BotWakes
	}
	b.Name = strings.TrimSpace(b.Name)
	return b, checkBot(b)
}

// MaxOpenAtOnce bounds a bot's open tickets. It repeats proto.MaxOpenAtOnce: proto imports bots, which imports
// botstore, so botstore can't import proto.
const MaxOpenAtOnce = 12

// checkBot refuses a bot no row may hold: no name, an access a bot can't have, an unknown GitHub identity or code
// work setting, an open-ticket cap out of range.
func checkBot(b Bot) error {
	if !slices.Contains([]string{CodeNever, CodeTodo, CodeQueued}, b.CodeWork) {
		return fmt.Errorf("%q isn't a code work setting", b.CodeWork)
	}
	if b.OpenAtOnce < 1 || b.OpenAtOnce > MaxOpenAtOnce {
		return fmt.Errorf("a bot keeps 1 to %d tickets open, not %d", MaxOpenAtOnce, b.OpenAtOnce)
	}
	for _, w := range b.QuietTicketChanges {
		if !slices.Contains(TicketWakeKinds, w) {
			return fmt.Errorf("%q isn't a ticket change a bot can be woken by", w)
		}
	}
	if b.Name == "" {
		return errors.New("a bot needs a name")
	}
	if _, ok := modeRank[b.Access]; !ok || b.Access == "settings" {
		return fmt.Errorf("%q isn't an access a bot can have", b.Access)
	}
	if !slices.Contains([]string{"", IdentityApp, IdentityOwner}, b.GitHubIdentity) {
		return fmt.Errorf("%q isn't a GitHub identity", b.GitHubIdentity)
	}
	return checkBotWakes(b)
}
