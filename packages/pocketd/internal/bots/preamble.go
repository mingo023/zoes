package bots

import "pocketd/internal/botstore"

// Roster is one group a bot is in, as its preamble shows it.
type Roster struct {
	Group   botstore.Group
	Members []botstore.Bot
	Leads   bool
}

// PreambleInput is everything a run's preamble says.
type PreambleInput struct {
	Bot    botstore.Bot
	Run    botstore.Run
	Folder string
	Soul   string
	Memory string
	Groups []Roster
}

// Preamble is a stub until Step 3.
func Preamble(in PreambleInput) string { return "" }
