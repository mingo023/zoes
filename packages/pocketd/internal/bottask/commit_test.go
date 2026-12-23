package bottask

import (
	"testing"
	"time"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

func (b *bench) runs(session, command string, do func()) {
	b.t.Helper()
	b.mu.Lock()
	s := b.sessions[session]
	call := proto.ToolCall{Name: "Bash", Status: "running", Detail: proto.ToolDetail{Kind: "shell", Command: command}}
	b.say(s, proto.Item{Kind: "tool", Call: &call})
	it := proto.Item{Kind: "tool", Seq: s.seq, ID: s.ID + "-shell", Ts: time.Now().UnixMilli()}
	b.mu.Unlock()
	do()
	took := time.Now().UnixMilli() - it.Ts
	ended := call
	ended.Status, ended.DurationMs = "ok", &took
	it.Call = &ended
	b.sink.Item(session, 1, it)
	b.sink.Flush()
}

func TestOnlyACommitARunIsSeenToMakeTakesTheTaskOutOfReview(t *testing.T) {
	const gitCommit = `git add -A && git -c user.name="A Bot" commit -qm "More"`
	comment := func(b *bench, id, _ string) string {
		b.do("comment", id, func(r *proto.BotTaskRequest) { r.Text = "A question" })
		return b.prompted(1, "A question").session
	}
	opinion := func(b *bench, id, _ string) string {
		b.do("review", id, func(r *proto.BotTaskRequest) { r.BranchID, r.Agent = b.branches(id)[0].ID, "codex" })
		return b.prompted(1, "second opinion").session
	}
	word := func(b *bench, id, worker string) string {
		b.dispatch(orch.CmdMessageSend, worker, orch.SendPayload{Text: "Explain this"})
		b.prompted(1, "Explain this")
		b.wait("the worker at work", func() bool {
			for _, r := range b.get(id).Runs {
				if r.SessionID == worker && r.State == proto.WorkRunWorking {
					return true
				}
			}
			return false
		})
		return worker
	}
	for name, c := range map[string]struct {
		agent string
		run   func(b *bench, id, worker string) (session string)
		while string
		ours  bool
	}{
		"the owner's, during a comment's turn":              {"", comment, "", false},
		"the owner's, while the turn reads the log":         {"", comment, "git log --grep=commit", false},
		"the owner's, during a second opinion":              {"", opinion, "", false},
		"a second opinion's":                                {"", opinion, gitCommit, false},
		"the owner's, while a worker works":                 {"", word, "", false},
		"a comment's turn's":                                {"", comment, gitCommit, true},
		"a worker's":                                        {"", word, gitCommit, true},
		"a worker's, whose agent records none of its steps": {"pi", word, "", true},
		"the owner's, while such a worker's bot answers":    {"pi", comment, "", false},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			b := newBench(t, func(b *bench) { b.worker = c.agent })
			id, _, worker := b.handedIn("Fix cart")
			// A commit is known to the second, so none of the first round's may share one with it.
			time.Sleep(1100 * time.Millisecond)
			session := c.run(b, id, worker)
			change := func() { commit(t, b.sessions[worker].Cwd, "more.txt", "x\n", "More") }
			if c.while == "" {
				change()
			} else {
				b.runs(session, c.while, change)
			}
			b.tasks.sweep()
			if c.ours {
				if got := b.reaches(id, "working/running"); got.Standing || got.Round != 1 {
					t.Errorf("round %d, stands %v", got.Round, got.Standing)
				}
				return
			}
			b.wait("the change to be seen", func() bool { return b.task(id).ChangedSince })
			b.end(session, "Answered", "")
			b.settled()
			b.tasks.sweep()
			b.settled()
			if got := b.task(id); where(got) != "review" || !got.Standing || !got.ChangedSince {
				t.Errorf("%s, stands %v, changed since %v", where(got), got.Standing, got.ChangedSince)
			}
		})
	}
}

func TestARunsCommitAfterTheOwnersTakesTheTaskOutOfReview(t *testing.T) {
	b := newBench(t, nil)
	id, own, worker := b.handedIn("Fix cart")
	tree := b.sessions[worker].Cwd
	time.Sleep(1100 * time.Millisecond)
	commit(t, tree, "mine.txt", "x\n", "My own change")
	b.tasks.sweep()
	b.wait("the change to be seen", func() bool { return b.task(id).ChangedSince })
	b.do("comment", id, func(r *proto.BotTaskRequest) { r.Text = "Do the footer as well" })
	b.prompted(1, "Do the footer as well")
	time.Sleep(1100 * time.Millisecond)
	b.runs(own, "git commit -am Footer", func() { commit(t, tree, "footer.txt", "x\n", "Footer") })
	b.tasks.sweep()
	b.reaches(id, "working/running")
}

func TestARunsCommitIsItsOwnThoughItsCommandIsReadLate(t *testing.T) {
	b := newBench(t, nil)
	id, own, worker := b.handedIn("Fix cart")
	time.Sleep(1100 * time.Millisecond)
	b.do("comment", id, func(r *proto.BotTaskRequest) { r.Text = "Do the footer as well" })
	b.prompted(1, "Do the footer as well")
	commit(t, b.sessions[worker].Cwd, "footer.txt", "x\n", "Footer")
	time.Sleep(1100 * time.Millisecond)
	b.runs(own, "git commit -am Footer", func() {})
	b.tasks.sweep()
	b.reaches(id, "working/running")
}

func TestWhichCommandsCanMakeACommit(t *testing.T) {
	for command, want := range map[string]bool{
		"git commit -m x": true,
		`git -c user.name="A Bot" -C /w/x --no-pager commit`: true,
		`/bin/zsh -lc 'go test && git commit -qm "x"'`:       true,
		"(cd web; git pull)":                                 true,
		"git rebase --continue":                              true,
		"git log --grep=commit":                              false,
		"git show commit":                                    false,
		"git config commit.gpgsign false":                    false,
		"git add -A":                                         false,
		"echo commit":                                        false,
	} {
		if gitCommitCommand.MatchString(command) != want {
			t.Errorf("%s: %v", command, !want)
		}
	}
}
