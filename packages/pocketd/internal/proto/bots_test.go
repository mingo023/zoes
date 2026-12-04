package proto

import (
	"encoding/json"
	"slices"
	"testing"

	"pocketd/internal/bots"
)

// A session's bot summary shows the bot's own name, and the role's name only for a bot saved before bots had one.
func TestABotSummaryShowsTheBotsOwnName(t *testing.T) {
	if got := BotOf(&bots.Bot{Role: bots.TechLead, Name: "Ada", Team: "team-a1b2c3"}); got.Name != "Ada" || got.Role != "tech-lead" || got.Team != "team-a1b2c3" {
		t.Fatalf("BotOf = %+v, want Ada as tech-lead of team-a1b2c3", got)
	}
	if got := BotOf(&bots.Bot{Role: bots.TechLead}); got.Name != bots.TechLead.Spec().Name {
		t.Fatalf("BotOf without a name = %q, want the role's %q", got.Name, bots.TechLead.Spec().Name)
	}
	if BotOf(nil) != nil {
		t.Fatal("BotOf(nil) is not nil")
	}
}

// pocketd offers bots.v2 beside bots.v1, which the shipped desktop still speaks.
func TestServerCapsOfferBotsV2BesideBotsV1(t *testing.T) {
	if !slices.Contains(ServerCaps, CapBotsV2) || !slices.Contains(ServerCaps, CapBots) {
		t.Fatalf("ServerCaps = %v, want both %s and %s", ServerCaps, CapBots, CapBotsV2)
	}
}

// A group with no members is sent with an empty array, never null, which clients refuse.
func TestAGroupWithNoMembersIsSentWithAnEmptyList(t *testing.T) {
	got, err := json.Marshal(NewGroupList([]GroupInfo{{ID: "g1", Name: "Scouts", CreatedAt: 1}}))
	if err != nil {
		t.Fatal(err)
	}
	want := `{"type":"group.list","groups":[{"id":"g1","name":"Scouts","githubIdentity":"","members":[],"createdAt":1}]}`
	if string(got) != want {
		t.Fatalf("group.list = %s, want %s", got, want)
	}
}

// The hand-off codes are botstore's strings, so a client compares them with its own constants.
func TestTheHandOffCodesAreTheWireStrings(t *testing.T) {
	if CodeNotAMember != "not_a_member" || CodeChainTooDeep != "chain_too_deep" || CodeChainLoop != "chain_loop" {
		t.Fatalf("codes = %q %q %q", CodeNotAMember, CodeChainTooDeep, CodeChainLoop)
	}
}
