package wsserver

import (
	"path/filepath"
	"testing"

	sessionmove "pocketd/internal/move"
	"pocketd/internal/peer"
	"pocketd/internal/statedb/dbtest"
)

func TestMoveVerbsRequireBothAnOwnerAndTheCapability(t *testing.T) {
	for _, capable := range []bool{false, true} {
		t.Run(map[bool]string{false: "old owner", true: "capable owner"}[capable], func(t *testing.T) {
			_, _, p := local(t, peer.OwnerOf(1), func(s *Server) {
				var err error
				s.Moves, err = sessionmove.Open(dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db")), nil)
				if err != nil {
					t.Fatal(err)
				}
			})
			defer p.ws.CloseNow()
			caps := "[]"
			if capable {
				caps = `["session-move.v1"]`
			}
			p.send(`{"type":"hello","id":"h","clientId":"test","protocolVersion":3,"caps":` + caps + `}`)
			p.recv()
			p.recv()
			if capable {
				if f := p.recv(); f["type"] != "session.move.list" {
					t.Fatal(f)
				}
			}
			p.send(`{"type":"session.move.list","id":"m"}`)
			reply := p.recv()
			want := "error"
			if capable {
				want = "session.move.list"
			}
			if reply["type"] != want {
				t.Fatal(reply)
			}
		})
	}
}
