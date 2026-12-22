package automation

import (
	"database/sql"
	"errors"
	"testing"
)

func TestAnAddWhoseStepFailsSavesNothing(t *testing.T) {
	db := newDB(t)
	s := open(t, db)
	a := morning
	a.ID = "starter_bot_1"
	failed := errors.New("no key")
	if err := s.Add(a, func(*sql.Tx) error { return failed }); !errors.Is(err, failed) {
		t.Fatalf("err = %v", err)
	}
	if all, _ := s.Snapshot(); len(all) != 0 {
		t.Fatalf("kept %+v", all)
	}
	var rows int
	if err := db.QueryRow(`SELECT COUNT(*) FROM automations`).Scan(&rows); err != nil || rows != 0 {
		t.Fatalf("saved %d, %v", rows, err)
	}
}
