package bots

// FirstRunRules are the steps the owner's turns in a bot's home chat start with while its first-run setup lasts:
// launch.Bots.TurnPrefixFor sends them on at most three owner turns, and bot_setup_done ends them sooner.
func FirstRunRules() string { return rule("first-run") }
