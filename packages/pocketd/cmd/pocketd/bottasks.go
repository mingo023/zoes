package main

import (
	"cmp"
	"context"
	"log"
	"slices"

	"pocketd/internal/automation"
	"pocketd/internal/botstore"
	"pocketd/internal/bottask"
	"pocketd/internal/broker"
	"pocketd/internal/hosts"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
	"pocketd/internal/wsserver"
)

// Call it before any agent is added: the tasks are fed from the sink and the engine.
func wireBotTasks(ctx context.Context, o *orchestrator, ws *wsserver.Server, tasks *bottask.Tasks, bots *botstore.Store, autos *automation.Store) {
	tasks.Notify = ws.BotTasksChanged
	tasks.Automated = automated(autos, bots)
	ws.BotTasks, o.tools.Tasks = tasks, tasks
	followBotTasks(o, tasks)
	closed := ws.Broker.OnClose
	ws.Broker.OnTask = tasks.Asks
	ws.Broker.OnClose = func(req proto.PermissionRequest, answer string, choices map[string]string) {
		if answer == proto.AnswerExpired {
			tasks.AskExpired(broker.Asker(req), req.RequestID)
		}
		closed(req, answer, choices)
	}
	if ws.Hosts != nil {
		keeper := hosts.NewTaskKeeper(ws.Hosts.Manager, tasks, botsByHost(bots, tasks), ws.BotTasksChanged)
		ws.TaskHosts = keeper
		bots.Subscribe(keeper.Nudge)
		go keeper.Run(ctx)
	}
}

// An automation keeps only its last runs; those before them are known by the prompt it has now.
func automated(autos *automation.Store, bots *botstore.Store) func(string) []string {
	return func(session string) []string {
		run, _ := bots.RunOfAgent(session)
		as, runs := autos.Snapshot()
		var prompts []string
		for _, r := range runs {
			if r.AgentID == session && r.TurnPrompt != "" {
				prompts = append(prompts, r.TurnPrompt)
			}
		}
		for _, a := range as {
			if a.BotID != "" && a.BotID == run.BotID && a.ResultsTo == proto.ResultsHome {
				prompts = append(prompts, a.Prompt, a.Prompt+"\n\n"+automation.QuietAsk)
			}
		}
		return prompts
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

// A bot that moved stays with its old host too, until its work there was stopped.
func botsByHost(store *botstore.Store, tasks *bottask.Tasks) func() map[string][]hosts.Hosted {
	return func() map[string][]hosts.Hosted {
		bots, err := store.Bots()
		if err != nil {
			log.Printf("bots: tasks: %v", err)
		}
		away, err := tasks.AtWorkAway()
		if err != nil {
			log.Printf("bots: tasks: %v", err)
		}
		on := map[string][]hosts.Hosted{}
		for _, b := range bots {
			h := hosts.Hosted{ID: b.ID, Paused: b.Paused, TasksAtOnce: cmp.Or(b.TasksAtOnce, 1)}
			if b.RunsOn != "" {
				on[b.RunsOn] = append(on[b.RunsOn], h)
			}
			h.Left = true
			for host, at := range away {
				if host != b.RunsOn && slices.Contains(at, b.ID) {
					on[host] = append(on[host], h)
				}
			}
		}
		return on
	}
}
