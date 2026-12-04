package bots

import "testing"

func TestTitleNamesTheRoleAndNumbersTheNextBotOfIt(t *testing.T) {
	for _, c := range []struct {
		bot   Bot
		taken int
		want  string
	}{
		{Bot{Role: PM}, 0, "PM bot"},
		{Bot{Role: TechLead}, 0, "Tech Lead bot"},
		{Bot{Role: Dev}, 1, "Dev bot 2"},
		{Bot{Role: Dev}, 2, "Dev bot 3"},
		{Bot{Role: Role("sre")}, 0, "sre bot"},
	} {
		if got := c.bot.Title(c.taken); got != c.want {
			t.Errorf("%s with %d taken = %q, want %q", c.bot.Role, c.taken, got, c.want)
		}
	}
}
