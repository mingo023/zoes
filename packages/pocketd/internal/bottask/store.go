package bottask

import (
	"cmp"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

type querier interface {
	QueryRow(query string, args ...any) *sql.Row
	Query(query string, args ...any) (*sql.Rows, error)
}

type scanner interface{ Scan(dest ...any) error }

func asJSON(v any) string {
	b, _ := json.Marshal(v)
	if string(b) == "null" {
		return ""
	}
	return string(b)
}

func fromJSON(raw string, v any) error {
	if raw == "" {
		return nil
	}
	return json.Unmarshal([]byte(raw), v)
}

func all[T any](q querier, scan func(scanner) (T, error), query string, args ...any) ([]T, error) {
	rows, err := q.Query(query, args...)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []T
	for rows.Next() {
		v, err := scan(rows)
		if err != nil {
			return nil, err
		}
		out = append(out, v)
	}
	return out, rows.Err()
}

const taskCols = `id, bot_id, title, request, files, project, origin, origin_id, origin_name, goal_id, state, reason, reason_text, reason_branch, round, reminded, start_fails, standing, skipped, changed_since, COALESCE(queue_ord, 0), owes, last_reply, decision, created_at, state_at, updated_at`

func scanTask(row scanner) (Task, error) {
	var t Task
	var files, decision string
	if err := row.Scan(&t.ID, &t.BotID, &t.Title, &t.Request, &files, &t.ProjectID, &t.Origin, &t.OriginID, &t.OriginName, &t.GoalID, &t.State, &t.Reason, &t.ReasonText, &t.ReasonBranch,
		&t.Round, &t.RemindedRound, &t.StartFailsInARow, &t.Standing, &t.Skipped, &t.ChangedSince, &t.QueueOrd, &t.Owes, &t.LastReply, &decision, &t.CreatedAt, &t.StateAt, &t.UpdatedAt); err != nil {
		return t, err
	}
	return t, errors.Join(fromJSON(files, &t.Files), fromJSON(decision, &t.Decision))
}

func tasks(q querier, where string, args ...any) ([]Task, error) {
	return all(q, scanTask, `SELECT `+taskCols+` FROM bot_tasks WHERE `+where, args...)
}

var errNoTask = refuse(orch.CodeNotFound, "This task is no longer there")

func taskOf(q querier, id string) (Task, error) {
	t, err := scanTask(q.QueryRow(`SELECT `+taskCols+` FROM bot_tasks WHERE id = ?`, id))
	if errors.Is(err, sql.ErrNoRows) {
		return t, errNoTask
	}
	return t, err
}

func putTask(tx *orch.Tx, t Task) error {
	if t.Files == nil {
		t.Files = []proto.WorkFile{}
	}
	_, err := tx.Exec(`INSERT INTO bot_tasks (id, bot_id, title, request, files, project, origin, origin_id, origin_name, goal_id, state, reason, reason_text, reason_branch, round, reminded, start_fails, standing, skipped, changed_since, queue_ord, owes, last_reply, decision, created_at, state_at, updated_at)
		VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULLIF(?, 0), ?, ?, ?, ?, ?, ?)
		ON CONFLICT (id) DO UPDATE SET title = excluded.title, project = excluded.project, goal_id = excluded.goal_id, state = excluded.state, reason = excluded.reason, reason_text = excluded.reason_text, reason_branch = excluded.reason_branch, round = excluded.round,
			reminded = excluded.reminded, start_fails = excluded.start_fails, standing = excluded.standing, skipped = excluded.skipped, changed_since = excluded.changed_since, queue_ord = excluded.queue_ord,
			owes = excluded.owes, last_reply = excluded.last_reply, decision = excluded.decision, state_at = excluded.state_at, updated_at = excluded.updated_at`,
		t.ID, t.BotID, t.Title, t.Request, asJSON(t.Files), t.ProjectID, t.Origin, t.OriginID, t.OriginName, t.GoalID, t.State, t.Reason, t.ReasonText, t.ReasonBranch, t.Round, t.RemindedRound, t.StartFailsInARow, t.Standing,
		t.Skipped, t.ChangedSince, t.QueueOrd, t.Owes, t.LastReply, asJSON(t.Decision), t.CreatedAt, t.StateAt, t.UpdatedAt)
	return err
}

const runCols = `id, task_id, round, kind, actor, actor_name, agent, session_id, worker_id, branch_id, state, report, error, worked_ms, usage, last_turn, turn, told, continued, counted, started_at, ended_at`

func scanRun(row scanner) (Run, error) {
	var r Run
	var usage string
	if err := row.Scan(&r.ID, &r.TaskID, &r.Round, &r.Kind, &r.Actor, &r.ActorName, &r.Agent, &r.Session, &r.DelegationID, &r.BranchID, &r.State, &r.Report, &r.Error, &r.WorkedMs,
		&usage, &r.LastTurn, &r.Turn, &r.Told, &r.Continued, &r.Counted, &r.StartedAt, &r.EndedAt); err != nil {
		return r, err
	}
	return r, fromJSON(usage, &r.Usage)
}

func runs(q querier, taskID string) ([]Run, error) {
	return all(q, scanRun, `SELECT `+runCols+` FROM bot_task_runs WHERE task_id = ? ORDER BY started_at, rowid`, taskID)
}

func putRun(tx *orch.Tx, r Run) error {
	_, err := tx.Exec(`INSERT INTO bot_task_runs (`+runCols+`) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
		ON CONFLICT (id) DO UPDATE SET round = excluded.round, session_id = excluded.session_id, worker_id = excluded.worker_id, branch_id = excluded.branch_id, state = excluded.state, report = excluded.report,
			error = excluded.error, worked_ms = excluded.worked_ms, usage = excluded.usage, last_turn = excluded.last_turn, turn = excluded.turn, told = excluded.told, counted = excluded.counted, ended_at = excluded.ended_at`,
		r.ID, r.TaskID, r.Round, r.Kind, r.Actor, r.ActorName, r.Agent, r.Session, r.DelegationID, r.BranchID, r.State, r.Report, r.Error, r.WorkedMs, asJSON(r.Usage), r.LastTurn, r.Turn, r.Told,
		r.Continued, r.Counted, r.StartedAt, r.EndedAt)
	return err
}

func branches(q querier, taskID string) ([]Branch, error) {
	return all(q, func(row scanner) (Branch, error) {
		var b Branch
		var pr string
		if err := row.Scan(&b.ID, &b.TaskID, &b.Project, &b.Tree, &b.Name, &b.Base, &b.Returned, &pr); err != nil {
			return b, err
		}
		return b, fromJSON(pr, &b.PR)
	}, `SELECT id, task_id, project, tree, branch, base, returned, pr FROM bot_task_branches WHERE task_id = ? ORDER BY rowid`, taskID)
}

func putBranch(tx *orch.Tx, b Branch) error {
	pr := ""
	if b.PR != (proto.PRRef{}) {
		pr = asJSON(b.PR)
	}
	_, err := tx.Exec(`INSERT INTO bot_task_branches (id, task_id, project, tree, branch, base, returned, pr) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
		ON CONFLICT (id) DO UPDATE SET tree = excluded.tree, branch = excluded.branch, returned = excluded.returned, pr = excluded.pr`,
		b.ID, b.TaskID, b.Project, b.Tree, b.Name, b.Base, b.Returned, pr)
	return err
}

func handins(q querier, taskID string) ([]Handin, error) {
	return all(q, func(row scanner) (Handin, error) {
		var h Handin
		var decisions, open, checks, facts string
		if err := row.Scan(&h.ID, &h.TaskID, &h.Round, &h.RunID, &h.Summary, &decisions, &open, &checks, &facts, &h.CreatedAt); err != nil {
			return h, err
		}
		return h, errors.Join(fromJSON(decisions, &h.Decisions), fromJSON(open, &h.Open), fromJSON(checks, &h.Checks), fromJSON(facts, &h.Facts))
	}, `SELECT id, task_id, round, run_id, summary, decisions, open, checks, facts, created_at FROM bot_task_handins WHERE task_id = ? ORDER BY round, created_at, rowid`, taskID)
}

func putHandin(tx *orch.Tx, h Handin) error {
	_, err := tx.Exec(`INSERT INTO bot_task_handins (id, task_id, round, run_id, summary, decisions, open, checks, facts, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
		ON CONFLICT (id) DO UPDATE SET checks = excluded.checks, facts = excluded.facts`,
		h.ID, h.TaskID, h.Round, h.RunID, h.Summary, asJSON(h.Decisions), asJSON(h.Open), asJSON(h.Checks), asJSON(h.Facts), h.CreatedAt)
	return err
}

func proofs(q querier, taskID string) ([]Proof, error) {
	return all(q, func(row scanner) (Proof, error) {
		var p Proof
		return p, row.Scan(&p.ID, &p.TaskID, &p.Round, &p.RunID, &p.Kind, &p.Caption, &p.Name, &p.Size, &p.FileID, &p.URL, &p.Command, &p.Output, &p.At, &p.By)
	}, `SELECT p.id, p.task_id, p.round, p.run_id, p.kind, p.caption, p.name, p.size, p.file_id, p.url, p.command, p.output, p.created_at, COALESCE(r.actor_name, '')
		FROM bot_task_proof p LEFT JOIN bot_task_runs r ON r.id = p.run_id WHERE p.task_id = ? ORDER BY p.round, p.created_at, p.rowid`, taskID)
}

func putProof(tx *orch.Tx, p Proof) error {
	_, err := tx.Exec(`INSERT INTO bot_task_proof (id, task_id, round, run_id, kind, caption, name, size, file_id, url, command, output, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
		p.ID, p.TaskID, p.Round, p.RunID, p.Kind, p.Caption, p.Name, p.Size, p.FileID, p.URL, p.Command, p.Output, p.At)
	return err
}

func comments(q querier, taskID, where string, args ...any) ([]Comment, error) {
	return all(q, func(row scanner) (Comment, error) {
		var c Comment
		var notes string
		if err := row.Scan(&c.TaskID, &c.ID, &c.Round, &c.Kind, &c.Author, &c.Text, &notes, &c.At, &c.SentAt); err != nil {
			return c, err
		}
		return c, fromJSON(notes, &c.Notes)
	}, `SELECT task_id, id, round, kind, author, body, notes, created_at, sent_at FROM bot_task_comments WHERE task_id = ? AND `+where, append([]any{taskID}, args...)...)
}

func putComment(tx *orch.Tx, c Comment) (added bool, err error) {
	if c.Notes == nil {
		c.Notes = []proto.WorkNote{}
	}
	r, err := tx.Exec(`INSERT INTO bot_task_comments (task_id, id, round, kind, author, body, notes, created_at, sent_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING`,
		c.TaskID, c.ID, c.Round, c.Kind, c.Author, c.Text, asJSON(c.Notes), c.At, c.SentAt)
	if err != nil {
		return false, err
	}
	n, err := r.RowsAffected()
	return n > 0, err
}

func putSent(tx *orch.Tx, c *Comment, at int64) error {
	if c == nil {
		return nil
	}
	_, err := tx.Exec(`UPDATE bot_task_comments SET sent_at = ? WHERE task_id = ? AND id = ?`, at, c.TaskID, c.ID)
	return err
}

func findings(q querier, taskID string) ([]Finding, error) {
	return all(q, func(row scanner) (Finding, error) {
		var f Finding
		return f, row.Scan(&f.ID, &f.TaskID, &f.RunID, &f.BranchID, &f.Head, &f.Path, &f.Line, &f.Side, &f.Text, &f.CreatedAt, &f.Agent)
	}, `SELECT f.id, f.task_id, f.run_id, f.branch_id, f.head, f.path, f.line, f.side, f.body, f.created_at, COALESCE(r.agent, '')
		FROM bot_task_findings f LEFT JOIN bot_task_runs r ON r.id = f.run_id WHERE f.task_id = ? ORDER BY f.created_at, f.rowid`, taskID)
}

func putFinding(tx *orch.Tx, f Finding) error {
	_, err := tx.Exec(`INSERT INTO bot_task_findings (id, task_id, run_id, branch_id, head, path, line, side, body, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
		f.ID, f.TaskID, f.RunID, f.BranchID, f.Head, f.Path, f.Line, f.Side, f.Text, f.CreatedAt)
	return err
}

func logEvent(tx *orch.Tx, t Task, e proto.WorkEvent) error {
	if e.ID == "" {
		// Ids in the order they are written: many events share a millisecond.
		var n int64
		if err := tx.QueryRow(`SELECT COALESCE(MAX(rowid), 0) + 1 FROM bot_task_events`).Scan(&n); err != nil {
			return err
		}
		e.ID = fmt.Sprintf("be_%012x", n)
	}
	e.Round = cmp.Or(e.Round, t.Round)
	_, err := tx.Exec(`INSERT INTO bot_task_events (task_id, id, at, body) VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING`, t.ID, e.ID, e.At, asJSON(e))
	return err
}

func marked(q querier, name string) bool {
	var one int
	return q.QueryRow(`SELECT 1 FROM bot_task_marks WHERE name = ?`, name).Scan(&one) == nil
}

func mark(tx *orch.Tx, name string, at int64) error {
	_, err := tx.Exec(`INSERT INTO bot_task_marks (name, at) VALUES (?, ?) ON CONFLICT DO NOTHING`, name, at)
	return err
}

// SQLite uses the delegations' partial index only when told what it leaves out.
const ofTask = `bot_task = ? AND bot_task != ''`

// dropTask removes the task with everything it owns but its files, which it names.
func dropTask(tx *orch.Tx, t Task) (files []string, err error) {
	ps, err := proofs(tx, t.ID)
	if err != nil {
		return nil, err
	}
	for _, p := range ps {
		if p.FileID != "" {
			files = append(files, p.FileID)
		}
	}
	for _, f := range t.Files {
		files = append(files, f.FileID)
	}
	for _, table := range []string{"runs", "branches", "handins", "proof", "comments", "findings", "events"} {
		if _, err := tx.Exec(`DELETE FROM bot_task_`+table+` WHERE task_id = ?`, t.ID); err != nil {
			return nil, err
		}
	}
	if _, err := tx.Exec(`DELETE FROM bot_tasks WHERE id = ?`, t.ID); err != nil {
		return nil, err
	}
	// A worker that outlives its task is none's again, and opens no new one.
	if _, err := tx.Exec(`UPDATE delegations SET bot_task = ? WHERE `+ofTask, orch.NoTask, t.ID); err != nil {
		return nil, err
	}
	return files, tx.DropGoal(t.GoalID)
}
