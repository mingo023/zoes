package wsserver

import (
	"errors"
	"log"
	"slices"

	"pocketd/internal/proto"
)

type starter struct {
	proto.BotStarter
	every *proto.Schedule
}

var starters = []starter{
	{BotStarter: proto.BotStarter{Key: "bug-fixer", Name: "Bug fixer", Purpose: "Reproduce bugs, fix the cause and add a regression test."}},
	{
		BotStarter: proto.BotStarter{Key: "ci-watcher", Name: "CI watcher", Purpose: "Find failing checks, explain the cause and suggest a fix.", Schedule: "Every hour"},
		every:      &proto.Schedule{Kind: "interval", EveryMin: 60},
	},
	{BotStarter: proto.BotStarter{Key: "reviewer", Name: "Reviewer", Purpose: "Review changes for bugs and missing tests. Cite files and lines."}},
	{
		BotStarter: proto.BotStarter{Key: "dependency-updater", Name: "Dependency updater", Purpose: "Check for dependency updates and test compatible upgrades.", Schedule: "Mondays at 09:00"},
		every:      &proto.Schedule{Kind: "days", Days: []int{1}, Time: "09:00"},
	},
	{
		BotStarter: proto.BotStarter{Key: "docs-keeper", Name: "Docs keeper", Purpose: "Find outdated instructions and update them against the code.", Schedule: "Fridays at 09:00"},
		every:      &proto.Schedule{Kind: "days", Days: []int{5}, Time: "09:00"},
	},
	{BotStarter: proto.BotStarter{Key: "release-notes", Name: "Release notes", Purpose: "Summarize changes since the last release for people using the app."}},
}

func starterList() []proto.BotStarter {
	list := make([]proto.BotStarter, len(starters))
	for i, s := range starters {
		list[i] = s.BotStarter
	}
	return list
}

func starterNamed(key string) (starter, bool) {
	i := slices.IndexFunc(starters, func(s starter) bool { return s.Key == key })
	if i < 0 {
		return starter{}, false
	}
	return starters[i], true
}

const starterWakeID = "starter_"

var errNoProject = errors.New("Choose a project to turn this on.")

// starterWakes are the starter schedules that have no project yet, each as an automation that is off and in no
// folder. Only clients are told of them: the scheduler has none to fire.
func (s *Server) starterWakes() []proto.Automation {
	if s.Bots == nil {
		return nil
	}
	kept, err := s.Bots.Starters()
	if err != nil {
		log.Printf("bots: reading the starter schedules: %v", err)
		return nil
	}
	bots, err := s.Bots.Bots()
	if err != nil {
		log.Printf("bots: reading the starter schedules: %v", err)
		return nil
	}
	var wakes []proto.Automation
	for _, b := range bots {
		if from, ok := starterNamed(kept[b.ID]); ok && from.every != nil {
			wakes = append(wakes, proto.Automation{ID: starterWakeID + b.ID, Name: from.Name, Prompt: from.Purpose, Provider: b.Harness(), Schedule: *from.every, BotID: b.ID})
		}
	}
	return wakes
}

func (s *Server) starterWake(id string) (proto.Automation, bool) {
	wakes := s.starterWakes()
	i := slices.IndexFunc(wakes, func(a proto.Automation) bool { return a.ID == id })
	if i < 0 {
		return proto.Automation{}, false
	}
	return wakes[i], true
}
