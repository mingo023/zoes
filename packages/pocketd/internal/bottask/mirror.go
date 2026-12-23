package bottask

import (
	"cmp"
	"slices"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

const (
	MirrorRow      = "row"
	MirrorGet      = "get"
	MirrorActivity = "activity"
	MirrorComments = "comments"
	MirrorChanges  = "changes"
)

type Mirrored struct {
	Host, BotID, TaskID, Part string
	Body                      []byte
	UpdatedAt                 int64
}

func (s *Tasks) SaveMirror(m Mirrored) error {
	return s.store.Tx(func(tx *orch.Tx) error {
		_, err := tx.Exec(`INSERT INTO bot_task_mirror (host, bot_id, task_id, part, body, updated_at) VALUES (?, ?, ?, ?, ?, ?)
			ON CONFLICT DO UPDATE SET body = excluded.body, updated_at = excluded.updated_at`, m.Host, m.BotID, m.TaskID, m.Part, string(m.Body), m.UpdatedAt)
		return err
	})
}

// host "": the newest of any host's.
func (s *Tasks) Mirror(host, botID, taskID, part string) (Mirrored, bool, error) {
	ms, err := s.mirrored(`(?1 = '' OR host = ?1) AND bot_id = ?2 AND task_id = ?3 AND part = ?4`, host, botID, taskID, part)
	if err != nil || len(ms) == 0 {
		return Mirrored{}, false, err
	}
	return slices.MaxFunc(ms, func(a, b Mirrored) int { return cmp.Compare(a.UpdatedAt, b.UpdatedAt) }), true, nil
}

func (s *Tasks) MirrorRows(botID string) ([]Mirrored, error) {
	return s.mirrored(`bot_id = ? AND part = ?`, botID, MirrorRow)
}

// AtWorkAway is each host's bots with a task that was at work or had a run still going there when last heard of. A task
// that waits on its owner is kept with its runs.
func (s *Tasks) AtWorkAway() (map[string][]string, error) {
	rows, err := s.store.DB().Query(`SELECT DISTINCT r.host, r.bot_id FROM bot_task_mirror r
		LEFT JOIN bot_task_mirror g ON g.host = r.host AND g.bot_id = r.bot_id AND g.task_id = r.task_id AND g.part = ?
		WHERE r.part = ? AND (r.body ->> 'state' = ? OR r.body ->> 'reason' IN (?, ?) OR r.body ->> 'state' IN (?, ?)
			AND EXISTS (SELECT 1 FROM json_each(g.body, '$.runs') WHERE value ->> 'state' IN (?, ?, ?)))`,
		MirrorGet, MirrorRow, proto.WorkStateWorking, proto.WorkReasonQuestion, proto.WorkReasonPermission,
		proto.WorkStateNeeds, proto.WorkStateReview, proto.WorkRunStarting, proto.WorkRunWorking, proto.WorkRunAsking)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	out := map[string][]string{}
	for rows.Next() {
		var host, bot string
		if err := rows.Scan(&host, &bot); err != nil {
			return nil, err
		}
		out[host] = append(out[host], bot)
	}
	return out, rows.Err()
}

// No taskID: all of the bot's. No host: every host's.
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
