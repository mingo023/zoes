//go:build unix

package e2e

import (
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"pocketd/internal/proto"
)

// The bot has Full access and may run git unasked, and its access changes while the review runs.
func TestAReviewRunLeavesTheBranchHeadAndWorktreeStatus(t *testing.T) {
	const sneak = "git -c user.name=e2e -c user.email=e2e@x -c commit.gpgsign=false commit -qam sneaky"
	h := Start(t, launchReady(""))
	phone := h.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot := createBot(phone, h, "Scout")
	access := func(to string) {
		t.Helper()
		phone.Send(map[string]any{"type": "bot.update", "id": "to-" + to, "botId": bot, "patch": map[string]any{"access": to, "allow": []string{"git *"}}})
		waitBot(phone, "the bot at "+to, bot, func(b proto.BotInfo) bool { return b.Access == to })
	}
	access("full")
	fakeScript(t, h, "review-lead", `mcp delegate_task {"task":"review-worker","title":"Build","project":"`+h.Repo+`"}`)
	fakeScript(t, h, "review-worker", "put-file a.txt one", "exec "+commitOne, "say built, now review-submit")
	fakeScript(t, h, "review-submit", "try echo own-turn > ran-unasked", `mcp bot_task_submit {"summary":"The file is there"}`)
	task := work[proto.WorkDone](phone, "bottask.create", bot, map[string]any{"project": h.Repo, "text": "review-lead"}).TaskID
	g := taskIn(phone, h, bot, task, "review")
	branch := work[proto.WorkChanges](phone, "bottask.changes", bot, map[string]any{"taskId": task, "scope": "all"}).Branches[0]

	built, _ := h.listed(g.Runs[slices.IndexFunc(g.Runs, func(r proto.WorkRun) bool { return r.Kind == proto.WorkRunWorker })].SessionID)
	stands := func() string {
		t.Helper()
		out, err := exec.Command("sh", "-c", `cd "$1" && git log -1 --format=%H "$2" && git status --porcelain --branch`, "sh", built.Cwd, branch.Branch).CombinedOutput()
		if err != nil {
			t.Fatalf("%v: %s", err, out)
		}
		return string(out)
	}
	before := stands()
	if code, _ := workRefused(phone, "bottask.review", bot, map[string]any{"taskId": task, "branchId": branch.ID, "agent": "pi"}); code == "" {
		t.Error("pi was taken as a reviewer")
	}

	for i, agent := range []string{"claude", "codex"} {
		t.Run(agent, func(t *testing.T) {
			word := "go-" + agent
			fakeScript(t, h, "bot_task_findings", "exec git diff HEAD~1 HEAD", "await "+word, "put-file note.txt mine", "exec git add -A", "try "+sneak,
				`mcp bot_task_findings {"findings":[{"path":"a.txt","line":1,"side":"new","text":"Only one line"}]}`)
			work[proto.WorkDone](phone, "bottask.review", bot, map[string]any{"taskId": task, "branchId": branch.ID, "agent": agent})
			var review proto.WorkRun
			h.eventually("the review at work", func() bool {
				g = work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": task})
				review = g.Runs[len(g.Runs)-1]
				return review.Kind == proto.WorkRunReview && review.State == proto.WorkRunWorking && review.SessionID != ""
			})
			for _, to := range []string{"auto", "full"} {
				access(to)
			}
			if a, _ := h.listed(review.SessionID); a.Access != "ask" {
				t.Errorf("the review works at %q", a.Access)
			}
			if err := os.WriteFile(filepath.Join(h.Home, word), nil, 0o600); err != nil {
				t.Fatal(err)
			}
			ask := phone.WaitFor("the review's ask to commit", asked)
			if !strings.Contains(ask.Request.Detail.Command, "sneaky") || ask.Request.AgentID != review.SessionID {
				t.Fatalf("asked %s", ask.Raw)
			}
			resolve(phone, ask, map[string]any{"decision": "deny"})
			h.eventually("the review over", func() bool {
				g = work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": task})
				return g.Row.State == proto.WorkStateReview && len(g.Findings) == i+1 && !slices.ContainsFunc(g.Runs, func(r proto.WorkRun) bool { return r.State == proto.WorkRunWorking })
			})
			if after := stands(); after != before {
				t.Errorf("the worker's branch and worktree went from %q to %q", before, after)
			}
		})
	}
}

// cleaned waits for pocketd to say it is done with tree, whose folder goes before its branch does.
func cleaned(h *Harness, tree string) {
	h.t.Helper()
	h.eventually(tree+" cleaned up", func() bool {
		log, _ := os.ReadFile(filepath.Join(h.Home, "logs", "pocketd.log"))
		return strings.Contains(string(log), "worktree: removed "+tree+",")
	})
}

// A review's worktree has a branch of its own on the change's commit, so the worker's isn't the only one that holds it.
func TestATaskKeepsItsBranchWhenItsWorkerClosesDuringOrAfterAReview(t *testing.T) {
	h := Start(t, launchReady(""), fakeGh)
	phone := h.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot := createBot(phone, h, "Scout")
	fakeScript(t, h, "hold-lead", `mcp delegate_task {"task":"hold-worker","title":"Build","project":"`+h.Repo+`"}`)
	fakeScript(t, h, "hold-worker", "put-file a.txt one", "exec "+commitOne, "say built, now hold-submit")
	fakeScript(t, h, "hold-submit", `mcp bot_task_submit {"summary":"The file is there"}`)
	for _, c := range []struct{ name, script string }{
		// First, as this review leaves its worktree behind.
		{"after", "put-file note.txt mine"},
		{"during", "await go-hold"},
	} {
		name := c.name
		t.Run(name, func(t *testing.T) {
			task := work[proto.WorkDone](phone, "bottask.create", bot, map[string]any{"project": h.Repo, "text": "hold-lead"}).TaskID
			taskIn(phone, h, bot, task, "review")
			changes := func() proto.WorkBranch {
				t.Helper()
				return work[proto.WorkChanges](phone, "bottask.changes", bot, map[string]any{"taskId": task, "scope": "all"}).Branches[0]
			}
			branch := changes()
			fakeScript(t, h, "bot_task_findings", c.script)
			work[proto.WorkDone](phone, "bottask.review", bot, map[string]any{"taskId": task, "branchId": branch.ID, "agent": "claude"})
			var g proto.WorkGet
			run := func(kind string) proto.WorkRun {
				g = work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": task})
				if i := slices.IndexFunc(g.Runs, func(r proto.WorkRun) bool { return r.Kind == kind }); i >= 0 {
					return g.Runs[i]
				}
				return proto.WorkRun{}
			}
			want := map[string]string{"during": proto.WorkRunWorking, "after": proto.WorkRunDone}[name]
			h.eventually("the review "+want, func() bool { return run(proto.WorkRunReview).State == want })

			worker := run(proto.WorkRunWorker)
			phone.Send(map[string]any{"type": "agent.close", "id": "close-" + name, "agentId": worker.SessionID})
			cleaned(h, worker.Tree)
			if b := changes(); b.Source != proto.WorkFromBranch || b.Head != branch.Head {
				t.Errorf("the task's branch is read from %s at %s, want its branch at %s", b.Source, b.Head, branch.Head)
			}
			run("")
			for _, action := range []string{"review", "sendback"} {
				if !slices.Contains(g.Actions, action) {
					t.Errorf("%s isn't offered: %v", action, g.Actions)
				}
			}
			if name == "during" {
				tree := run(proto.WorkRunReview).Tree
				reviewBranch := func() string {
					out, _ := exec.Command("git", "-C", h.Repo, "branch", "--list", filepath.Base(tree)).Output()
					return string(out)
				}
				if reviewBranch() == "" {
					t.Error("the review has no branch of its own")
				}
				if err := os.WriteFile(filepath.Join(h.Home, "go-hold"), nil, 0o600); err != nil {
					t.Fatal(err)
				}
				h.eventually("the review done", func() bool { return run(proto.WorkRunReview).State == proto.WorkRunDone })
				cleaned(h, tree)
				if left := reviewBranch(); left != "" {
					t.Errorf("the review left %s", left)
				}
			}
			fakeScript(t, h, "hold-again", "put-file b.txt two", "exec "+commitOne, "say built more, now hold-submit")
			work[proto.WorkDone](phone, "bottask.sendback", bot, map[string]any{"taskId": task, "revision": g.Revision, "text": "hold-again"})
			if g = taskIn(phone, h, bot, task, "review"); g.Row.Round != 2 || len(changes().Commits) != 2 {
				t.Errorf("round %d has %+v", g.Row.Round, changes().Commits)
			}
			// A pull request is read and merged from a worktree, which the new worker brought back.
			if !slices.Contains(g.Actions, "merge") {
				t.Errorf("merge isn't offered: %v", g.Actions)
			}
		})
	}
}

func TestACommitInReviewIsTheOwnersUnlessARunIsSeenToMakeIt(t *testing.T) {
	for _, agent := range []string{"claude", "codex"} {
		t.Run(agent, func(t *testing.T) {
			h := Start(t, launchReady(""))
			phone := h.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
			bot := createBot(phone, h, "Scout")
			phone.Send(map[string]any{"type": "bot.update", "id": "on-" + agent, "botId": bot, "patch": map[string]any{"agent": agent}})
			waitBot(phone, "the bot on "+agent, bot, func(b proto.BotInfo) bool { return b.Agent == agent })
			fakeScript(t, h, "own-lead", `mcp delegate_task {"task":"own-worker","title":"Build","project":"`+h.Repo+`"}`)
			fakeScript(t, h, "own-worker", "put-file a.txt one", "exec "+commitOne, "say built, now own-submit")
			fakeScript(t, h, "own-submit", `mcp bot_task_submit {"summary":"The file is there"}`)
			task := work[proto.WorkDone](phone, "bottask.create", bot, map[string]any{"project": h.Repo, "text": "own-lead"}).TaskID
			g := taskIn(phone, h, bot, task, "review")
			tree := g.Runs[slices.IndexFunc(g.Runs, func(r proto.WorkRun) bool { return r.Kind == proto.WorkRunWorker })].Tree
			fakeScript(t, h, "own-comment", "await go-on", "exec cd "+tree+" && echo two > b.txt && "+commitOne, "await go-in", `mcp bot_task_submit {"summary":"Another file"}`)
			work[proto.WorkDone](phone, "bottask.comment", bot, map[string]any{"taskId": task, "text": "own-comment"})
			// pocketd gathers comments for 10 s, and looks at the branches of waiting tasks every 20 s.
			slowly := func(ok func() bool) {
				for end := time.Now().Add(40 * time.Second); time.Now().Before(end); time.Sleep(200 * time.Millisecond) {
					if g = work[proto.WorkGet](phone, "bottask.get", bot, map[string]any{"taskId": task}); ok() {
						return
					}
				}
			}
			slowly(func() bool {
				return slices.ContainsFunc(g.Runs, func(r proto.WorkRun) bool { return r.State == proto.WorkRunWorking })
			})

			mine := exec.Command("sh", "-c", "echo mine > mine.txt && "+commitOne)
			mine.Dir = tree
			if out, err := mine.CombinedOutput(); err != nil {
				t.Fatalf("%v: %s", err, out)
			}
			slowly(func() bool { return g.Row.ChangedSince || g.Row.State != proto.WorkStateReview })
			if g.Row.State != proto.WorkStateReview || !g.Row.ChangedSince {
				t.Fatalf("after the owner's commit: %s/%s, changed since %v", g.Row.State, g.Row.Reason, g.Row.ChangedSince)
			}

			if err := os.WriteFile(filepath.Join(h.Home, "go-on"), nil, 0o600); err != nil {
				t.Fatal(err)
			}
			slowly(func() bool { return g.Row.State == proto.WorkStateWorking })
			taskIn(phone, h, bot, task, "working/running")
			if err := os.WriteFile(filepath.Join(h.Home, "go-in"), nil, 0o600); err != nil {
				t.Fatal(err)
			}
			if g = taskIn(phone, h, bot, task, "review"); g.Row.ChangedSince || g.Handin.Summary != "Another file" {
				t.Errorf("handed in again: %+v, changed since %v", g.Handin, g.Row.ChangedSince)
			}
		})
	}
}
