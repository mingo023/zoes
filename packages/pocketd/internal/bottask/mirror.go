package bottask

import (
	"cmp"
	"slices"

	"pocketd/internal/orch"
)

// The parts of a task a mirror keeps, each as the JSON of its reply; MirrorRow is a proto.WorkRow.
const (
	MirrorRow      = "row"
	MirrorGet      = "get"
	MirrorActivity = "activity"
	MirrorComments = "comments"
	MirrorChanges  = "changes"
)

// Mirrored is what a linked host last said of a part of one of its bots' tasks, read while it is offline.
type Mirrored struct {
	Host, BotID, TaskID, Part string
	Body                      []byte
	UpdatedAt                 int64
}

// SaveMirror keeps m in place of what the same host said of that part before.
func (s *Tasks) SaveMirror(m Mirrored) error {
	return s.store.Tx(func(tx *orch.Tx) error {
		_, err := tx.Exec(`INSERT INTO bot_task_mirror (host, bot_id, task_id, part, body, updated_at) VALUES (?, ?, ?, ?, ?, ?)
			ON CONFLICT DO UPDATE SET body = excluded.body, updated_at = excluded.updated_at`, m.Host, m.BotID, m.TaskID, m.Part, string(m.Body), m.UpdatedAt)
		return err
	})
}

// Mirror is a kept part, the newest of any host's for host "".
func (s *Tasks) Mirror(host, botID, taskID, part string) (Mirrored, bool, error) {
	ms, err := s.mirrored(`(?1 = '' OR host = ?1) AND bot_id = ?2 AND task_id = ?3 AND part = ?4`, host, botID, taskID, part)
	if err != nil || len(ms) == 0 {
		return Mirrored{}, false, err
	}
	return slices.MaxFunc(ms, func(a, b Mirrored) int { return cmp.Compare(a.UpdatedAt, b.UpdatedAt) }), true, nil
}

// MirrorRows are the rows kept of the bot's tasks, from every host it ran on.
func (s *Tasks) MirrorRows(botID string) ([]Mirrored, error) {
	return s.mirrored(`bot_id = ? AND part = ?`, botID, MirrorRow)
}

// DropMirror forgets a task as host told it: with no taskID all of the bot's, with no host every host's.
func (s *Tasks) DropMirror(host, botID, taskID string) error {
	return s.store.Tx(func(tx *orch.Tx) error { return dropMirror(tx, host, botID, taskID) })
}

func dropMirror(tx *orch.Tx, host, botID, taskID string) error {
	_, err := tx.Exec(`DELETE FROM bot_task_mirror WHERE (?1 = '' OR host = ?1) AND bot_id = ?2 AND (?3 = '' OR task_id = ?3)`, host, botID, taskID)
	return err
}

func (s *Tasks) mirrored(where string, args ...any) ([]Mirrored, error) {
	rows, err := s.store.DB().Query(`SELECT host, bot_id, task_id, part, body, updated_at FROM bot_task_mirror WHERE `+where, args...)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []Mirrored
	for rows.Next() {
		var m Mirrored
		if err := rows.Scan(&m.Host, &m.BotID, &m.TaskID, &m.Part, &m.Body, &m.UpdatedAt); err != nil {
			return nil, err
		}
		out = append(out, m)
	}
	return out, rows.Err()
}
