package launch

import (
	"cmp"
	"crypto/rand"
	"crypto/sha256"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/daemon"
	"pocketd/internal/proc"
	"pocketd/internal/proto"
	"pocketd/internal/providers"
)

// newSessionID is a version 4 UUID from crypto/rand: the claude session id pocketd picks for a bot run and binds
// its run record to before claude starts (decision 2).
func newSessionID() string {
	var b [16]byte
	rand.Read(b[:]) // never fails: crypto/rand.Read panics rather than return an error (Go 1.24+)
	b[6] = b[6]&0x0f | 0x40
	b[8] = b[8]&0x3f | 0x80
	return fmt.Sprintf("%x-%x-%x-%x-%x", b[0:4], b[4:6], b[6:8], b[8:10], b[10:])
}

// claudeIn is the one claude among procs that was started for session sid, by --session-id or --resume. The shell
// that wraps it and `pocketd pipe` carry sid in their argv too, but are no claude. false when there is none yet,
// or when two claim it: a run binds to one process or to none.
func claudeIn(procs []proc.Proc, sid string) (int, bool) {
	pid, n := 0, 0
	for _, p := range procs {
		if daemon.Provider(p.Argv) == providers.Claude.ID && slices.Contains(p.Argv, sid) {
			pid, n = p.Pid, n+1
		}
	}
	return pid, n == 1
}

// preamblePath is where bots.WritePreamble puts run's preamble: outside the bot's folder, so a bot can't edit what
// it is told.
func preamblePath(st, run string) string { return filepath.Join(st, "bot-runs", run, "preamble.md") }

// start makes s's run when its bot has none, renders the run's preamble, and sets what the run decides: the mode
// (its effective mode, decision 4), and the bot's model and effort when the bot sets them (decision 27).
func (bs Bots) start(s *proto.LaunchSpec, now int64) *Failure {
	b := s.Bot
	if b.Run == "" {
		kind := cmp.Or(b.Kind, botstore.KindChat)
		approver := b.Approver
		if approver == "" && kind == botstore.KindChat && b.Parent == "" {
			approver = botstore.Owner // a chat root is the owner's own: every client of this host is the owner's
		}
		run, err := bs.Store.NewRun(botstore.RunSpec{BotID: b.ID, Kind: kind, Parent: b.Parent, Group: b.Group, Project: s.Project,
			Automation: b.Automation, Access: s.Access, Approver: approver, Tools: b.Tools}, newSessionID(), now)
		if err != nil {
			return fail("bots_unavailable", "pocketd couldn't start this bot's run: "+err.Error())
		}
		b.Run = run.ID
	}
	run, err := bs.Store.Run(b.Run)
	if err != nil {
		return fail("bots_unavailable", "pocketd couldn't find this bot's run")
	}
	bot, f := bs.fill(b, run)
	if f != nil {
		return f
	}
	if f := bs.preamble(run); f != nil {
		return f
	}
	// A launch starts a new claude session on the run's session id, so it starts with this preamble.
	if err := bs.started(run.ID); err != nil {
		return fail("bots_unavailable", "pocketd couldn't write this bot's preamble")
	}
	s.Access, s.Plan = run.EffectiveMode, false
	s.Model, s.Effort = cmp.Or(bot.Model, s.Model), cmp.Or(bot.Effort, s.Effort)
	return nil
}

// restore is the run a saved bot session comes back as: its own, or for a 0.1.81 session (a role and a team, no
// run) one adopted for it on its saved claude session. It renders the preamble again and fills b, run id included.
// claude --resume keeps the preamble its session started with, so what changed since is noted for its next turn.
func (bs Bots) restore(b *bots.Bot, terminal, conversation string, now int64) (botstore.Run, *Failure) {
	var run botstore.Run
	err := botstore.ErrUnknown
	switch {
	case b.Run != "":
		run, err = bs.Store.Run(b.Run)
	case b.Role != "" && b.Team != "":
		run, err = bs.Store.AdoptLegacy(b.Team, string(b.Role), terminal, conversation, now)
	}
	if err != nil {
		return botstore.Run{}, fail("bots_unavailable", "pocketd couldn't find this bot's run")
	}
	if _, f := bs.fill(b, run); f != nil {
		return botstore.Run{}, f
	}
	if f := bs.preamble(run); f != nil {
		return botstore.Run{}, f
	}
	if err := bs.noteChanges(run.ID); err != nil {
		return botstore.Run{}, fail("bots_unavailable", "pocketd couldn't write this bot's preamble")
	}
	return run, nil
}

func (bs Bots) preamble(run botstore.Run) *Failure {
	path, err := bots.WritePreamble(bs.State, bs.Store, run)
	if err != nil || path != preamblePath(bs.State, run.ID) {
		return fail("bots_unavailable", "pocketd couldn't write this bot's preamble")
	}
	return nil
}

// fill sets b to who run is, as summary.bot shows it, and returns the bot record.
func (bs Bots) fill(b *bots.Bot, run botstore.Run) (botstore.Bot, *Failure) {
	bot, err := bs.Store.Bot(run.BotID)
	if err != nil {
		return botstore.Bot{}, fail("bots_unavailable", "This bot is gone")
	}
	groups, err := bs.Store.GroupsOf(bot.ID)
	if err != nil {
		return botstore.Bot{}, fail("bots_unavailable", "pocketd couldn't read this bot's groups")
	}
	*b = botOf(bot, groups, run.ID)
	return bot, nil
}

// botOf is a run's identity as the shipped desktop reads summary.bot: role = the bot's member key in its template,
// name = its name, team = its first group made from the Software house template.
func botOf(bot botstore.Bot, groups []botstore.Group, run string) bots.Bot {
	b := bots.Bot{Role: bots.Role(bot.TemplateKey), ID: bot.ID, Name: bot.Name, Run: run}
	if i := slices.IndexFunc(groups, func(g botstore.Group) bool { return g.Template == bots.Kind }); i >= 0 {
		b.Team = groups[i].ID
	}
	return b
}

// A run's claude session keeps the preamble it started with: claude --resume ignores a new
// --append-system-prompt-file. preamble.sha, beside preamble.md, holds the hashes of what the session was last told
// (its sections, one per line), and changed.md what it must be told in its next turn.
const (
	preambleSums    = "preamble.sha"
	changedNote     = "changed.md"
	changedNoteHead = "Your instructions changed since this chat started:"
)

// preambleHeads open the sections of a preamble (bots.Preamble): who the bot is, each rule file, the roster, the
// soul and the notes. A soul's own headings stay inside its section.
var preambleHeads = []string{"# Who you are", "## Rules for every bot", "## Rules for a lead", "## Rules for a worker",
	"## Your groups", "## Group folders", "## Your soul", "## The soul of ", "## Your notes"}

type section struct{ head, text string }

// sections splits a preamble at its own headings, in order.
func sections(text string) []section {
	var out []section
	for line := range strings.Lines(text) {
		trimmed := strings.TrimRight(line, "\r\n")
		if slices.ContainsFunc(preambleHeads, func(h string) bool { return strings.HasPrefix(trimmed, h) }) || len(out) == 0 {
			out = append(out, section{head: trimmed})
		}
		out[len(out)-1].text += line
	}
	for i := range out {
		out[i].text = strings.TrimSpace(out[i].text)
	}
	return out
}

// sums is a preamble's preamble.sha: the hash of each section and its heading, one per line.
func sums(text string) string {
	var b strings.Builder
	for _, s := range sections(text) {
		fmt.Fprintf(&b, "%x %s\n", sha256.Sum256([]byte(s.text)), s.head)
	}
	return b.String()
}

// changes is what a session told the preamble whose sums are told must hear of text: each new or changed section
// in full, and the heading of each one dropped. "" when nothing changed.
func changes(told, text string) string {
	known := map[string]bool{}
	heads := map[string]bool{}
	for line := range strings.Lines(told) {
		sum, head, _ := strings.Cut(strings.TrimRight(line, "\n"), " ")
		known[sum+" "+head], heads[head] = true, true
	}
	var parts []string
	now := map[string]bool{}
	for _, s := range sections(text) {
		now[s.head] = true
		if !known[fmt.Sprintf("%x %s", sha256.Sum256([]byte(s.text)), s.head)] {
			parts = append(parts, s.text)
		}
	}
	for line := range strings.Lines(told) {
		if _, head, _ := strings.Cut(strings.TrimRight(line, "\n"), " "); head != "" && !now[head] {
			parts = append(parts, "(No longer part of your instructions: "+strings.TrimLeft(head, "# ")+".)")
		}
	}
	if len(parts) == 0 {
		return ""
	}
	return changedNoteHead + "\n\n" + strings.Join(parts, "\n\n")
}

// started records that run's session starts with the preamble it has now: nothing to tell it.
func (bs Bots) started(run string) error {
	dir := filepath.Dir(preamblePath(bs.State, run))
	text, err := os.ReadFile(preamblePath(bs.State, run))
	if err != nil {
		return err
	}
	if err := writeAtomic(filepath.Join(dir, preambleSums), sums(string(text))); err != nil {
		return err
	}
	if err := os.Remove(filepath.Join(dir, changedNote)); err != nil && !os.IsNotExist(err) {
		return err
	}
	return nil
}

// noteChanges writes what run's resumed session must be told of its fresh preamble, or removes the note when it
// was told everything. A run with no preamble.sha (a 0.1.81 session, started as an --agent) is told all of it.
func (bs Bots) noteChanges(run string) error {
	dir := filepath.Dir(preamblePath(bs.State, run))
	text, err := os.ReadFile(preamblePath(bs.State, run))
	if err != nil {
		return err
	}
	told, err := os.ReadFile(filepath.Join(dir, preambleSums))
	if err != nil && !os.IsNotExist(err) {
		return err
	}
	note := changes(string(told), string(text))
	if note == "" {
		if err := os.Remove(filepath.Join(dir, changedNote)); err != nil && !os.IsNotExist(err) {
			return err
		}
		return nil
	}
	return writeAtomic(filepath.Join(dir, changedNote), note)
}

// TurnPrefix is the block the next turn sent to the bot run shown in terminal starts with: what changed in its
// instructions since its session started, once. "" for a session that is no bot, or one told everything. The
// daemon calls it before each turn it sends a claude chat; serve sets Daemon.TurnPrefix to it.
func (bs Bots) TurnPrefix(terminal string) string {
	if bs.Store == nil || terminal == "" {
		return ""
	}
	run, err := bs.Store.RunOfTerminal(terminal)
	if err != nil {
		return ""
	}
	dir := filepath.Dir(preamblePath(bs.State, run.ID))
	note, err := os.ReadFile(filepath.Join(dir, changedNote))
	if err != nil {
		return ""
	}
	// The session is told now: it knows the preamble as it stands.
	if bs.started(run.ID) != nil {
		return ""
	}
	return string(note)
}

// writeAtomic writes text to path (0600) by one rename.
func writeAtomic(path, text string) error {
	f, err := os.CreateTemp(filepath.Dir(path), "."+filepath.Base(path)+"-*")
	if err != nil {
		return err
	}
	defer os.Remove(f.Name())
	if _, err := f.WriteString(text); err != nil {
		f.Close()
		return err
	}
	if err := f.Close(); err != nil {
		return err
	}
	return os.Rename(f.Name(), path)
}
