package bots

// FirstRunRules are the steps a bot's home chat starts every turn with while its first-run setup lasts
// (launch.Bots.TurnPrefix sends them; bot_setup_done ends them).
func FirstRunRules() string { return rule("first-run") }
