package orchhost

import (
	"testing"

	sessionmove "pocketd/internal/move"
	"pocketd/internal/proto"
)

func TestAHostCannotClaimALocalOrAnotherHostsProjectGrant(t *testing.T) {
	source := sessionmove.Source{Summary: proto.AgentSummary{ProjectID: "p1"}}
	local := taskProjectGrant(source)
	source.Machine = "vps"
	vps := taskProjectGrant(source)
	source.Machine = "build-box"
	other := taskProjectGrant(source)
	if local == vps || vps == other {
		t.Fatal(local, vps, other)
	}
	source.Summary.ProjectID = ""
	if taskProjectGrant(source) != "" {
		t.Fatal("created a grant for an unknown project")
	}
}
