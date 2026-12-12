package orchhost

import (
	"path/filepath"
	"strings"
	"testing"

	"pocketd/internal/hostlink"
	"pocketd/internal/machinepolicy"
	"pocketd/internal/proto"
	"pocketd/internal/statedb/dbtest"
)

func TestLinkedTasksCheckTheDestinationsOwnPolicyForTheSourceHost(t *testing.T) {
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	h := &Host{Policy: machinepolicy.New(db, nil)}
	link := hostlink.Record{ID: "link-one", SourceID: "vps1", TargetID: "vps2"}
	for _, policy := range []string{"ask", "nothing", "run"} {
		if err := h.Policy.Set(proto.MachinePolicy{MachineID: "vps1", AgentsFromOthers: policy, HighestAccess: "edits"}, "owner:test"); err != nil {
			t.Fatal(err)
		}
		access, err := h.linkAccess(t.Context(), link, "caller", "/project", "title", "full")
		if policy == "run" {
			if err != nil || access != "edits" {
				t.Fatalf("access %q: %v", access, err)
			}
		} else if err == nil {
			t.Fatalf("policy %s allowed a linked task", policy)
		}
	}
	if _, err := h.linkAccess(t.Context(), hostlink.Record{ID: "other", SourceID: "other", TargetID: "vps2"}, "caller", "/project", "title", "full"); err == nil || !strings.Contains(err.Error(), "permission cards") {
		t.Fatalf("another host claimed vps1's policy: %v", err)
	}
}

func TestALinkCannotFollowOrCancelATaskOwnedByAnotherLink(t *testing.T) {
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	links := hostlink.New(db, t.TempDir(), t.TempDir())
	h := &Host{Links: links, Policy: machinepolicy.New(db, nil)}
	for _, verb := range []string{"follow", "cancel"} {
		_, err := h.LinkTask(t.Context(), hostlink.Record{ID: "other", SourceID: "other", TargetID: "vps2"}, hostlink.Request{Verb: verb, TaskID: "private"})
		if err == nil {
			t.Fatalf("%s exposed another link's task", verb)
		}
	}
}
