package proto

import (
	"encoding/json"
	"slices"
	"strings"
	"testing"

	"pocketd/internal/bots"
)

// A session's bot summary shows the bot's own name and id, and the role's name only for a bot saved before bots had
// one.
func TestABotSummaryShowsTheBotsOwnNameAndID(t *testing.T) {
	got := BotOf(&bots.Bot{Role: bots.TechLead, Name: "Ada", Team: "team-a1b2c3", ID: "bot_a"})
	if got.Name != "Ada" || got.Role != "tech-lead" || got.Team != "team-a1b2c3" || got.ID != "bot_a" {
		t.Fatalf("BotOf = %+v, want Ada (bot_a) as tech-lead of team-a1b2c3", got)
	}
	if raw, _ := json.Marshal(got); !strings.Contains(string(raw), `"botId":"bot_a"`) {
		t.Fatalf("summary.bot = %s, want botId", raw)
	}
	if got := BotOf(&bots.Bot{Role: bots.TechLead}); got.Name != bots.TechLead.Spec().Name || got.ID != "" {
		t.Fatalf("BotOf without a name or id = %+v, want the role's name %q and no id", got, bots.TechLead.Spec().Name)
	}
	if raw, _ := json.Marshal(BotOf(&bots.Bot{Role: bots.TechLead})); strings.Contains(string(raw), "botId") {
		t.Fatalf("a 0.1.81 bot without an id sent %s", raw)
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
