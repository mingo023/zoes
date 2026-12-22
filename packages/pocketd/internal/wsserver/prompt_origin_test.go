package wsserver

import (
	"testing"

	"pocketd/internal/orch"
	"pocketd/internal/peer"
	"pocketd/internal/proto"
)

func TestOnlyTheLinkedParentsPocketdMarksAPromptAsAboutATicket(t *testing.T) {
	msg, err := proto.DecodeClient([]byte(`{"type":"agent.prompt","id":"p","agentId":"a","text":"Ticket #1","aboutTicket":true}`))
	if err != nil || !msg.AboutTicket {
		t.Fatalf("parsed %+v, %v", msg, err)
	}
	owner := peer.OwnerOf(1)
	for _, c := range []struct {
		name   string
		conn   *conn
		origin string
	}{
		{"the parent's pocketd", &conn{clientID: "pocketd-host-link", who: owner}, orch.OriginTicket},
		{"the owner's desktop", &conn{clientID: proto.ClientDesktop, who: owner}, orch.OriginUser},
		{"a phone under the link's name", &conn{clientID: "pocketd-host-link", who: peer.Principal{Kind: peer.Device}}, orch.OriginUser},
		{"an agent under the link's name", &conn{clientID: "pocketd-host-link", who: peer.Delegated("t")}, orch.OriginUser},
		{"a direct link under its name", &conn{clientID: "pocketd-host-link", who: owner, direct: &directConn{}}, orch.OriginUser},
	} {
		if got := c.conn.promptPayload(msg); got.Origin != c.origin {
			t.Errorf("%s: origin %q, want %q", c.name, got.Origin, c.origin)
		}
	}
}
