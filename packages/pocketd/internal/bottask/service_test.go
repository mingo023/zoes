package bottask

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

func TestATaskGoesFromItsOwnersWordsToApproved(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Keep the cart\nIt empties when people sign in.")
	p := b.prompted(1, "It empties when people sign in.")
	if !strings.HasPrefix(p.session, "task") || !strings.Contains(p.text, "bot_task_submit") {
		t.Fatalf("the first turn went to %s: %s", p.session, p.text)
	}
	b.reaches(id, "working/running")
	w := b.delegates(p.session, "", "Fix cart")
	tree := b.sessions[w.session].Cwd
	head := commit(t, tree, "src/cart.ts", "one\nTWO\nthree\n", "Keep the cart")
	b.ran(w.session, "npm test")
	b.end(p.session, "A worker is on it", "")
	b.end(w.session, "Fixed the cart", "")
	wake := b.prompted(1, "Fixed the cart")
	if wake.session != p.session || !strings.Contains(wake.text, id) {
		t.Fatalf("the bot heard of its worker by %+v", wake)
	}
	if _, err := b.tasks.Submit(p.session, "", Handin{Summary: "The cart stays", Checks: []proto.WorkCheck{{Text: "Signing in keeps it", Status: "passed", Command: "npm test"}, {Text: "Phones", Status: "unchecked"}}}); err != nil {
		t.Fatal(err)
	}
	if got := where(b.task(id)); got != "working/handing_in" {
		t.Fatalf("handed in mid-turn, it is %s", got)
	}
	b.end(p.session, "Handed in", "")
	b.reaches(id, "review")

	g, branches := b.get(id), b.branches(id)
	if g.Handin == nil || g.Handin.Summary != "The cart stays" || len(branches) != 1 || branches[0].Head != head {
		t.Fatalf("handed in = %+v, branches %+v", g.Handin, branches)
	}
	if c := g.Handin.Checks; c[0].Source != proto.WorkSourceSeen || c[1].Source != "" {
		t.Errorf("checks = %+v", c)
	} else if a, err := b.tasks.Activity(proto.BotTaskRequest{ID: "1", BotID: b.bot.ID, TaskID: id, Limit: 100}); err != nil || c[0].Commit != head || !slices.ContainsFunc(a.Events, func(e proto.WorkEvent) bool { return e.ID == c[0].ItemID && e.Kind == "command" }) {
		t.Errorf("a seen check doesn't name its commit and its command in the activity: %+v, %v", c[0], err)
	}
	if want := []string{"approve", "sendback", "comment", "close", "review"}; !slices.Equal(g.Actions, want) {
		t.Errorf("actions = %v, runs %+v\n%s", g.Actions, g.Runs, b.dump())
	}
	b.do("approve", id, nil)
	b.reaches(id, "approved")
	if line := b.tasks.Front(p.session); !strings.Contains(line, id) || b.tasks.Front(p.session) != "" {
		t.Errorf("the bot hears of the approval as %q", line)
	}
	b.settled()
	if want := []string{"opened", "queued", "started", "started", "command", "reported", "handed_in", "approved"}; !slices.Equal(b.events(id), want) {
		t.Errorf("activity = %v", b.events(id))
	}
}

func (b *bench) handedIn(title string) (id, own, worker string) {
	b.t.Helper()
	id = b.asked(title)
	own = b.prompted(1, title).session
	worker = b.delegates(own, "", title+" worker").session
	commit(b.t, b.sessions[worker].Cwd, "src/cart.ts", "one\nTWO\nthree\n", "Keep the cart")
	b.end(own, "On it", "")
	b.end(worker, title+" is done", "")
	b.prompted(1, title+" is done")
	b.submits(own, id, "Done")
	b.end(own, "", "")
	b.reaches(id, "review")
	return id, own, worker
}

func note(r *proto.BotTaskRequest, branch string) {
	r.Notes = []proto.WorkNote{{BranchID: branch, Path: "src/cart.ts", Line: 2, Side: "new", Snippet: "TWO", Text: "Why capitals?"}}
}

func TestWhatIsSentBackGoesToTheWorkerWhileItsSessionIsOpen(t *testing.T) {
	b := newBench(t, nil)
	id, own, worker := b.handedIn("Fix cart")
	branch := b.branches(id)[0].ID
	b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "Keep coupons too"; note(r, branch) })
	p := b.prompted(1, "Keep coupons too")
	if p.session != worker || !strings.Contains(p.text, "src/cart.ts:2") || !strings.Contains(p.text, "Why capitals?") || strings.Contains(p.text, orch.SuggestMemory) {
		t.Fatalf("sent back to %s: %s", p.session, p.text)
	}
	if got := b.reaches(id, "working/running"); got.Round != 2 || got.Standing {
		t.Fatalf("round %d, stands %v", got.Round, got.Standing)
	}
	commit(t, b.sessions[worker].Cwd, "src/coupon.ts", "1\n", "Keep coupons")
	b.end(worker, "Coupons stay", "")
	if wake := b.prompted(1, "Coupons stay"); wake.session != own || !strings.Contains(wake.text, orch.SuggestMemory) {
		t.Fatalf("the bot heard in %s: %s", wake.session, wake.text)
	}
	b.submits(own, id, "Both stay")
	b.end(own, "", "")
	b.reaches(id, "review")
	if bs := b.branches(id); len(bs) != 1 || len(bs[0].Commits) != 2 {
		t.Fatalf("branches %+v", bs)
	}
}

func TestASendBackPaidTwiceTellsItsFeedbackOnce(t *testing.T) {
	b := newBench(t, nil)
	id, _, worker := b.handedIn("Fix cart")
	release := b.tasks.hold(id)
	b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "Keep coupons too" })
	before := b.count("")
	v, err := b.tasks.read(id)
	if err != nil {
		t.Fatal(err)
	}
	_, key := v.owed()
	// pocketd dies before it writes down that this was done.
	if err := b.tasks.begin(v, key); err != nil {
		t.Fatal(err)
	}
	release()
	b.wait("it to owe nothing", func() bool { return b.task(id).Owes == "" })
	b.settled()
	if p := b.prompted(1, "Keep coupons too"); p.session != worker || b.count("") != before+1 {
		t.Fatalf("%d prompts, want only the feedback\n%s", b.count("")-before, b.dump())
	}
	if back, err := b.tasks.back(v); back != nil || err != nil {
		t.Fatalf("still to send: %+v, %v", back, err)
	}
}

func TestWhatIsSentBackGoesOnWithoutTheWorkersSession(t *testing.T) {
	for _, c := range []struct {
		name  string
		lose  func(b *bench, tree, branch string)
		to    string
		where func(b *bench, tree string) string
	}{
		{"in its worktree", func(*bench, string, string) {}, "working/running", func(_ *bench, tree string) string { return tree }},
		{"on its branch", func(b *bench, tree, _ string) { git(b.t, b.project, "worktree", "remove", "--force", tree) }, "working/running", nil},
		{"on no branch", func(b *bench, tree, branch string) {
			git(b.t, b.project, "worktree", "remove", "--force", tree)
			git(b.t, b.project, "branch", "-D", branch)
		}, "needs/branch_gone", nil},
		{"with its branch checked out elsewhere", func(b *bench, tree, branch string) {
			git(b.t, b.project, "worktree", "remove", "--force", tree)
			git(b.t, b.project, "checkout", branch)
		}, "needs/branch_elsewhere", nil},
	} {
		t.Run(c.name, func(t *testing.T) {
			b := newBench(t, nil)
			id, _, worker := b.handedIn("Fix cart")
			tree := b.sessions[worker].Cwd
			branch := b.branches(id)[0]
			b.CloseSession(worker)
			b.wait("the worker's session to close", func() bool { return !b.SessionOpen(worker) })
			c.lose(b, tree, branch.Branch)
			b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "Keep coupons too" })
			if c.to != "working/running" {
				b.reaches(id, c.to)
				b.settled()
				if b.count("Keep coupons too") != 0 {
					t.Fatal("somebody was told all the same")
				}
				if c.to == "needs/branch_gone" {
					git(t, b.project, "branch", branch.Branch, branch.Head)
				} else {
					git(t, b.project, "checkout", "main")
				}
				b.do("retry", id, nil)
			}
			p := b.prompted(1, "Keep coupons too")
			if p.session == worker || !strings.HasPrefix(p.session, "worker") {
				t.Fatalf("it went to %s", p.session)
			}
			cwd := b.sessions[p.session].Cwd
			if at := git(t, cwd, "branch", "--show-current"); at != branch.Branch {
				t.Errorf("the new worker is on %s, want %s", at, branch.Branch)
			}
			if c.where != nil && cwd != c.where(b, tree) {
				t.Errorf("the new worker is in %s", cwd)
			}
			b.settled()
			bs, rs := b.branches(id), b.get(id).Runs
			if len(bs) != 1 || !slices.ContainsFunc(rs, func(r proto.WorkRun) bool { return r.Continued }) {
				t.Errorf("branches %+v, runs %+v", bs, rs)
			}
		})
	}
}

func TestWhatABotDidItselfIsSentBackToItsOwnSession(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Write the notes")
	own := b.prompted(1, "Write the notes").session
	b.submits(own, "", "Written")
	b.end(own, "", "")
	b.reaches(id, "review")
	b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "Shorter" })
	if p := b.prompted(1, "Shorter"); p.session != own || !strings.Contains(p.text, orch.SuggestMemory) {
		t.Fatalf("sent back to %s: %s", p.session, p.text)
	}
	b.submits(own, "", "Shortened")
	b.end(own, "", "")
	b.reaches(id, "review")
	b.close(own)
	b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "Shorter still" })
	if p := b.prompted(1, "Shorter still"); p.session == own || !strings.HasPrefix(p.session, "task") || !strings.Contains(p.text, "Write the notes") {
		t.Fatalf("with its session closed it went to %s: %s", p.session, p.text)
	}
}

func TestASendBackGoesOnWhenNoSessionOfTheBotIsLeft(t *testing.T) {
	b := newBench(t, nil)
	id, own, worker := b.handedIn("Fix cart")
	b.close(own)
	b.close(worker)
	b.mu.Lock()
	b.homeless = true
	b.mu.Unlock()
	b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "Keep coupons too" })
	again := b.prompted(1, "Keep coupons too").session
	b.end(again, "Coupons stay", "")
	wake := b.prompted(1, "Coupons stay")
	if !strings.HasPrefix(wake.session, "task") || wake.session == own {
		t.Fatalf("the bot heard in %s", wake.session)
	}
	b.submits(wake.session, "", "Both stay")
	b.end(wake.session, "", "")
	b.reaches(id, "review")
}

func TestASendBackWhileTheBotIsPausedGoesFirstOnceItResumes(t *testing.T) {
	b := newBench(t, nil)
	id, _, _ := b.handedIn("Fix cart")
	busy := b.asked("Second")
	b.reaches(busy, "working/running")
	b.asked("Third")
	b.pause(true)
	b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "Again" })
	if got := b.task(id); where(got) != "planned/paused" || got.Round != 2 || got.QueueOrd != 1 {
		t.Fatalf("%s, round %d, place %d", where(got), got.Round, got.QueueOrd)
	}
	b.settled()
	if b.count("Again") != 0 {
		t.Fatal("a paused bot was sent work")
	}
	b.pause(false)
	b.reaches(id, "working/running")
	b.prompted(1, "Again")
	b.settled()
	if b.count("Third") != 0 {
		t.Fatal("the queue went past its limit")
	}
}

func (b *bench) pause(yes bool) {
	b.t.Helper()
	if _, err := b.bots.UpdateBot(b.bot.ID, botstore.BotPatch{Paused: &yes}); err != nil {
		b.t.Fatal(err)
	}
	b.tasks.BotChanged(b.bot.ID)
}

func TestACopyOfABotKeepsItsQueueWhileItsOwnerHasItPaused(t *testing.T) {
	b := newBench(t, func(b *bench) {
		b.timing.CommentBatchWait, b.timing.StartRetry = time.Hour, time.Hour
		sh, err := b.bots.Ship(b.bot.ID)
		if err != nil {
			b.t.Fatal(err)
		}
		sh.Bot.ID, sh.Bot.Paused = "bot_copy", true
		if err := b.bots.Receive(sh, "mac", "p1"); err != nil {
			b.t.Fatal(err)
		}
		if b.bot, err = b.bots.Bot("bot_copy"); err != nil || b.bot.Paused || !b.bot.QueueHeld {
			b.t.Fatalf("the copy = %+v, %v", b.bot, err)
		}
	})
	first, second := b.asked("First"), b.asked("Second")
	if where(b.task(first)) != "planned/paused" {
		t.Fatal(b.dump())
	}
	if _, err := b.tries("start", first, nil); err == nil || orch.AsFailure(err).Code != proto.CodeBotPaused {
		t.Fatalf("started under the pause: %v", err)
	}
	b.pause(false)
	b.reaches(first, "working/running")
	b.reaches(second, "planned/queued")
	own := b.prompted(1, "First").session
	b.pause(true)
	b.reaches(second, "planned/paused")
	b.submits(own, "", "Done")
	b.end(own, "", "")
	b.reaches(first, "review")
	b.settled()
	if where(b.task(second)) != "planned/paused" {
		t.Fatal(b.dump())
	}
	b.pause(false)
	b.reaches(second, "working/running")
}

func TestATaskLeftPausedStartsOnceItsBotIsSeenAwake(t *testing.T) {
	b := newBench(t, nil)
	b.pause(true)
	id := b.asked("Fix cart")
	b.settled()
	// pocketd dies after it saved the resume and before it told the tasks.
	awake := false
	if _, err := b.bots.UpdateBot(b.bot.ID, botstore.BotPatch{Paused: &awake}); err != nil {
		t.Fatal(err)
	}
	b.boot()
	b.reaches(id, "working/running")
}

func TestATaskOfABotThatMovedAwayOffersOnlyWhatCanStillBeDone(t *testing.T) {
	b := newBench(t, nil)
	id, _, _ := b.handedIn("Fix cart")
	host := "devbox"
	if _, err := b.bots.UpdateBot(b.bot.ID, botstore.BotPatch{RunsOn: &host}); err != nil {
		t.Fatal(err)
	}
	if got := b.get(id).Actions; !slices.Equal(got, []string{proto.WorkActionApprove, proto.WorkActionClose}) {
		t.Fatalf("it offers %v", got)
	}
	if _, err := b.tries("comment", id, func(r *proto.BotTaskRequest) { r.Text = "Hello" }); err == nil {
		t.Error("a comment was taken")
	}
	b.do("approve", id, nil)
}

func TestTheQueueStartsInOrderAsFarAsTheBotTakesTasksAtOnce(t *testing.T) {
	b := newBench(t, nil)
	first, second, third := b.asked("First"), b.asked("Second"), b.asked("Third")
	own := b.prompted(1, "First").session
	b.do("move", third, func(r *proto.BotTaskRequest) { r.Before = &second })
	b.settled()
	if where(b.task(second)) != "planned/queued" || where(b.task(third)) != "planned/queued" {
		t.Fatal(b.dump())
	}
	l, err := b.tasks.List(proto.BotTaskRequest{ID: "1", BotIDs: []string{b.bot.ID}, States: []string{"planned"}})
	if err != nil || len(l.Rows) != 2 || l.Rows[0].TaskID != third || l.Rows[0].Queue.Position != 1 || l.Rows[0].Queue.Of != 2 {
		t.Fatalf("planned = %+v, %v", l.Rows, err)
	}
	b.submits(own, "", "Done")
	b.end(own, "", "")
	b.reaches(first, "review")
	b.reaches(third, "working/running")
	if where(b.task(second)) != "planned/queued" {
		t.Fatal(b.dump())
	}
	two := 2
	if _, err := b.bots.UpdateBot(b.bot.ID, botstore.BotPatch{TasksAtOnce: &two}); err != nil {
		t.Fatal(err)
	}
	b.tasks.BotChanged(b.bot.ID)
	b.reaches(second, "working/running")
}

func TestAQueuedTaskStartsAsSoonAsAPlaceIsFree(t *testing.T) {
	b := newBench(t, func(b *bench) { b.timing.CommentBatchWait, b.timing.StartRetry = time.Hour, time.Hour })
	asks, stops, closes, forgets, last := b.asked("Asks"), b.asked("Stops"), b.asked("Closes"), b.asked("Forgets"), b.asked("Last")
	b.asks(b.prompted(1, "Asks").session, "q1", "question", "Which one?")
	b.reaches(asks, "needs/question")
	b.reaches(stops, "working/running")
	b.prompted(1, "Stops")
	b.do("stop", stops, nil)
	b.reaches(closes, "working/running")
	b.prompted(1, "Closes")
	b.do("close", closes, nil)
	b.reaches(forgets, "working/running")
	own := b.prompted(1, "Forgets").session
	b.end(own, "Done", "")
	b.reaches(forgets, "working/reminded")
	b.settled()
	b.pause(true)
	b.reaches(last, "planned/paused")
	b.end(own, "Done, I said", "")
	b.settled()
	b.pause(false)
	b.reaches(forgets, "needs/not_handed_in")
	b.reaches(last, "working/running")
}

func TestACommentKeepsNoPlaceInTheQueueOnceItsTaskIsIdle(t *testing.T) {
	b := newBench(t, func(b *bench) { b.timing.CommentBatchWait, b.timing.StartRetry = time.Hour, time.Hour })
	first, second := b.asked("First"), b.asked("Second")
	own := b.prompted(1, "First").session
	b.do("comment", first, func(r *proto.BotTaskRequest) { r.Text = "Mind the dust" })
	b.settled()
	if b.count("Mind the dust") != 0 {
		t.Fatal("the comment went out while the task was at work")
	}
	b.end(own, "Tidied", "")
	b.prompted(1, "Mind the dust")
	if where(b.task(second)) != "planned/queued" {
		t.Fatal(b.dump())
	}
	b.submits(own, first, "Tidied and dusted")
	b.end(own, "", "")
	b.reaches(first, "review")
	b.reaches(second, "working/running")
}

func TestATaskFromChatStartsBesideTheQueue(t *testing.T) {
	b := newBench(t, nil)
	home, _ := b.Home(b.bot.ID)
	b.dispatch(orch.CmdMessageSend, home, orch.SendPayload{Text: "Look at the footer"})
	b.prompted(1, "Look at the footer")
	w := b.delegates(home, "", "Fix footer")
	ts, _ := tasks(b.store.DB(), `1`)
	if len(ts) != 1 || where(ts[0]) != "working/running" || ts[0].Origin != proto.WorkOriginBot {
		t.Fatal(b.dump())
	}
	b.end(home, "On it", "")
	id := b.asked("Second")
	b.reaches(id, "working/running")
	b.end(w.session, "Footer fixed", "")
	b.prompted(1, "Footer fixed")
	b.submits(home, "", "The footer is right")
	b.end(home, "", "")
	b.reaches(ts[0].ID, "review")
}

func TestWorkersStartedAtOnceShareTheTaskOfTheirTurn(t *testing.T) {
	b := newBench(t, nil)
	home, _ := b.Home(b.bot.ID)
	b.dispatch(orch.CmdMessageSend, home, orch.SendPayload{Text: "Look at the footer"})
	b.prompted(1, "Look at the footer")
	ids := make(chan string, 4)
	for i := range 4 {
		go func() {
			task, _, _, err := b.tasks.ForWork(home, "", NewTask{Title: "Part", Request: "Part", Project: b.project, HandOff: i == 0})
			if err != nil {
				t.Error(err)
			}
			ids <- task.ID + " " + task.ProjectID
		}()
	}
	first := <-ids
	for range 3 {
		if id := <-ids; id != first || !strings.HasSuffix(id, " p1") {
			t.Errorf("one is for %s, another for %s", first, id)
		}
	}
}

func TestAWorkerHeldForItsOwnersStartIsAPlannedTaskUntilThen(t *testing.T) {
	b := newBench(t, func(b *bench) { b.newWork(botstore.NewWorkAsk) })
	home, _ := b.Home(b.bot.ID)
	b.dispatch(orch.CmdMessageSend, home, orch.SendPayload{Text: "Look at the footer"})
	b.prompted(1, "Look at the footer")
	b.delegates(home, "", "Fix footer")
	b.end(home, "It waits for you", "")
	ts, _ := tasks(b.store.DB(), `1`)
	b.settled()
	if len(ts) != 1 || where(b.task(ts[0].ID)) != "planned/start" {
		t.Fatal(b.dump())
	}
	b.do("start", ts[0].ID, nil)
	b.reaches(ts[0].ID, "working/running")
	b.prompted(1, "Fix footer")
}

func (b *bench) newWork(how string) {
	b.t.Helper()
	if _, err := b.bots.UpdateBot(b.bot.ID, botstore.BotPatch{NewWork: &how}); err != nil {
		b.t.Fatal(err)
	}
}

func TestASilentEndIsAskedOnceARoundThenNeedsItsOwner(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.end(own, "I looked around", "")
	b.reaches(id, "working/reminded")
	if p := b.prompted(1, "Nothing works on your task"); strings.Contains(p.text, "bot_task_nothing") {
		t.Errorf("told of a tool that refuses what its owner gave: %s", p.text)
	}
	b.end(own, "Nothing more", "")
	if got := b.reaches(id, "needs/not_handed_in"); got.LastReply != "Nothing more" {
		t.Errorf("last reply %q", got.LastReply)
	}
	b.settled()
	if len(b.prompts) != 2 {
		t.Fatalf("it was asked %d times", len(b.prompts)-1)
	}
	b.submits(own, id, "Here it is")
	b.settled()
	b.reaches(id, "review")
}

func TestARunThatDiesNeedsItsOwnerWhateverItsDelegationSays(t *testing.T) {
	for name, die := range map[string]func(b *bench, own, worker string){
		"its turn failed":      func(b *bench, _, worker string) { b.end(worker, "", "exit 1") },
		"its process died":     func(b *bench, _, worker string) { b.close(worker) },
		"the bot's own failed": func(b *bench, own, _ string) { b.end(own, "", "exit 1") },
		"the bot's own died":   func(b *bench, own, _ string) { b.close(own) },
	} {
		t.Run(name, func(t *testing.T) {
			b := newBench(t, nil)
			id := b.asked("Fix cart")
			own := b.prompted(1, "Fix cart").session
			worker := b.delegates(own, "", "Cart worker").session
			die(b, own, worker)
			got := b.reaches(id, "needs/failed")
			if got.ReasonText == "" || !slices.Contains(b.get(id).Actions, "retry") {
				t.Errorf("%q, %v", got.ReasonText, b.get(id).Actions)
			}
		})
	}
}

func TestATurnThatFailedWhileBackgroundWorkWasHeldCountsOnceTheHoldEnds(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.dispatch(orch.CmdBackgroundHold, own, orch.HoldPayload{TaskIDs: []string{"build"}, Waiting: true})
	b.end(own, "", "exit 1")
	b.settled()
	if got := b.task(id); where(got) != "working/running" {
		t.Fatalf("%s while its background work goes on", where(got))
	}
	b.dispatch(orch.CmdBackgroundHold, own, orch.HoldPayload{})
	b.tasks.sweep()
	b.reaches(id, "needs/failed")
}

func TestARetryStartsAfreshWhenTheWorkersEmptyBranchIsGone(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	worker := b.delegates(own, "", "Cart worker").session
	b.end(own, "", "")
	b.close(worker)
	b.reaches(id, "needs/failed")
	tree := b.sessions[worker].Cwd
	branch := git(t, tree, "branch", "--show-current")
	git(t, b.project, "worktree", "remove", "--force", tree)
	git(t, b.project, "branch", "-D", branch)
	b.do("retry", id, nil)
	again := b.prompted(2, "Cart worker").session
	b.reaches(id, "working/running")
	commit(t, b.sessions[again].Cwd, "src/cart.ts", "one\nTWO\nthree\n", "Keep the cart")
	b.end(again, "Fixed at last", "")
	b.prompted(1, "Fixed at last")
	b.submits(own, id, "Done")
	b.end(own, "", "")
	b.reaches(id, "review")
	b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "And coupons" })
	if p := b.prompted(1, "And coupons"); p.session != again {
		t.Fatalf("sent back to %s", p.session)
	}
	b.settled()
	if n := b.count("And coupons"); n != 1 {
		t.Fatalf("%d workers were told", n)
	}
}

func TestACrashAfterTheHandInIsReviewedWithTheCrashInActivity(t *testing.T) {
	for name, die := range map[string]func(*bench, string){
		"failed": func(b *bench, own string) { b.end(own, "", "exit 1") },
		"died":   func(b *bench, own string) { b.close(own) },
	} {
		b := newBench(t, nil)
		id := b.asked("Fix cart")
		own := b.prompted(1, "Fix cart").session
		b.submits(own, "", "Done")
		die(b, own)
		b.reaches(id, "review")
		if es := b.events(id); !slices.Contains(es, "crashed") {
			t.Errorf("%s: activity = %v", name, es)
		}
	}
}

func TestASessionThatHandsInBeforeItsStartReturnsIsOnItsTask(t *testing.T) {
	b := newBench(t, nil)
	b.early = func(session string) { b.submits(session, "", "Done") }
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.wait("the hand-in", func() bool { return b.get(id).Handin != nil })
	b.settled()
	if rs := b.get(id).Runs; len(rs) != 1 || rs[0].SessionID != own || rs[0].State != proto.WorkRunWorking {
		t.Fatal(b.dump())
	}
	b.end(own, "Handed in.", "")
	b.reaches(id, "review")
}

func TestAStopNeverRemindsAndEndsEveryRun(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	worker := b.delegates(own, "", "Cart worker").session
	b.do("stop", id, nil)
	b.reaches(id, "needs/stopped")
	b.wait("both to end", func() bool {
		b.mu.Lock()
		defer b.mu.Unlock()
		return b.sessions[own].Status == "done" && b.sessions[worker].Status == "done"
	})
	b.settled()
	if where(b.task(id)) != "needs/stopped" || len(b.prompts) != 2 {
		t.Fatal(b.dump())
	}
	if !b.SessionOpen(worker) {
		t.Error("the worker's session was closed")
	}
}

func TestAStopWhileHandingInStillEndsInReview(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.submits(own, "", "Done")
	b.do("stop", id, nil)
	b.reaches(id, "review")
}

func TestAStopFromTheChatItselfCountsAsOne(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.dispatch(orch.CmdSessionStop, own, orch.StopPayload{By: proto.StoppedByOwner})
	b.reaches(id, "needs/stopped")
}

func TestASessionThatNeverTakesItsPromptIsClosedAndAnotherStarted(t *testing.T) {
	b := newBench(t, func(b *bench) {
		b.timing.Sweep, b.timing.FirstPromptTimeout, b.deaf = 20*time.Millisecond, 50*time.Millisecond, 1
	})
	id := b.asked("Fix cart")
	p := b.prompted(1, "Fix cart")
	var rs []proto.WorkRun
	b.wait("another session", func() bool { rs = b.get(id).Runs; return len(rs) == 2 && rs[1].SessionID != "" })
	if rs[0].Error != "The session never took its prompt" || rs[0].SessionOpen || p.session != rs[1].SessionID {
		t.Fatalf("prompted %s of %+v", p.session, rs)
	}
}

func TestAFailedStartIsTriedOnceMoreThenNeedsItsOwner(t *testing.T) {
	b := newBench(t, nil)
	b.failing = 1
	once := b.asked("Once")
	b.prompted(1, "Once")
	if got := b.reaches(once, "working/running"); got.StartFailsInARow > 1 {
		t.Errorf("%d failed starts", got.StartFailsInARow)
	}
	b.do("close", once, nil)
	b.failing = 2
	twice := b.asked("Twice")
	if got := b.reaches(twice, "needs/start_failed"); got.ReasonText != "claude isn't installed" {
		t.Errorf("reason %q", got.ReasonText)
	}
	b.settled()
	if got := b.events(twice); !slices.Equal(got, []string{"opened", "queued", "started", "failed", "failed"}) {
		t.Errorf("activity = %v", got)
	}
	if b.count("Twice") != 0 {
		t.Fatal("it was tried a third time")
	}
	b.do("retry", twice, nil)
	b.prompted(1, "Twice")
	b.reaches(twice, "working/running")
}

func TestAStartThatFailedBeforeAnySessionIsTriedAgainToo(t *testing.T) {
	b := newBench(t, nil)
	id, own, worker := b.handedIn("Fix cart")
	b.close(own)
	b.close(worker)
	b.mu.Lock()
	b.homeless, b.failing = true, 1
	b.mu.Unlock()
	b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "Again" })
	b.prompted(1, "Again")
	b.reaches(id, "working/running")
}

func TestAQuestionWaitsForItsOwnerAndThenWorkGoesOn(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.asks(own, "q1", "question", "Which cart?")
	if got := b.reaches(id, "needs/question"); got.ReasonText != "Which cart?" {
		t.Errorf("asks %q", got.ReasonText)
	}
	b.answered(own, "q1")
	b.reaches(id, "working/running")
	b.asks(own, "q2", "permission", "rm -rf build")
	b.reaches(id, "needs/permission")
	b.answered(own, "q2")
	b.reaches(id, "working/running")
	b.submits(own, "", "Done")
	b.end(own, "", "")
	b.reaches(id, "review")

	b.do("comment", id, func(r *proto.BotTaskRequest) { r.Text = "And on phones?" })
	if p := b.prompted(1, "And on phones?"); p.session != own {
		t.Fatalf("the comment went to %s", p.session)
	}
	b.asks(own, "q3", "question", "Which phone?")
	b.reaches(id, "needs/question")
	b.answered(own, "q3")
	b.reaches(id, "review")
	b.end(own, "There too", "")
	b.settled()
	if got := b.task(id); where(got) != "review" || !got.Standing {
		t.Fatal(b.dump())
	}
	cs, err := b.tasks.Comments(proto.BotTaskRequest{ID: "1", BotID: b.bot.ID, TaskID: id})
	if err != nil || len(cs.Comments) != 2 || cs.Comments[0].Text != "There too" || cs.Comments[0].Kind != proto.WorkCommentReply {
		t.Errorf("comments = %+v, %v", cs.Comments, err)
	}
}

func TestCommentsWithinTheWindowGoOutAsOneTurn(t *testing.T) {
	b := newBench(t, func(b *bench) { b.timing.CommentBatchWait = 300 * time.Millisecond })
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	for _, text := range []string{"One thing", "Another thing"} {
		b.do("comment", id, func(r *proto.BotTaskRequest) { r.Text = text })
	}
	b.end(own, "", "")
	p := b.prompted(1, "One thing")
	if p.session != own || !strings.Contains(p.text, "Another thing") {
		t.Fatalf("sent %q to %s", p.text, p.session)
	}
}

func TestInReviewWorkByARunTakesTheTaskBackAndACommitByAnyoneElseDoesNot(t *testing.T) {
	b := newBench(t, nil)
	id, own, worker := b.handedIn("Fix cart")
	tree := b.sessions[worker].Cwd
	commit(t, tree, "mine.txt", "x\n", "My own change")
	b.tasks.sweep()
	b.wait("the change to be seen", func() bool { return b.task(id).ChangedSince })
	if where(b.task(id)) != "review" {
		t.Fatal(b.dump())
	}
	b.do("comment", id, func(r *proto.BotTaskRequest) { r.Text = "Do the footer as well" })
	b.prompted(1, "Do the footer as well")
	b.delegates(own, id, "Fix footer")
	if got := b.reaches(id, "working/running"); got.Standing || got.Round != 1 {
		t.Fatalf("round %d, stands %v", got.Round, got.Standing)
	}
}

func TestASecondOfTwoDecisionsIsStaleAndShowsTheFirst(t *testing.T) {
	b := newBench(t, nil)
	id, _, _ := b.handedIn("Fix cart")
	rev := b.get(id).Revision
	b.do("approve", id, nil)
	_, err := b.tries("sendback", id, func(r *proto.BotTaskRequest) { r.Revision, r.Text = rev, "No" })
	if orch.AsFailure(err).Code != proto.CodeStale {
		t.Fatalf("err = %v", err)
	}
	if d := b.get(id).Decision; d == nil || d.Kind != "approve" {
		t.Errorf("decision = %+v", d)
	}
}

func TestARequestSentAgainAnswersAsItDidAndChangesNothing(t *testing.T) {
	b := newBench(t, nil)
	first := b.do("create", "", func(r *proto.BotTaskRequest) { r.Text, r.RequestID = "Fix cart", "same" })
	again := b.do("create", "", func(r *proto.BotTaskRequest) { r.Text, r.RequestID, r.ID = "Fix cart", "same", "2" })
	if again.TaskID != first.TaskID || again.ID != "2" {
		t.Fatalf("%+v then %+v", first, again)
	}
	if ts, _ := tasks(b.store.DB(), `1`); len(ts) != 1 {
		t.Fatalf("%d tasks", len(ts))
	}
	if _, err := b.tries("create", "", func(r *proto.BotTaskRequest) { r.Text, r.RequestID = "Other", "same" }); orch.AsFailure(err).Code != orch.CodeInvalid {
		t.Errorf("another request under its id: %v", err)
	}
}

func TestATaskThatCameToNothingClosesUnlessThereIsSomethingToLookAt(t *testing.T) {
	b := newBench(t, nil)
	home, _ := b.Home(b.bot.ID)
	b.dispatch(orch.CmdMessageSend, home, orch.SendPayload{Text: "Check the logs"})
	b.prompted(1, "Check the logs")
	quiet, err := b.tasks.Open(home, NewTask{Title: "Logs", Request: "Check the logs"})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := b.tasks.Nothing(home, quiet.ID, "The logs are clean"); err != nil {
		t.Fatal(err)
	}
	b.reaches(quiet.ID, "closed/nothing")
	shown, _ := b.tasks.Open(home, NewTask{Title: "Shots", Request: "Take a picture"})
	if _, err := b.tasks.Attach(home, shown.ID, proto.WorkProof{Kind: "image", Name: "a.png", Caption: "Now"}, []byte("png")); err != nil {
		t.Fatal(err)
	}
	if _, err := b.tasks.Nothing(home, shown.ID, "Nothing"); orch.AsFailure(err).Code != orch.CodeConflict {
		t.Errorf("a task with proof ended quietly: %v", err)
	}
	id := b.asked("Mine")
	own := b.prompted(1, "Mine").session
	if _, err := b.tasks.Nothing(own, "", "Nothing"); orch.AsFailure(err).Code != orch.CodeConflict {
		t.Errorf("the owner's task %s ended quietly: %v", id, err)
	}
}

func TestASecondOpinionRecordsFindingsAndLeavesTheTaskInReview(t *testing.T) {
	b := newBench(t, nil)
	id, _, _ := b.handedIn("Fix cart")
	branch := b.branches(id)[0]
	if _, err := b.tries("review", id, func(r *proto.BotTaskRequest) { r.BranchID, r.Agent = branch.ID, "pi" }); orch.AsFailure(err).Code != orch.CodeInvalid {
		t.Errorf("an agent no bot runs on took a second opinion: %v", err)
	}
	b.do("review", id, func(r *proto.BotTaskRequest) { r.BranchID, r.Agent = branch.ID, "codex" })
	p := b.prompted(1, "second opinion")
	if git(t, b.sessions[p.session].Cwd, "rev-parse", "HEAD") != branch.Head {
		t.Error("it reads another commit")
	}
	if _, err := b.tasks.Submit(p.session, "", Handin{Summary: "Mine"}); orch.AsFailure(err).Code != orch.CodeForbidden {
		t.Errorf("a second opinion handed in: %v", err)
	}
	if _, _, _, err := b.tasks.ForWork(p.session, "", NewTask{Title: "Fix it"}); orch.AsFailure(err).Code != orch.CodeForbidden {
		t.Errorf("a second opinion started a worker: %v", err)
	}
	if _, err := b.tasks.Findings(p.session, []proto.WorkFinding{{Path: "src/cart.ts", Line: 2, Side: "new", Text: "Capitals"}}); err != nil {
		t.Fatal(err)
	}
	b.end(p.session, "One finding", "")
	b.wait("its session to close", func() bool { return !b.SessionOpen(p.session) })
	b.settled()
	if g := b.get(id); g.Row.State != "review" || len(g.Findings) != 1 {
		t.Errorf("%s with %+v", g.Row.State, g.Findings)
	}
}

func TestASecondOpinionActsOnNoTaskButItsOwn(t *testing.T) {
	b := newBench(t, nil)
	id, own, _ := b.handedIn("Fix cart")
	branch := b.branches(id)[0]
	b.do("review", id, func(r *proto.BotTaskRequest) { r.BranchID, r.Agent = branch.ID, "codex" })
	reviewer := b.prompted(1, "second opinion").session
	other := b.asked("Dark mode")
	idle := b.prompted(1, "Dark mode").session
	b.end(idle, "Looked around", "")
	b.reaches(other, "working/reminded")
	b.prompted(1, "Nothing works on your task")
	b.end(idle, "Still nothing", "")
	b.reaches(other, "needs/not_handed_in")

	mine := NewTask{Title: "Mine", Request: "Mine"}
	refused := func(what string, err error) {
		t.Helper()
		if err == nil {
			t.Errorf("it could %s", what)
		}
	}
	_, err := b.tasks.Submit(reviewer, other, Handin{Summary: "Mine"})
	refused("hand it in", err)
	_, err = b.tasks.Nothing(reviewer, other, "Nothing")
	refused("end it", err)
	_, err = b.tasks.Comment(reviewer, other, "c1", "Mine")
	refused("comment on it", err)
	_, err = b.tasks.Attach(reviewer, other, proto.WorkProof{Kind: "link", URL: "https://a.example"}, nil)
	refused("add proof to it", err)
	_, err = b.tasks.Read(reviewer, other)
	refused("read it", err)
	_, _, _, err = b.tasks.ForWork(reviewer, other, mine)
	refused("start a worker for it", err)
	b.do("approve", id, nil)
	_, err = b.tasks.Open(reviewer, mine)
	refused("open a task", err)
	_, _, _, err = b.tasks.ForWork(reviewer, "", mine)
	refused("start a worker for a new task", err)
	if line := b.tasks.Front(reviewer); line != "" {
		t.Errorf("it was told %q in the bot's place", line)
	}
	if !strings.Contains(b.tasks.Front(own), id) {
		t.Error("the bot wasn't told of the approval")
	}
}

func (b *bench) opinion(id string) string {
	b.t.Helper()
	branch := b.branches(id)[0].ID
	b.mu.Lock()
	n := len(b.prompts)
	b.mu.Unlock()
	b.do("review", id, func(r *proto.BotTaskRequest) { r.BranchID, r.Agent = branch, "codex" })
	b.wait("a second opinion", func() bool { b.mu.Lock(); defer b.mu.Unlock(); return len(b.prompts) > n })
	b.settled()
	return b.prompts[n].session
}

func TestASecondOpinionEndsAsItWouldAfterItsTaskWasDecided(t *testing.T) {
	b := newBench(t, nil)
	id, _, _ := b.handedIn("Fix cart")
	reviewer := b.opinion(id)
	b.do("approve", id, nil)
	b.settled()
	if _, err := b.tasks.Findings(reviewer, []proto.WorkFinding{{Path: "src/cart.ts", Line: 2, Side: "new", Text: "Capitals"}}); err != nil {
		t.Errorf("its finding was refused: %v", err)
	}
	b.end(reviewer, "One finding", "")
	b.wait("its session to close", func() bool { return !b.SessionOpen(reviewer) })
	b.settled()
	if g := b.get(id); g.Row.State != "approved" || len(g.Findings) != 1 {
		t.Errorf("%s with %+v", g.Row.State, g.Findings)
	}

	b.do("reopen", id, nil)
	stopped := b.opinion(id)
	b.do("close", id, nil)
	b.wait("the other's session to close", func() bool { return !b.SessionOpen(stopped) })
	b.settled()
	if left, _ := b.tasks.unsettled(); slices.ContainsFunc(left, func(t Task) bool { return t.ID == id }) {
		t.Errorf("the closed task is still looked at\n%s", b.dump())
	}
}

func TestACommentIsAnsweredThoughItsTaskWasApprovedMeanwhile(t *testing.T) {
	b := newBench(t, func(b *bench) { b.timing.CommentBatchWait = 300 * time.Millisecond })
	id, own, _ := b.handedIn("Fix cart")
	b.do("comment", id, func(r *proto.BotTaskRequest) { r.Text = "Mind the dust" })
	b.do("approve", id, nil)
	if p := b.prompted(1, "Mind the dust"); p.session != own {
		t.Errorf("it went to %s", p.session)
	}
	b.end(own, "I will", "")
	b.wait("the answer", func() bool {
		cs, _ := comments(b.store.DB(), id, `kind = ?`, proto.WorkCommentReply)
		return len(cs) == 1 && cs[0].Text == "I will"
	})

	b.do("reopen", id, nil)
	b.do("comment", id, func(r *proto.BotTaskRequest) { r.Text = "And the wind" })
	b.prompted(1, "And the wind")
	b.do("approve", id, nil)
	b.end(own, "That too", "")
	b.wait("the answer to one that had gone out", func() bool {
		cs, _ := comments(b.store.DB(), id, `kind = ? AND body = 'That too'`, proto.WorkCommentReply)
		return len(cs) == 1
	})
	b.settled()
	if left, _ := b.tasks.unsettled(); len(left) != 0 || where(b.task(id)) != "approved" {
		t.Errorf("still looked at\n%s", b.dump())
	}
}

func TestAnAnswerIsToldOnceWhileItsSessionWaitsOnABackgroundTask(t *testing.T) {
	b := newBench(t, nil)
	id, own, _ := b.handedIn("Fix cart")
	b.do("comment", id, func(r *proto.BotTaskRequest) { r.Text = "Mind the dust" })
	b.prompted(1, "Mind the dust")
	if err := b.store.Tx(func(tx *orch.Tx) error {
		_, err := tx.Exec(`INSERT INTO held (session_id, task_id, until_at) VALUES (?, 'bg_1', ?)`, own, time.Now().Add(time.Hour).UnixMilli())
		return err
	}); err != nil {
		t.Fatal(err)
	}
	b.end(own, "I will", "")
	b.wait("the answer", func() bool {
		cs, _ := comments(b.store.DB(), id, `kind = ?`, proto.WorkCommentReply)
		return len(cs) == 1
	})
	b.settled()
	v, err := b.tasks.read(id)
	if err != nil {
		t.Fatal(err)
	}
	b.tasks.decide(v)
	if err := b.tasks.commit(v); err != nil || len(v.sections) != 0 {
		t.Errorf("another look marks %q as changed, %v", v.sections, err)
	}
}

func TestReopenGoesToReviewOnlyWithAHandInOfThisRound(t *testing.T) {
	b := newBench(t, nil)
	id, own, worker := b.handedIn("Fix cart")
	b.do("approve", id, nil)
	b.do("reopen", id, nil)
	b.reaches(id, "review")
	if line := b.tasks.Front(own); line != "" {
		t.Errorf("the bot is told of a reopened task: %q", line)
	}
	b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "More" })
	b.prompted(1, "More")
	b.do("close", id, nil)
	b.reaches(id, "closed/owner")
	b.wait("its runs to end", func() bool { b.mu.Lock(); defer b.mu.Unlock(); return b.sessions[worker].Status == "done" })
	b.do("reopen", id, nil)
	b.settled()
	if got := b.task(id); where(got) != "needs/reopened" || got.Round != 2 {
		t.Fatal(b.dump())
	}
}

func TestDeletingATaskTakesItsRowsAndFilesButNotItsBranch(t *testing.T) {
	b := newBench(t, nil)
	id, own, worker := b.handedIn("Fix cart")
	if _, err := b.tasks.Attach(own, id, proto.WorkProof{Kind: "file", Name: "log.txt"}, []byte("log")); err != nil {
		t.Fatal(err)
	}
	proof := b.get(id).Proof[0]
	if proof.By != "Mira" {
		t.Errorf("proof by %q", proof.By)
	}
	file := proof.FileID
	branch := b.branches(id)[0].Branch
	b.do("approve", id, nil)
	b.do("delete", id, nil)
	if _, err := taskOf(b.store.DB(), id); err == nil {
		t.Fatal("it is still there")
	}
	for _, table := range []string{"runs", "branches", "handins", "proof", "comments", "events"} {
		var n int
		b.store.DB().QueryRow(`SELECT COUNT(*) FROM bot_task_` + table).Scan(&n)
		if n != 0 {
			t.Errorf("%d rows left in %s", n, table)
		}
	}
	if _, err := b.bots.FilePath(b.bot.ID, file); err == nil {
		t.Error("its proof's file is still there")
	}
	if git(t, b.project, "branch", "--list", branch) == "" || !b.SessionOpen(worker) {
		t.Error("its branch or its worker's session went with it")
	}
}

func TestARestartPicksUpWhatWasUnderWay(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.stop()
	b.submits(own, "", "Done")
	b.end(own, "", "")
	b.sink.Flush()
	b.boot()
	b.reaches(id, "review")

	silent := b.asked("Silent")
	own = b.prompted(1, "Silent").session
	b.stop()
	b.close(own)
	b.sink.Flush()
	b.boot()
	b.reaches(silent, "needs/failed")
}

func TestAFiringWaitsForTheLastAndTakesThePlaceOfOneThatFailedWithNothing(t *testing.T) {
	b := newBench(t, nil)
	fire := func(starts bool) (Task, bool, string) {
		t.Helper()
		session := ""
		task, skipped, err := b.tasks.Fire(Firing{BotID: b.bot.ID, AutomationID: "a1", Name: "Nightly", Request: "Check the shop", Project: b.project}, func(Task) (string, error) {
			if !starts {
				t.Error("a skipped firing started")
			}
			session = b.open(botstore.KindAutomation, "", "claude", b.project, "a1")
			b.take(prompt{session: session, text: "Check the shop"})
			return session, nil
		})
		if err != nil {
			t.Fatal(err)
		}
		return task, skipped, session
	}
	first, skipped, session := fire(true)
	if skipped || first.ProjectID != "p1" {
		t.Fatalf("%+v, %v", first, skipped)
	}
	b.reaches(first.ID, "working/running")
	if again, skipped, _ := fire(false); !skipped || again.ID != first.ID || b.task(first.ID).Skipped != 1 {
		t.Fatalf("%+v, %v", again, skipped)
	}
	b.end(session, "", "exit 1")
	b.reaches(first.ID, "needs/failed")
	second, _, session := fire(true)
	b.reaches(first.ID, "closed/replaced")
	b.end(session, "Quiet: all well", "")
	if got := b.reaches(second.ID, "closed/nothing"); got.ReasonText != "all well" {
		t.Errorf("it ended for %q", got.ReasonText)
	}
	stopped, _, _ := fire(true)
	b.do("stop", stopped.ID, nil)
	b.reaches(stopped.ID, "needs/stopped")
	if again, skipped, _ := fire(false); !skipped || again.ID != stopped.ID {
		t.Fatalf("%+v, %v", again, skipped)
	}
}

func TestWhatALinkedHostSaidOfATaskIsKeptUntilItsBotGoes(t *testing.T) {
	b := newBench(t, nil)
	for _, m := range []Mirrored{
		{Host: "devbox", BotID: "bot_far", TaskID: "bt_1", Part: "row", Body: []byte(`{"title":"old"}`)},
		{Host: "devbox", BotID: "bot_far", TaskID: "bt_1", Part: "row", Body: []byte(`{"title":"new"}`)},
		{Host: "devbox", BotID: "bot_far", TaskID: "bt_1", Part: "get", Body: []byte(`{}`)},
	} {
		if err := b.tasks.SaveMirror(m); err != nil {
			t.Fatal(err)
		}
	}
	rows, err := b.tasks.MirrorRows("bot_far")
	if err != nil || len(rows) != 1 || !strings.Contains(string(rows[0].Body), "new") {
		t.Fatalf("rows = %+v, %v", rows, err)
	}
	if err := b.tasks.DropBot(t.Context(), "bot_far"); err != nil {
		t.Fatal(err)
	}
	if _, ok, err := b.tasks.Mirror("devbox", "bot_far", "bt_1", "get"); ok || err != nil {
		t.Errorf("still there: %v, %v", ok, err)
	}
}

func TestABotIsAtWorkOnAHostWhileARunOfItsTaskIsWhateverTheTaskCameTo(t *testing.T) {
	b := newBench(t, nil)
	for _, c := range []struct{ bot, state, run string }{
		{"bot_worker", proto.WorkStateNeeds, proto.WorkRunWorking},
		{"bot_over", proto.WorkStateNeeds, proto.WorkRunStopped},
		{"bot_review", proto.WorkStateReview, proto.WorkRunAsking},
		{"bot_closed", proto.WorkStateClosed, proto.WorkRunWorking},
	} {
		row, _ := json.Marshal(proto.WorkRow{State: c.state, Reason: proto.WorkReasonFailed})
		get, _ := json.Marshal(proto.WorkGet{Runs: []proto.WorkRun{{State: proto.WorkRunFailed}, {State: c.run}}})
		for part, body := range map[string][]byte{MirrorRow: row, MirrorGet: get} {
			if err := b.tasks.SaveMirror(Mirrored{Host: "devbox", BotID: c.bot, TaskID: "bt_1", Part: part, Body: body}); err != nil {
				t.Fatal(err)
			}
		}
	}
	got, err := b.tasks.AtWorkAway()
	slices.Sort(got["devbox"])
	if err != nil || !slices.Equal(got["devbox"], []string{"bot_review", "bot_worker"}) {
		t.Errorf("at work = %v, %v", got, err)
	}
}

func TestDroppingABotEndsItsRunsAndForgetsItsTasks(t *testing.T) {
	b := newBench(t, nil)
	b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	worker := b.delegates(own, "", "Cart worker").session
	if err := b.tasks.DropBot(t.Context(), b.bot.ID); err != nil {
		t.Fatal(err)
	}
	b.wait("its runs to end", func() bool {
		b.mu.Lock()
		defer b.mu.Unlock()
		return b.sessions[worker].Status != "working" && b.sessions[own].Status == "closed"
	})
	if ts, _ := tasks(b.store.DB(), `1`); len(ts) != 0 {
		t.Fatal(b.dump())
	}
}

func TestTheWorkersFromBeforeBecomeTasksOnce(t *testing.T) {
	b := newBench(t, func(b *bench) {
		home, _ := b.Home(b.bot.ID)
		b.take(prompt{session: home, text: "hi"})
		b.sink.Flush()
		b.dispatch(orch.CmdDelegate, home, orch.DelegatePayload{Agent: "claude", Brief: "Old work", Title: "Old work", Started: true})
		w := b.prompted(1, "Old work")
		b.wait("the worker", func() bool {
			ts, _ := b.store.Delegations(`child_id = ?`, w.session)
			return len(ts) == 1 && ts[0].Status == orch.TaskWorking
		})
		b.end(w.session, "It is done", "")
		b.end(home, "", "")
		b.wait("it to settle", func() bool { ts, _ := b.store.Delegations(`1`); return ts[0].Terminal() })
	})
	var id string
	b.wait("its task", func() bool {
		ts, _ := tasks(b.store.DB(), `1`)
		if len(ts) == 1 {
			id = ts[0].ID
		}
		return len(ts) == 1
	})
	if got := b.task(id); where(got) != "closed/before" || got.Title != "Old work" || !strings.HasPrefix(id, "bt_w_") {
		t.Fatal(b.dump())
	}
	b.do("delete", id, nil)
	b.boot()
	b.settled()
	if ts, _ := tasks(b.store.DB(), `1`); len(ts) != 0 {
		t.Fatal("it came back")
	}
}

func TestTheWorkersAnAutomationStartedInHomeBeforeStayInItsHistory(t *testing.T) {
	b := newBench(t, func(b *bench) {
		b.automated = []string{"Look at the  nightly build"}
		home, _ := b.Home(b.bot.ID)
		works := func(title string) {
			b.sink.Flush()
			b.dispatch(orch.CmdDelegate, home, orch.DelegatePayload{Agent: "claude", Brief: title, Title: title, Started: true})
			ds, _ := b.store.Delegations(`title = ?`, title)
			b.mu.Lock()
			b.say(b.sessions[home], proto.Item{Kind: "assistant", Text: "Started " + ds[0].TaskID})
			b.mu.Unlock()
			w := b.prompted(1, title).session
			b.end(w, title+" is done", "")
			b.end(home, "", "")
			b.wait("the bot to hear of it", func() bool { return b.count(ds[0].TaskID) == 1 })
		}
		b.take(prompt{session: home, text: "Look at the\nnightly build"})
		works("Of a run")
		works("After its report")
		b.take(prompt{session: home, text: "Look at the nightly build of the cart"})
		works("Asked by its owner")
	})
	b.wait("the owner's task", func() bool { ts, _ := tasks(b.store.DB(), `1`); return len(ts) > 0 })
	b.settled()
	ts, _ := tasks(b.store.DB(), `1`)
	if len(ts) != 1 || ts[0].Title != "Asked by its owner" || where(ts[0]) != "closed/before" {
		t.Fatal(b.dump())
	}
}

func TestAWorkerFromBeforeThatWasGivenMoreIsATaskAtWork(t *testing.T) {
	b := newBench(t, func(b *bench) {
		home, _ := b.Home(b.bot.ID)
		b.take(prompt{session: home, text: "hi"})
		b.sink.Flush()
		b.dispatch(orch.CmdDelegate, home, orch.DelegatePayload{Agent: "claude", Brief: "Old work", Title: "Old work", Started: true})
		w := b.prompted(1, "Old work").session
		b.end(w, "It is done", "")
		b.wait("it to settle", func() bool { ds, _ := b.store.Delegations(`1`); return ds[0].Terminal() })
		b.dispatch(orch.CmdMessageSend, w, orch.SendPayload{Text: "One more thing", Mode: "queue", Origin: orch.OriginContext, Refs: []string{orch.RefFollowUp}})
		b.prompted(1, "One more thing")
		b.wait("the follow-up", func() bool {
			ds, _ := b.store.Delegations(`status = 'working'`)
			return len(ds) == 1
		})
	})
	b.wait("its task", func() bool { ts, _ := tasks(b.store.DB(), `1`); return len(ts) == 1 })
	ts, _ := tasks(b.store.DB(), `1`)
	if rs, _ := runs(b.store.DB(), ts[0].ID); where(ts[0]) != "working/running" || len(rs) != 2 {
		t.Fatal(b.dump())
	}
}

func TestAWorkerFoundWithoutATaskTwiceAtOnceGetsOne(t *testing.T) {
	b := newBench(t, nil)
	home, _ := b.Home(b.bot.ID)
	b.take(prompt{session: home, text: "Fix cart"})
	b.sink.Flush()
	b.dispatch(orch.CmdDelegate, home, orch.DelegatePayload{Agent: "claude", Brief: "Fix cart", Title: "Fix cart"})
	stale, err := b.store.Delegations(`1`)
	if err != nil || len(stale) != 1 {
		t.Fatalf("%+v, %v", stale, err)
	}
	d := stale[0]
	id := "bt_w_" + d.TaskID
	b.wait("its task", func() bool { _, err := taskOf(b.store.DB(), id); return err == nil })
	b.settled()
	if err := b.store.Tx(func(tx *orch.Tx) error { return b.tasks.adoptOne(tx, d, id, atStart(d), false) }); err != nil {
		t.Fatal(err)
	}
	opened := slices.DeleteFunc(b.events(id), func(kind string) bool { return kind != proto.WorkEventOpened })
	if rs, _ := runs(b.store.DB(), id); len(rs) != 1 || len(opened) != 1 {
		t.Errorf("%d runs, opened %d times", len(rs), len(opened))
	}
}

func TestOnlyASummaryThatClaimsAPullRequestIsToldThereIsNone(t *testing.T) {
	for summary, claims := range map[string]bool{
		"Opened PR #12 with the fix":                       true,
		"The pull request is up. Not merged yet":           true,
		"I didn't finish the docs, but opened a PR for it": true,
		"No tests fail in PR #12":                          true,
		"Kept the cart. I opened no PR":                    false,
		"Kept the cart; haven’t opened a pull request yet": false,
		"Pushed the branch without a draft PR":             false,
		"Kept the cart and improved the price":             false,
	} {
		if claimsPR(summary) != claims {
			t.Errorf("%q claims one: %v", summary, !claims)
		}
	}
}

func TestARunThatARestartKilledNeedsItsOwnerWhileItsBotIsPausedToo(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.pause(true)
	b.stop()
	b.close(own)
	b.sink.Flush()
	b.boot()
	b.reaches(id, "needs/failed")
}

func TestAnIdleTaskOfAPausedBotSaysItIsPausedUntilTheBotResumes(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	b.reaches(id, "working/running")
	b.pause(true)
	b.settled()
	if row := b.get(id).Row; row.Reason != "running" {
		t.Errorf("a run still going reads %s", row.Reason)
	}
	time.Sleep(2 * notifyWait)
	b.mu.Lock()
	b.pushes = nil
	b.mu.Unlock()
	b.end(own, "Looked around", "")
	b.wait("its row to say the bot is paused", func() bool {
		row := b.get(id).Row
		return row.State == "working" && row.Reason == "paused"
	})
	b.wait("an open list to hear of it", func() bool {
		b.mu.Lock()
		defer b.mu.Unlock()
		return slices.ContainsFunc(b.pushes, func(p string) bool { return strings.HasPrefix(p, id+" ") && strings.Contains(p, "list") })
	})
	b.settled()
	if b.count("Nothing works on your task") != 0 {
		t.Error("a paused bot was reminded")
	}
	b.pause(false)
	b.reaches(id, "working/reminded")
	b.prompted(1, "Nothing works on your task")
	b.settled()
	if row := b.get(id).Row; row.Reason != "reminded" {
		t.Errorf("after it resumed: %s", row.Reason)
	}
}

func TestAnAcceptedSuggestionOpensATaskAndGoesAway(t *testing.T) {
	b := newBench(t, nil)
	accept := func(r *proto.BotTaskRequest) { r.Text, r.SuggestionID = "Fix the build", "worker:t1" }
	id := b.do("create", "", accept).TaskID
	b.prompted(1, "Fix the build")
	if got := b.reaches(id, "working/running"); got.Origin != proto.WorkOriginSuggestion || got.OriginID != "worker:t1" {
		t.Errorf("it came from %s %q", got.Origin, got.OriginID)
	}
	if gone, err := b.bots.DismissedSuggestions(b.bot.ID); err != nil || !gone["worker:t1"] {
		t.Errorf("still suggested: %v, %v", gone, err)
	}
	b.pause(true)
	if next := b.do("create", "", accept).TaskID; where(b.task(next)) != "planned/paused" {
		t.Error(b.dump())
	}
}

func TestATasksWorkersAreFoundByTheirIndex(t *testing.T) {
	b := newBench(t, nil)
	for _, q := range []string{`SELECT * FROM delegations WHERE ` + ofTask, `UPDATE delegations SET bot_task = '-' WHERE ` + ofTask} {
		plan, err := all(b.store.DB(), func(row scanner) (step string, err error) {
			var n int
			return step, row.Scan(&n, &n, &n, &step)
		}, `EXPLAIN QUERY PLAN `+q, "bt_1")
		if err != nil || !strings.Contains(strings.Join(plan, "\n"), "INDEX delegations_bot_task") {
			t.Errorf("%s: %q, %v", q, plan, err)
		}
	}
}

func TestATaskThatCantBeReadIsNoSignThatThereIsNone(t *testing.T) {
	b := newBench(t, nil)
	b.handedIn("Fix cart")
	worker := b.prompted(1, "Fix cart worker").session
	b.settled()
	if _, err := b.store.DB().Exec(`ALTER TABLE delegations RENAME COLUMN bot_task TO away`); err != nil {
		t.Fatal(err)
	}
	if _, err := b.tasks.Read(worker, ""); err == nil || strings.Contains(err.Error(), "no task") {
		t.Errorf("it was told %v", err)
	}
	if _, err := b.store.DB().Exec(`ALTER TABLE delegations RENAME COLUMN away TO bot_task`); err != nil {
		t.Fatal(err)
	}
}

func TestProofThatCouldntBeKeptLeavesNoFile(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	b.prompted(1, "Fix cart")
	mira := b.bot
	other, err := b.bots.CreateBot(botstore.Bot{Name: "Quinn", Access: "full"}, nil, nil, 1)
	if err != nil {
		t.Fatal(err)
	}
	b.bot = other
	quinn := b.open(botstore.KindTask, "", "claude", b.project, "")
	b.bot = mira
	b.settled()
	if err := b.store.Tx(func(tx *orch.Tx) error {
		return putRun(tx, Run{ID: "br_q", TaskID: id, Round: 1, Kind: proto.WorkRunHandoff, Actor: other.ID, Session: quinn, State: proto.WorkRunWorking, StartedAt: 1})
	}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.store.DB().Exec(`CREATE TRIGGER full BEFORE INSERT ON bot_task_proof BEGIN SELECT RAISE(ABORT, 'full'); END`); err != nil {
		t.Fatal(err)
	}
	if _, err := b.tasks.Attach(quinn, id, proto.WorkProof{Kind: "file", Name: "log.txt"}, []byte("log")); err == nil || !strings.Contains(err.Error(), "full") {
		t.Fatalf("attached: %v", err)
	}
	if left, _ := filepath.Glob(filepath.Join(filepath.Dir(b.project), "state", "bot-files", "*", "*")); len(left) != 0 {
		t.Errorf("left %v", left)
	}
}

func TestAChangeInTheQueueHasClientsReadTheWholeList(t *testing.T) {
	b := newBench(t, nil)
	b.asked("First")
	second, third := b.asked("Second"), b.asked("Third")
	b.settled()
	time.Sleep(2 * notifyWait)
	b.mu.Lock()
	b.pushes = nil
	b.mu.Unlock()
	b.do("move", third, func(r *proto.BotTaskRequest) { r.Before = &second })
	b.wait("a push for the list", func() bool { b.mu.Lock(); defer b.mu.Unlock(); return slices.Contains(b.pushes, " list") })
}

func TestAMergeOfThePullRequestItsOwnerSawApprovesTheTask(t *testing.T) {
	b := newBench(t, nil)
	id, _, _ := b.handedIn("Fix cart")
	branch := b.branches(id)[0]
	b.proof = proto.BotProof{PR: &proto.ProofPR{PRRef: proto.PRRef{Repo: "mira/store", Number: 7}, URL: "https://github.example/7"}, Gate: "ready", Commit: branch.Head, Revision: "seen"}
	merge := func(seen string) error {
		_, err := b.tries("merge", id, func(r *proto.BotTaskRequest) { r.BranchID, r.Number, r.ProofRevision = branch.ID, 7, seen })
		return err
	}
	if err := merge("older"); orch.AsFailure(err).Code != proto.CodeStale || len(b.merged) != 0 {
		t.Fatalf("merged %v, %v", b.merged, err)
	}
	if err := merge("seen"); err != nil {
		t.Fatal(err)
	}
	if b.reaches(id, "approved"); !slices.Equal(b.merged, []string{"mira/store#7 at " + branch.Head}) {
		t.Errorf("merged %v", b.merged)
	}
	if n := b.get(id).Unmerged; n != 1 {
		t.Errorf("%d unmerged before GitHub says so", n)
	}
	b.pr.Store(&proto.PR{Number: 7, State: "MERGED"})
	if n := b.get(id).Unmerged; n != 0 {
		t.Errorf("%d unmerged after a squash merge", n)
	}
}

func (b *bench) mergeable() (id string, merge func(*proto.BotTaskRequest)) {
	b.t.Helper()
	id, _, _ = b.handedIn("Fix cart")
	b.settled()
	branch := b.branches(id)[0]
	b.proof = proto.BotProof{PR: &proto.ProofPR{PRRef: proto.PRRef{Repo: "mira/store", Number: 7}}, Gate: "ready", Commit: branch.Head, Revision: "seen"}
	return id, func(r *proto.BotTaskRequest) { r.BranchID, r.Number, r.ProofRevision = branch.ID, 7, "seen" }
}

func TestNothingElseIsDecidedOnATaskWhileItsPullRequestMerges(t *testing.T) {
	b := newBench(t, nil)
	id, merge := b.mergeable()
	b.merging = func() error {
		for _, verb := range []string{"sendback", "approve", "close", "comment"} {
			_, err := b.tries(verb, id, func(r *proto.BotTaskRequest) { r.Text = "No, again" })
			if err == nil || orch.AsFailure(err).Code != orch.CodeConflict {
				t.Errorf("%s while it merges: %v", verb, err)
			}
		}
		return nil
	}
	b.do("merge", id, merge)
	if b.reaches(id, "approved"); len(b.merged) != 1 {
		t.Errorf("merged %v", b.merged)
	}
	b.do("reopen", id, nil)
}

func TestAMergeGitHubTookIsWrittenDownThoughItsTaskMovedAndItsOwnerLeft(t *testing.T) {
	b := newBench(t, nil)
	id, merge := b.mergeable()
	r := proto.BotTaskRequest{Type: "bottask.merge", BotID: b.bot.ID, TaskID: id, RequestID: "m1", Revision: b.get(id).Revision}
	merge(&r)
	ctx, leave := context.WithCancel(t.Context())
	b.merging = func() error {
		leave()
		commit(t, b.sessions[b.get(id).Runs[1].SessionID].Cwd, "src/cart.ts", "mine\n", "Mine")
		return b.store.Tx(func(tx *orch.Tx) error {
			_, err := tx.Exec(`UPDATE bot_task_runs SET told = 1 - told WHERE task_id = ?`, id)
			return err
		})
	}
	if _, err := b.tasks.Do(ctx, r); err != nil {
		t.Fatal(err)
	}
	if b.reaches(id, "approved"); len(b.merged) != 1 {
		t.Errorf("merged %v", b.merged)
	}
}

func TestAMergeAskedForAgainWhileItIsUnderWayIsMadeOnce(t *testing.T) {
	b := newBench(t, nil)
	id, merge := b.mergeable()
	r := proto.BotTaskRequest{Type: "bottask.merge", BotID: b.bot.ID, TaskID: id, RequestID: "m1", Revision: b.get(id).Revision}
	merge(&r)
	again := make(chan error, 1)
	b.merging = func() error {
		go func() { _, err := b.tasks.Do(t.Context(), r); again <- err }()
		time.Sleep(50 * time.Millisecond)
		return nil
	}
	if _, err := b.tasks.Do(t.Context(), r); err != nil {
		t.Fatal(err)
	}
	if err := <-again; err != nil || len(b.merged) != 1 {
		t.Errorf("merged %v, %v", b.merged, err)
	}
}

func TestAMergeThatFailsOrDiesWithPocketdLeavesItsTaskFree(t *testing.T) {
	b := newBench(t, nil)
	id, merge := b.mergeable()
	b.merging = func() error { return errors.New("GitHub is down") }
	if _, err := b.tries("merge", id, merge); err == nil || orch.AsFailure(err).Code != orch.CodeUnavailable {
		t.Fatalf("a merge GitHub refused: %v", err)
	}
	b.do("comment", id, func(r *proto.BotTaskRequest) { r.Text = "GitHub is down" })
	b.settled()

	// GitHub merges it as pocketd dies, so nothing is written down.
	at, dead := make(chan struct{}), make(chan struct{})
	defer close(dead)
	b.merging = func() error { close(at); <-dead; return errors.New("it died") }
	go b.tries("merge", id, merge)
	<-at
	b.boot()
	b.proof.Merged, b.merging = true, nil
	b.do("comment", id, func(r *proto.BotTaskRequest) { r.Text = "Did it merge?" })
	b.do("merge", id, merge)
	if b.reaches(id, "approved"); len(b.merged) != 0 {
		t.Errorf("merged again: %v", b.merged)
	}
}

func TestABranchThatIsGoneIsReadFromItsPullRequestElseAsHandedIn(t *testing.T) {
	b := newBench(t, nil)
	id, _, worker := b.handedIn("Fix cart")
	was := b.branches(id)[0]
	b.close(worker)
	git(t, b.project, "worktree", "remove", "--force", b.sessions[worker].Cwd)
	if now := b.branches(id)[0]; now.Source != proto.WorkFromBranch || now.Head != was.Head || len(now.Files) != 1 {
		t.Fatalf("without its worktree: %+v", now)
	}
	git(t, b.project, "branch", "-D", was.Branch)
	if now := b.branches(id)[0]; now.Source != proto.WorkFromSaved || now.Head != was.Head || len(now.Files) != 1 {
		t.Fatalf("without the branch: %+v", now)
	}
	diff := func() (proto.WorkPatch, error) {
		return b.tasks.Diff(t.Context(), proto.BotTaskRequest{ID: "1", BotID: b.bot.ID, TaskID: id, BranchID: was.ID, Path: "src/cart.ts"})
	}
	if _, err := diff(); orch.AsFailure(err).Code != orch.CodeNotFound {
		t.Errorf("a diff of nothing: %v", err)
	}
	if err := b.store.Tx(func(tx *orch.Tx) error {
		_, err := tx.Exec(`UPDATE bot_task_branches SET pr = '{"repo":"mira/store","number":7}' WHERE id = ?`, was.ID)
		return err
	}); err != nil {
		t.Fatal(err)
	}
	b.prFiles = []proto.ProofFile{{Name: "src/cart.ts", Status: "modified", Additions: 1, Deletions: 1, Patch: "@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three"}}
	if now := b.branches(id)[0]; now.Source != proto.WorkFromPR || now.Files[0].Status != "M" || now.PR == nil || now.PR.Number != 7 {
		t.Fatalf("from the pull request: %+v", now)
	}
	if d, err := diff(); err != nil || !strings.Contains(fmt.Sprintf("%+v", d.Diff), "TWO") {
		t.Errorf("its diff: %+v, %v", d.Diff, err)
	}
}

func TestABotReadsAndAnswersOnItsTaskAndItsWorkerOnlyReads(t *testing.T) {
	b := newBench(t, nil)
	id, own, worker := b.handedIn("Fix cart")
	b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "Always keep  coupons" })
	b.prompted(1, "Always keep")
	for _, session := range []string{own, worker} {
		if text, err := b.tasks.Read(session, ""); err != nil || !strings.Contains(text, "Fix cart") || !strings.Contains(text, "Always keep") || !strings.Contains(text, "Done") {
			t.Errorf("%s reads %q, %v", session, text, err)
		}
	}
	if _, err := b.tasks.Comment(worker, "", "w1", "Hello"); orch.AsFailure(err).Code != orch.CodeForbidden {
		t.Errorf("a worker answered: %v", err)
	}
	for range 2 {
		if _, err := b.tasks.Comment(own, id, "c1", "Will do"); err != nil {
			t.Fatal(err)
		}
	}
	cs, err := b.tasks.Comments(proto.BotTaskRequest{ID: "1", BotID: b.bot.ID, TaskID: id})
	if err != nil || len(cs.Comments) != 2 {
		t.Errorf("comments = %+v, %v", cs.Comments, err)
	}
	if b.tasks.Said(own, "always keep coupons") != id || b.tasks.Said(own, "never") != "" {
		t.Error("its owner's words aren't found on the task")
	}
	if b.tasks.Workspace(worker) != b.sessions[worker].Cwd || b.tasks.Workspace(own) != "" {
		t.Error("the wrong session has a worktree to attach from")
	}
}

func TestABlockedTaskNamesTheBranchItCantGoOnWith(t *testing.T) {
	for _, c := range []struct {
		name string
		take func(b *bench, branch string)
		to   string
	}{
		{"checked out in its owner's folder", func(b *bench, branch string) { git(b.t, b.project, "checkout", branch) }, "needs/branch_elsewhere"},
		{"deleted", func(b *bench, branch string) { git(b.t, b.project, "branch", "-D", branch) }, "needs/branch_gone"},
	} {
		t.Run(c.name, func(t *testing.T) {
			b := newBench(t, nil)
			id := b.asked("Fix cart")
			own := b.prompted(1, "Fix cart").session
			var workers, trees, names []string
			for _, title := range []string{"Cart worker", "Footer worker"} {
				w := b.delegates(own, "", title).session
				commit(t, b.sessions[w].Cwd, title+".ts", "1\n", title)
				workers, trees = append(workers, w), append(trees, b.sessions[w].Cwd)
				names = append(names, git(t, b.sessions[w].Cwd, "branch", "--show-current"))
			}
			b.end(own, "On it", "")
			b.end(workers[0], "Cart is done", "")
			b.end(workers[1], "Footer is done", "")
			b.prompted(1, "Footer is done")
			b.submits(own, id, "Done")
			b.end(own, "", "")
			b.reaches(id, "review")
			for i, w := range workers {
				b.CloseSession(w)
				b.wait("the worker's session to close", func() bool { return !b.SessionOpen(w) })
				git(t, b.project, "worktree", "remove", "--force", trees[i])
			}
			c.take(b, names[1])
			b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Text = "More" })
			b.reaches(id, c.to)
			if got := b.get(id).Row.ReasonBranch; got != names[1] {
				t.Fatalf("names %q, want %q of %q", got, names[1], names)
			}
			if c.to != "needs/branch_elsewhere" {
				return
			}
			git(t, b.project, "checkout", "main")
			b.do("retry", id, nil)
			b.reaches(id, "working/running")
			if got := b.get(id).Row.ReasonBranch; got != "" {
				t.Errorf("still names %q", got)
			}
		})
	}
}

func TestAStopOrCloseDecidedBeforeARunWasReplacedIsRefused(t *testing.T) {
	b := newBench(t, nil)
	id, _, _ := b.handedIn("Fix cart")
	branch := b.branches(id)[0]
	opinion := func(n int) string {
		b.do("review", id, func(r *proto.BotTaskRequest) { r.BranchID, r.Agent = branch.ID, "codex" })
		return b.prompted(n, "second opinion").session
	}
	first := opinion(1)
	seen := b.get(id)
	b.end(first, "Nothing to add", "")
	b.wait("its session to close", func() bool { return !b.SessionOpen(first) })
	b.settled()
	opinion(2)
	now := b.get(id)
	if now.Revision != seen.Revision || now.RunsRevision == seen.RunsRevision {
		t.Fatalf("revision %q then %q, runs %q then %q", seen.Revision, now.Revision, seen.RunsRevision, now.RunsRevision)
	}
	for _, verb := range []string{"stop", "close"} {
		_, err := b.tries(verb, id, func(r *proto.BotTaskRequest) { r.Revision, r.RunsRevision = now.Revision, seen.RunsRevision })
		if orch.AsFailure(err).Code != proto.CodeStale {
			t.Errorf("%s: %v", verb, err)
		}
	}
	b.do("stop", id, func(r *proto.BotTaskRequest) { r.Revision, r.RunsRevision = now.Revision, now.RunsRevision })
	b.do("close", id, nil)
	b.reaches(id, "closed/owner")
}

func TestACloseDecidedBeforeTheUnmergedCommitsChangedIsRefused(t *testing.T) {
	b := newBench(t, nil)
	id, _, worker := b.handedIn("Fix cart")
	branch := b.branches(id)[0]
	seen := b.get(id)
	if want := []proto.WorkUnmerged{{Branch: branch.Branch, Unmerged: 1}}; !slices.Equal(seen.UnmergedBranches, want) {
		t.Errorf("unmerged %+v, want %+v", seen.UnmergedBranches, want)
	}
	git(t, b.project, "merge", "--ff-only", branch.Branch)
	now := b.get(id)
	if seen.Unmerged != 1 || now.Unmerged != 0 || len(now.UnmergedBranches) != 0 || now.Revision != seen.Revision || now.RunsRevision == seen.RunsRevision {
		t.Fatalf("%d then %d unmerged, revision %q then %q, runs %q then %q", seen.Unmerged, now.Unmerged, seen.Revision, now.Revision, seen.RunsRevision, now.RunsRevision)
	}
	refused := func(revision, runs string) {
		t.Helper()
		_, err := b.tries("close", id, func(r *proto.BotTaskRequest) { r.Revision, r.RunsRevision = revision, runs })
		if orch.AsFailure(err).Code != proto.CodeStale {
			t.Errorf("close: %v", err)
		}
	}
	refused(now.Revision, seen.RunsRevision)
	commit(t, b.sessions[worker].Cwd, "src/coupon.ts", "1\n", "Keep coupons")
	later := b.get(id)
	if later.Unmerged != 1 || later.RunsRevision == now.RunsRevision {
		t.Fatalf("%d unmerged, runs %q then %q", later.Unmerged, now.RunsRevision, later.RunsRevision)
	}
	refused("", now.RunsRevision)
	b.do("approve", id, func(r *proto.BotTaskRequest) { r.RunsRevision = now.RunsRevision })
}

func TestATaskNeedsItsBranchUntilTheMainlineOrARemoteHasItsCommits(t *testing.T) {
	b := newBench(t, nil)
	id, _, _ := b.handedIn("Fix cart")
	branch := b.branches(id)[0]
	git(t, b.project, "branch", "copy", branch.Branch)
	if !b.tasks.NeedsBranch(b.project, branch.Branch) {
		t.Error("the task's branch may go, as another holds its commits")
	}
	if b.tasks.NeedsBranch(b.project, "copy") {
		t.Error("a branch no task has is kept")
	}
	git(t, b.project, "merge", "-q", branch.Branch)
	if b.tasks.NeedsBranch(b.project, branch.Branch) {
		t.Error("the branch is kept once it is merged")
	}
}

func TestALookThatMissedAWorkerItsTurnStartedRemindsNobody(t *testing.T) {
	b := newBench(t, nil)
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	defer b.tasks.hold(id)()
	b.settled()
	b.delegates(own, id, "Build")
	b.end(own, "On it", "")
	b.sink.Flush()
	v, err := b.tasks.read(id)
	if err != nil || v.lookAgainIn > 0 || len(v.workers) != 1 {
		t.Fatalf("%v, look again in %v, %d workers", err, v.lookAgainIn, len(v.workers))
	}
	v.workers, v.runs = nil, slices.DeleteFunc(v.runs, func(r *Run) bool { return r.DelegationID != "" })
	if b.tasks.decide(v); where(v.Task) != "working/running" || v.lookAgainIn == 0 {
		t.Errorf("%s, look again in %v", where(v.Task), v.lookAgainIn)
	}
}

func TestASentBackWorkerGoesOnWhenItsWorktreeIsRemovedMeanwhile(t *testing.T) {
	b := newBench(t, nil)
	id, _, worker := b.handedIn("Fix cart")
	branch := b.branches(id)[0].Branch
	b.close(worker)
	b.sweeps.Store(true)
	b.do("sendback", id, func(r *proto.BotTaskRequest) { r.Revision, r.Text = b.get(id).Revision, "Round the total" })
	next := b.prompted(1, "You go on with another worker's work").session
	if at := checkedOut(b.sessions[next].Cwd); at != branch {
		t.Errorf("it works on %q, not on %q", at, branch)
	}
}

func TestABotThatMovesAwayLeavesNothingAtWorkHere(t *testing.T) {
	b := newBench(t, func(b *bench) { b.timing.Sweep = 50 * time.Millisecond })
	at := func(id, session, state string) {
		t.Helper()
		b.reaches(id, state)
		b.wait(session+" to stop", func() bool { b.mu.Lock(); defer b.mu.Unlock(); return b.sessions[session].Status == "done" })
	}
	id := b.asked("Fix cart")
	own := b.prompted(1, "Fix cart").session
	worker := b.delegates(own, id, "Carts").session
	host := "devbox"
	if _, err := b.bots.UpdateBot(b.bot.ID, botstore.BotPatch{RunsOn: &host}); err != nil {
		t.Fatal(err)
	}
	at(id, own, "needs/stopped")
	at(id, worker, "needs/stopped")
	b.settled()
	if n := b.count("Fix cart"); n != 1 {
		t.Errorf("it was prompted %d times", n)
	}
	if got := b.events(id); len(slices.DeleteFunc(got, func(k string) bool { return k != proto.WorkEventStopped })) > 2 {
		t.Errorf("activity = %v", b.events(id))
	}
}
