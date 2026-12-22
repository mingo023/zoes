package mcp

import (
	"context"
	"net/url"
	"path/filepath"
	"slices"
	"strings"

	"pocketd/internal/bots"
	"pocketd/internal/botstore"
	"pocketd/internal/bottask"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

func init() { botToolLists = append(botToolLists, botTaskTools) }

const startAsked = "Your owner starts new work: they were asked to start this one. End your turn; you are told when they do."

const taskArg = `"task":{"type":"string","description":"The task's id, bt_…; leave out when this session is on exactly one."}`

func botTaskTools() []Tool {
	return []Tool{
		{Name: "bot_task_open", Group: "bots",
			Description: "Bots only. Open a task for work you do yourself, so your owner can follow it and review what you hand in. delegate_task and goal_open open one by themselves.",
			Schema: `{"type":"object","required":["request"],"properties":{"title":{"type":"string"},"request":{"type":"string","description":"What your owner asked for, in their words."},` +
				`"criteria":{"type":"array","items":{"type":"string"},"description":"What must hold for it to be done."},"project":{"type":"string","description":"Absolute path of the project; your own when left out."},"clientRequestId":{"type":"string"}}}`,
			Run: openBotTask},
		{Name: "bot_task_attach", Group: "bots",
			Description: "A bot or its worker. Add proof to the task for your owner to look at: one of path (a file or screenshot, up to 8 MB), url, or command with its output.",
			Schema: `{"type":"object","properties":{` + taskArg + `,"path":{"type":"string","description":"Absolute, or relative to your folder."},"url":{"type":"string"},` +
				`"command":{"type":"string"},"output":{"type":"string","maxLength":8000},"caption":{"type":"string","maxLength":8000}}}`,
			Run: attachProof},
		{Name: "bot_task_submit", Group: "bots",
			Description: "Bots only. Hand the task in for your owner to review: what changed and why, each criterion with what you saw, what you decided and what stays open. It reaches them when your turn ends. Refused while a worker of the task still runs.",
			Schema: `{"type":"object","required":["summary"],"properties":{` + taskArg + `,"summary":{"type":"string"},"checks":{"type":"array","items":{"type":"object","required":["criterion","status"],"properties":{` +
				`"criterion":{"type":"string","description":"Its id or its text."},"status":{"type":"string","enum":["passed","failed","unchecked"]},"how":{"type":"string"},"command":{"type":"string"},"commit":{"type":"string"}}}},` +
				`"decisions":{"type":"array","items":{"type":"string"}},"open":{"type":"array","items":{"type":"string"}}}}`,
			Run: submitBotTask},
		{Name: "bot_task_nothing", Group: "bots",
			Description: "Bots only. End a task that came to nothing your owner needs to see, such as a check that found no problem. Say why in reason.",
			Schema:      `{"type":"object","required":["reason"],"properties":{` + taskArg + `,"reason":{"type":"string"}}}`,
			Run:         endBotTask},
		{Name: "bot_task_findings", Group: "bots",
			Description: "Only when you were asked for a second opinion on a task. Record what you found, each with its file, line and side of the diff.",
			Schema: `{"type":"object","required":["findings"],"properties":{"findings":{"type":"array","items":{"type":"object","required":["path","line","side","text"],"properties":{` +
				`"path":{"type":"string"},"line":{"type":"integer","minimum":1},"side":{"type":"string","enum":["old","new"]},"text":{"type":"string"}}}}}}`,
			Run: recordFindings},
		{Name: "bot_task_read", Group: "bots",
			Description: "A bot or its worker. Read the task: the request, its criteria, the last hand-in, what your owner sent back and the comments.",
			Schema:      `{"type":"object","properties":{` + taskArg + `}}`,
			Run:         readBotTask},
	}
}

func tasksOf(c *Call) (*bottask.Tasks, error) {
	if c.Tasks == nil {
		return nil, fail(orch.CodeUnavailable, "This host keeps no bot tasks")
	}
	return c.Tasks, nil
}

func taskReply(t bottask.Task) map[string]any {
	return map[string]any{"task": t.ID, "title": t.Title, "state": t.State, "round": t.Round}
}

// taskArgs decodes the arguments into p and gives the tasks to act on.
func taskArgs(c *Call, p any) (*bottask.Tasks, error) {
	if err := c.args(p); err != nil {
		return nil, err
	}
	return tasksOf(c)
}

func openBotTask(_ context.Context, c *Call) (any, error) {
	var p struct {
		Title, Request, Project, ClientRequestID string
		Criteria                                 []string
	}
	tasks, err := taskArgs(c, &p)
	if err != nil {
		return nil, err
	}
	t, err := tasks.Open(c.Caller.ID, bottask.NewTask{Title: p.Title, Request: p.Request, Criteria: p.Criteria, Project: p.Project, RequestID: p.ClientRequestID})
	if err != nil {
		return nil, err
	}
	out := taskReply(t)
	if t.State == proto.WorkStatePlanned {
		out["next"] = startAsked
	}
	return out, nil
}

func attachProof(_ context.Context, c *Call) (any, error) {
	var p struct {
		Task, Path, URL, Command, Output, Caption string
	}
	tasks, err := taskArgs(c, &p)
	if err != nil {
		return nil, err
	}
	given := 0
	for _, x := range []string{p.Path, p.URL, p.Command + p.Output} {
		if x != "" {
			given++
		}
	}
	if given != 1 || (p.Command == "") != (p.Output == "") {
		return nil, fail(orch.CodeInvalid, "Attach one thing: path, url, or command with its output")
	}
	if len(p.Output) > proto.MaxWorkText || len(p.Caption) > proto.MaxWorkText {
		return nil, fail(orch.CodeInvalid, "output and caption hold at most 8000 bytes; keep the lines that show the result")
	}
	proof := proto.WorkProof{Caption: p.Caption, Kind: proto.WorkProofOutput, Command: p.Command, Output: p.Output}
	var data []byte
	switch {
	case p.URL != "":
		u, err := url.Parse(p.URL)
		if err != nil || u.Host == "" || u.Scheme != "http" && u.Scheme != "https" {
			return nil, fail(orch.CodeInvalid, "url is an http or https address")
		}
		proof.Kind, proof.URL = proto.WorkProofLink, p.URL
	case p.Path != "":
		path, err := proofPath(c, tasks, p.Path)
		if err != nil {
			return nil, err
		}
		if data, err = readUpTo(path, proto.MaxSentFile); err != nil {
			return nil, fail(orch.CodeInvalid, err.Error())
		}
		proof.Kind, proof.Name = proto.WorkProofFile, filepath.Base(path)
		if slices.Contains([]string{".png", ".jpg", ".jpeg", ".gif", ".webp"}, strings.ToLower(filepath.Ext(path))) {
			proof.Kind = proto.WorkProofImage
		}
	}
	t, err := tasks.Attach(c.Caller.ID, p.Task, proof, data)
	if err != nil {
		return nil, err
	}
	return taskReply(t), nil
}

// proofPath is path as send_file would take it, with a worker's worktree counted among its own folders.
func proofPath(c *Call, tasks *bottask.Tasks, path string) (string, error) {
	b, run, err := callerRun(c)
	if err != nil {
		return "", err
	}
	s, err := botStore(c)
	if err != nil {
		return "", err
	}
	groups, err := s.GroupsOf(b.ID)
	if err != nil {
		return "", err
	}
	own := []string{s.Dir(b.ID)}
	for _, g := range groups {
		own = append(own, botstore.GroupDir(s.State(), g))
	}
	if tree := tasks.Workspace(c.Caller.ID); tree != "" {
		own = append(own, tree)
	}
	real, err := bots.MaySend(run, s.State(), own, c.Caller.Cwd, path)
	if err != nil {
		return "", fail(orch.CodeForbidden, err.Error())
	}
	return real, nil
}

func submitBotTask(_ context.Context, c *Call) (any, error) {
	var p struct {
		Task, Summary   string
		Decisions, Open []string
		Checks          []struct{ Criterion, Status, How, Command, Commit string }
	}
	tasks, err := taskArgs(c, &p)
	if err != nil {
		return nil, err
	}
	h := bottask.Handin{Summary: p.Summary, Decisions: p.Decisions, Open: p.Open}
	for _, k := range p.Checks {
		h.Checks = append(h.Checks, proto.WorkCheck{Criterion: k.Criterion, Status: k.Status, How: k.How, Command: k.Command, Commit: k.Commit})
	}
	t, err := tasks.Submit(c.Caller.ID, p.Task, h)
	if err != nil {
		return nil, err
	}
	out := taskReply(t)
	out["next"] = "Your owner gets it to review once your turn ends. End it now."
	return out, nil
}

func endBotTask(_ context.Context, c *Call) (any, error) {
	var p struct{ Task, Reason string }
	tasks, err := taskArgs(c, &p)
	if err != nil {
		return nil, err
	}
	t, err := tasks.Nothing(c.Caller.ID, p.Task, p.Reason)
	if err != nil {
		return nil, err
	}
	return taskReply(t), nil
}

func recordFindings(_ context.Context, c *Call) (any, error) {
	var p struct {
		Findings []struct {
			Path, Side, Text string
			Line             int
		}
	}
	tasks, err := taskArgs(c, &p)
	if err != nil {
		return nil, err
	}
	fs := make([]proto.WorkFinding, 0, len(p.Findings))
	for _, f := range p.Findings {
		fs = append(fs, proto.WorkFinding{Path: f.Path, Line: f.Line, Side: f.Side, Text: f.Text})
	}
	t, err := tasks.Findings(c.Caller.ID, fs)
	if err != nil {
		return nil, err
	}
	out := taskReply(t)
	out["recorded"] = len(fs)
	return out, nil
}

func readBotTask(_ context.Context, c *Call) (any, error) {
	var p struct{ Task string }
	tasks, err := taskArgs(c, &p)
	if err != nil {
		return nil, err
	}
	text, err := tasks.Read(c.Caller.ID, p.Task)
	if err != nil {
		return nil, err
	}
	return map[string]any{"text": text}, nil
}

// workFor puts a bot's delegation on the task it belongs to, opening one when it belongs to none. done takes a task
// opened here back unless the delegation that came of the call is on it.
func workFor(c *Call, botTask string, p *orch.DelegatePayload) (done func(orch.Delegation), err error) {
	done = func(orch.Delegation) {}
	if c.Tasks == nil {
		return done, nil
	}
	bot, err := callerBot(c)
	if err != nil {
		return done, nil
	}
	// A goal handed to this bot belongs to a task it may no longer be on, which is then not the one to name.
	if botTask == "" && p.Goal != "" {
		if id := c.Tasks.OfGoal(p.Goal); id != "" {
			if _, err := c.Tasks.Read(c.Caller.ID, id); err == nil {
				botTask = id
			}
		}
	}
	t, opened, held, err := c.Tasks.ForWork(c.Caller.ID, botTask, bottask.NewTask{Title: p.Title, Request: p.Brief, Project: p.Project, HandOff: p.Bot != ""})
	if err != nil || t.ID == "" {
		return done, err
	}
	p.BotTask, p.Started = t.ID, !held
	// A hand-off given the goal would take it from the bot that answers for the task.
	if p.Goal == "" && p.Bot == "" && t.GoalID != "" {
		g, err := c.Host.Engine().Store().Goal(t.GoalID)
		if err != nil {
			return done, err
		}
		if g != nil && g.Owner == bot && g.State == orch.GoalOpen {
			p.Goal = g.ID
		}
	}
	if opened {
		done = func(d orch.Delegation) {
			if d.BotTask != t.ID {
				c.Tasks.Drop(t.ID)
			}
		}
	}
	return done, nil
}
