package launch

import (
	"testing"

	"pocketd/internal/bots"
	"pocketd/internal/proto"
)

func TestBotTitleNumbersTheNextBotOfARoleInItsTeam(t *testing.T) {
	live := []proto.AgentSummary{
		{Bot: &proto.Bot{Role: "dev", Name: "Dev", Team: "team-a"}},
		{Bot: &proto.Bot{Role: "dev", Name: "Dev", Team: "team-b"}},
		{Bot: &proto.Bot{Role: "qa", Name: "QA", Team: "team-a"}},
		{},
	}
	for _, c := range []struct {
		bot  *bots.Bot
		want string
	}{
		{&bots.Bot{Role: bots.Dev, Team: "team-a"}, "Dev bot 2"},
		{&bots.Bot{Role: bots.QA, Team: "team-a"}, "QA bot 2"},
		{&bots.Bot{Role: bots.PM, Team: "team-a"}, "PM bot"},
		{&bots.Bot{Role: bots.Dev}, "Dev bot"},
		{nil, ""},
	} {
		if got := botTitle(c.bot, live); got != c.want {
			t.Errorf("botTitle(%+v) = %q, want %q", c.bot, got, c.want)
		}
	}
}
