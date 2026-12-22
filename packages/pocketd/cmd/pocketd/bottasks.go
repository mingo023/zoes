package main

import (
	"cmp"
	"context"
	"log"

	"pocketd/internal/botstore"
	"pocketd/internal/bottask"
	"pocketd/internal/hosts"
	"pocketd/internal/orch"
	"pocketd/internal/wsserver"
)

// wireBotTasks serves the tasks of this computer's bots and keeps up with those of the bots linked hosts run. It feeds
// them from the sink and the engine, so it must run before any agent is added.
func wireBotTasks(ctx context.Context, o *orchestrator, ws *wsserver.Server, tasks *bottask.Tasks, bots *botstore.Store) {
	tasks.Notify = ws.BotTasksChanged
	ws.BotTasks, o.tools.Tasks = tasks, tasks
	followBotTasks(o, tasks)
	if ws.Hosts != nil {
		keeper := hosts.NewTaskKeeper(ws.Hosts.Manager, tasks, botsByHost(bots), ws.BotTasksChanged)
		ws.TaskHosts = keeper
		bots.Subscribe(keeper.Nudge)
		go keeper.Run(ctx)
	}
}

func followBotTasks(o *orchestrator, tasks bottask.Service) {
	turn, worked, changed := o.sink.OnTurn, o.sink.OnWork, o.engine.OnChange
	o.sink.OnTurn = func(c orch.TurnChange) {
		turn(c)
		tasks.Turn(c)
	}
	o.sink.OnWork = func(session string) {
		worked(session)
		tasks.Worked(session)
	}
	o.engine.OnChange = func(c orch.Change) {
		changed(c)
		tasks.Changed(c)
	}
	o.engine.Keep = tasks.Keep
}

// botsByHost are the bots each linked host runs.
func botsByHost(store *botstore.Store) func() map[string][]hosts.Hosted {
	return func() map[string][]hosts.Hosted {
		bots, err := store.Bots()
		if err != nil {
			log.Printf("bots: tasks: %v", err)
		}
		on := map[string][]hosts.Hosted{}
		for _, b := range bots {
			if b.RunsOn != "" {
				on[b.RunsOn] = append(on[b.RunsOn], hosts.Hosted{ID: b.ID, Paused: b.Paused, TasksAtOnce: cmp.Or(b.TasksAtOnce, 1)})
			}
		}
		return on
	}
}
