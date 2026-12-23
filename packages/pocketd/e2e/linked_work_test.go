//go:build unix

package e2e

import (
	"database/sql"
	"encoding/json"
	"fmt"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync/atomic"
	"syscall"
	"testing"
	"time"

	"pocketd/internal/botstore"
	"pocketd/internal/proto"
	"pocketd/internal/statedb"
)

var workSeq atomic.Int64

func work[T any](p *Phone, verb, bot string, fields map[string]any) T {
	p.t.Helper()
	n := workSeq.Add(1)
	msg := map[string]any{"type": verb, "botId": bot, "requestId": fmt.Sprintf("req-%d", n)}
	maps.Copy(msg, fields)
	return answerTo[T](p, fmt.Sprintf("work-%d", n), msg)
}

func workRefused(p *Phone, verb, bot string, fields map[string]any) (string, string) {
	p.t.Helper()
	n := workSeq.Add(1)
	id := fmt.Sprintf("work-%d", n)
	msg := map[string]any{"type": verb, "id": id, "botId": bot, "requestId": fmt.Sprintf("req-%d", n)}
	maps.Copy(msg, fields)
	p.Send(msg)
	m := p.WaitFor("the refusal of "+verb, func(m Message) bool { return m.ID == id })
	var e proto.Error
	if m.Type != "error" || json.Unmarshal([]byte(m.Raw), &e) != nil {
		p.t.Fatalf("%s was not refused: %s", verb, m.Raw)
	}
	return e.Code, e.Message
}

func TestEveryActionOnALinkedBotsTaskRunsOnItsHostAndWhatItSaidOutlastsTheLink(t *testing.T) {
	mac, host := linkedHost(t)
	caps := []string{proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2}
	p := mac.Owner(caps...)
	bot := createBot(p, mac, "Builder")
	p.Send(map[string]any{"type": "bot.update", "id": "ask", "botId": bot, "patch": map[string]any{"access": "ask"}})
	waitBot(p, "the bot asking", bot, func(b proto.BotInfo) bool { return b.Access == "ask" })

	get := func(task string) proto.WorkGet {
		t.Helper()
		return work[proto.WorkGet](p, "bottask.get", bot, map[string]any{"taskId": task})
	}
	in := func(task, state string) (g proto.WorkGet) {
		t.Helper()
		var last proto.WorkRow
		defer func() {
			if t.Failed() {
				t.Logf("%s was last %s/%s %q", task, last.State, last.Reason, last.ReasonText)
			}
		}()
		mac.eventually(task+" "+state, func() bool {
			g = get(task)
			last = g.Row
			return g.Row.State == state
		})
		return g
	}
	do := func(verb, task string, fields map[string]any) proto.WorkDone {
		t.Helper()
		msg := map[string]any{"taskId": task}
		maps.Copy(msg, fields)
		return work[proto.WorkDone](p, verb, bot, msg)
	}
	create := func(text string) string {
		t.Helper()
		done := work[proto.WorkDone](p, "bottask.create", bot, map[string]any{"project": mac.Repo, "text": text})
		if done.Row == nil || done.Row.Host != "devbox" || done.Row.ProjectName != "wt" {
			t.Fatalf("created = %+v", done.Row)
		}
		return done.TaskID
	}
	list := func(fields map[string]any) proto.WorkList {
		t.Helper()
		msg := map[string]any{"botIds": []string{bot}}
		maps.Copy(msg, fields)
		return work[proto.WorkList](p, "bottask.list", "", msg)
	}
	session := func(task string) string {
		t.Helper()
		var id string
		mac.eventually("a session of "+task, func() bool {
			for _, r := range get(task).Runs {
				if r.SessionID != "" && r.SessionOpen {
					id = r.SessionID
				}
			}
			return id != ""
		})
		if !strings.HasPrefix(id, "devbox/") {
			t.Fatalf("session %q isn't the host's", id)
		}
		return id
	}
	// A client talks to a host's session on the host, under the id the host has for it.
	there := host.Owner(append(caps, proto.CapDelivery)...)
	say := func(session, text string) {
		t.Helper()
		there.Prompt(strings.TrimPrefix(session, "devbox/"), text)
		there.WaitFor("the delivery of "+text, func(m Message) bool { return m.Type == "agent.delivery" && m.ID == "prompt-"+text })
	}
	handIn := func(task, summary string) proto.WorkGet {
		t.Helper()
		say(session(task), `mcp bot_task_submit {"task":"`+task+`","summary":"`+summary+`"}`)
		return in(task, proto.WorkStateReview)
	}

	planned := func(state, title, on string) (id string) {
		t.Helper()
		mac.eventually(title+" "+state+" on "+on, func() bool {
			for _, r := range list(map[string]any{"states": []string{state}}).Rows {
				if r.Title == title && r.Host == on {
					id = r.TaskID
					return true
				}
			}
			return false
		})
		return id
	}

	p.Send(map[string]any{"type": "bot.update", "id": "hold", "botId": bot, "patch": map[string]any{"paused": true}})
	waitBot(p, "the bot paused", bot, func(b proto.BotInfo) bool { return b.Paused })
	work[proto.WorkDone](p, "bottask.create", bot, map[string]any{"project": mac.Repo, "text": "Feed the cat"})
	moveBot(p, bot, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") })
	var moved string
	func() {
		defer func() {
			if t.Failed() {
				t.Logf("here: %+v", list(nil).Rows)
				onHost := host.Owner(caps...)
				t.Logf("on the host: %+v", work[proto.WorkList](onHost, "bottask.list", "", map[string]any{"botIds": []string{bot}}).Rows)
				paused, held := hostHold(t, host, bot)
				t.Logf("on the host: paused %v, queue held %v", paused, held)
			}
		}()
		moved = planned(proto.WorkStatePlanned, "Feed the cat", "devbox")
	}()
	do("bottask.close", moved, nil)
	do("bottask.delete", moved, nil)
	do("bottask.delete", planned(proto.WorkStateClosed, "Feed the cat", ""), nil)
	p.Send(map[string]any{"type": "bot.update", "id": "go", "botId": bot, "patch": map[string]any{"paused": false}})
	waitBot(p, "the bot resumed", bot, func(b proto.BotInfo) bool { return !b.Paused })

	watch := mac.Owner(caps...)
	work[proto.WorkList](watch, "bottask.list", "", nil)

	first := create("Tidy the notes")
	watch.WaitFor("the change on the host told here", func(m Message) bool {
		var c proto.WorkChanged
		return m.Type == "bottask.changed" && json.Unmarshal([]byte(m.Raw), &c) == nil && c.BotID == bot
	})
	in(first, proto.WorkStateNeeds)

	pause := func(paused bool) {
		t.Helper()
		p.Send(map[string]any{"type": "bot.update", "id": fmt.Sprint("pause-", paused), "botId": bot, "patch": map[string]any{"paused": paused}})
		host.eventually("the hold on the host", func() bool {
			onHost, held := hostHold(t, host, bot)
			return !onHost && held == paused
		})
	}
	pause(true)
	second, third := create("Sort the shelf"), create("Label the boxes")
	if g := get(third); g.Row.State != proto.WorkStatePlanned || g.Row.Reason != proto.WorkReasonPaused {
		t.Fatalf("queued under a pause = %+v", g.Row)
	}
	do("bottask.move", third, map[string]any{"before": second})
	mac.eventually("the new order", func() bool {
		rows := list(map[string]any{"states": []string{proto.WorkStatePlanned}}).Rows
		return len(rows) == 2 && rows[0].TaskID == third && rows[1].TaskID == second
	})
	pause(false)
	in(third, proto.WorkStateNeeds)
	in(second, proto.WorkStateNeeds)

	say(session(first), "hang")
	in(first, proto.WorkStateWorking)
	fourth := create("Water the plants")
	if g := get(fourth); g.Row.State != proto.WorkStatePlanned {
		t.Fatalf("past the limit = %+v", g.Row)
	}
	do("bottask.start", fourth, nil)
	in(fourth, proto.WorkStateNeeds)
	do("bottask.stop", first, nil)
	in(first, proto.WorkStateNeeds)

	review := handIn(first, "Tidied")
	if code, _ := workRefused(p, "bottask.approve", bot, map[string]any{"taskId": first, "revision": "gone"}); code != proto.CodeStale {
		t.Fatalf("an old revision = %q", code)
	}
	do("bottask.approve", first, map[string]any{"revision": review.Revision})
	in(first, proto.WorkStateApproved)
	do("bottask.reopen", first, nil)
	review = in(first, proto.WorkStateReview)
	do("bottask.sendback", first, map[string]any{"revision": review.Revision, "text": "Once more"})
	mac.eventually("round two", func() bool { return get(first).Row.Round == 2 })
	do("bottask.comment", first, map[string]any{"text": "Mind the dust"})
	comments := work[proto.WorkComments](p, "bottask.comments", bot, map[string]any{"taskId": first})
	if !slices.ContainsFunc(comments.Comments, func(c proto.WorkComment) bool { return c.Text == "Mind the dust" }) {
		t.Fatalf("comments = %+v", comments)
	}

	asking := session(second)
	say(asking, "run ls")
	var asked proto.WorkOpenAsk
	mac.eventually("the ask on the task", func() bool {
		g := get(second)
		if len(g.Asks) == 0 {
			return false
		}
		asked = g.Asks[0]
		return g.Row.State == proto.WorkStateNeeds
	})
	if !strings.HasPrefix(asked.RequestID, "devbox/") || asked.AgentID != asking {
		t.Fatalf("ask = %+v", asked)
	}
	answer := func(id, request string, fields map[string]any) {
		t.Helper()
		msg := map[string]any{"type": "permission.resolve", "id": id, "requestId": request, "decision": "allow"}
		maps.Copy(msg, fields)
		p.Send(msg)
		if m := p.WaitFor("the reply to "+id, func(m Message) bool { return m.ID == id }); m.Type != "ack" {
			t.Fatalf("%s = %s", id, m.Raw)
		}
	}
	online := func() {
		t.Helper()
		mac.eventually("the host online", func() bool {
			l := list(nil)
			return len(l.Hosts) == 1 && l.Hosts[0].State == proto.WorkHostOnline
		})
	}
	dropLink(t, mac, host)()
	online()
	answer("allow", asked.RequestID, nil)
	mac.eventually("the ask answered", func() bool { return len(get(second).Asks) == 0 })

	hostScript(t, host, "linked-ask", "ask Which shelf?")
	relink := dropLink(t, mac, host)
	mac.eventually("the host offline", func() bool {
		l := list(nil)
		return len(l.Hosts) == 1 && l.Hosts[0].State == proto.WorkHostOffline
	})
	made := work[proto.WorkDone](there, "bottask.create", bot, map[string]any{"project": host.Repo, "text": "linked-ask"})
	var open proto.WorkGet
	host.eventually("the question on the host", func() bool {
		open = work[proto.WorkGet](there, "bottask.get", bot, map[string]any{"taskId": made.TaskID})
		return len(open.Asks) == 1
	})
	away := mac.Owner(caps...)
	work[proto.WorkList](away, "bottask.list", "", nil)
	relink()
	away.WaitFor("the push that the tasks are read again", func(m Message) bool {
		var c proto.WorkChanged
		return m.Type == "bottask.changed" && json.Unmarshal([]byte(m.Raw), &c) == nil && c.BotID == bot
	})
	mac.eventually("the question mirrored", func() bool {
		asks, _ := storeOf(mac).Requests("devbox/"+open.Asks[0].AgentID, "open")
		return len(asks) == 1
	})
	answer("shelf", "devbox/"+open.Asks[0].RequestID, map[string]any{"answers": map[string]string{"Which shelf?": "Top"}})
	host.eventually("the question answered there", func() bool {
		return len(work[proto.WorkGet](there, "bottask.get", bot, map[string]any{"taskId": made.TaskID}).Asks) == 0
	})
	online()
	do("bottask.close", made.TaskID, nil)
	do("bottask.delete", made.TaskID, nil)

	note := filepath.Join(host.Home, "state", "bots", bot, "proof.txt")
	if err := os.WriteFile(note, []byte("sorted\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	say(asking, `mcp bot_task_attach {"task":"`+second+`","path":"`+note+`","caption":"The shelf"}`)
	var proof proto.WorkProof
	mac.eventually("the proof on the task", func() bool {
		g := get(second)
		i := slices.IndexFunc(g.Proof, func(x proto.WorkProof) bool { return x.FileID != "" })
		if i >= 0 {
			proof = g.Proof[i]
		}
		return i >= 0
	})
	opened := work[proto.WorkBlob](p, "bottask.file", bot, map[string]any{"taskId": second, "fileId": proof.FileID})
	if string(opened.Data) != "sorted\n" {
		t.Fatalf("proof = %q", opened.Data)
	}
	waiting := handIn(second, "Sorted")

	do("bottask.close", third, nil)
	in(third, proto.WorkStateClosed)
	do("bottask.delete", third, nil)
	mac.eventually("the deleted task gone", func() bool {
		return !slices.ContainsFunc(list(map[string]any{"states": []string{proto.WorkStateClosed}}).Rows, func(r proto.WorkRow) bool { return r.TaskID == third })
	})

	host.Stop(syscall.SIGTERM)
	mac.eventually("the host's tasks as a copy", func() bool {
		l := list(nil)
		return len(l.Hosts) == 1 && l.Hosts[0].State == proto.WorkHostOffline && l.Hosts[0].UpdatedAt > 0 &&
			len(l.Rows) == 3 && !slices.ContainsFunc(l.Rows, func(r proto.WorkRow) bool { return !r.Copy })
	})
	kept := get(second)
	if !kept.Copy || kept.UpdatedAt == 0 || kept.Row.State != proto.WorkStateReview || kept.Revision != waiting.Revision || len(kept.Actions) != 0 {
		t.Fatalf("the copy = %+v", kept)
	}
	if again := work[proto.WorkBlob](p, "bottask.file", bot, map[string]any{"taskId": second, "fileId": proof.FileID}); string(again.Data) != "sorted\n" {
		t.Fatalf("the proof kept here = %q", again.Data)
	}
	if code, message := workRefused(p, "bottask.approve", bot, map[string]any{"taskId": second, "revision": kept.Revision}); code != "unavailable" || !strings.Contains(message, "offline") {
		t.Fatalf("a change while away = %q %q", code, message)
	}
	if code, message := workRefused(p, "bottask.create", bot, map[string]any{"project": mac.Repo, "text": "Later"}); code != "unavailable" || !strings.Contains(message, "offline") {
		t.Fatalf("a task while away = %q %q", code, message)
	}
	if b := botNow(mac, bot); b.Attention != proto.WorkStateNeeds && b.Attention != proto.WorkStateReview {
		t.Fatalf("attention = %q", b.Attention)
	}

	host.up()
	back := time.Now()
	mac.eventually("the host's tasks live again", func() bool {
		l := list(nil)
		return len(l.Hosts) == 1 && l.Hosts[0].State == proto.WorkHostOnline
	})
	t.Logf("online again after %s", time.Since(back))
	do("bottask.approve", second, map[string]any{"revision": get(second).Revision})
	in(second, proto.WorkStateApproved)

	pause(true)
	last := create("Close the gate")
	p.Send(map[string]any{"type": "bot.update", "id": "home", "botId": bot, "patch": map[string]any{"host": ""}})
	waitBot(p, "the bot here again", bot, func(b proto.BotInfo) bool { return b.Host == "" })
	here := planned(proto.WorkStatePlanned, "Close the gate", "")
	planned(proto.WorkStateClosed, "Close the gate", "devbox")
	if g := get(here); g.Copy || g.Row.State != proto.WorkStatePlanned {
		t.Fatalf("moved here = %+v (was %s)", g.Row, last)
	}
	stayed := get(second)
	if !stayed.Copy || stayed.Row.State != proto.WorkStateApproved {
		t.Fatalf("what stayed = %+v", stayed.Row)
	}
	if code, message := workRefused(p, "bottask.reopen", bot, map[string]any{"taskId": second}); code != "unavailable" || !strings.Contains(message, "stayed on") {
		t.Fatalf("a change to what stayed = %q %q", code, message)
	}
}

func hostScript(t *testing.T, host *Harness, name string, lines ...string) {
	t.Helper()
	fakeScript(t, &Harness{Home: host.UserHome()}, name, lines...)
}

func hostGh(h *Harness) {
	user := &Harness{t: h.t, Home: h.UserHome()}
	fakeGh(user)
	gh := filepath.Join(user.Home, "bin", "gh")
	script, err := os.ReadFile(gh)
	if err != nil {
		h.t.Fatal(err)
	}
	merges := `*PUT*) echo "$*" >> "` + user.Home + `/merged"; echo '{"merged":true}' ;;
*/pulls/7*)`
	if err := os.WriteFile(gh, []byte(strings.Replace(string(script), "*/pulls/7*)", merges, 1)), 0o755); err != nil {
		h.t.Fatal(err)
	}
}

func TestALinkedBotsWorkIsReadReviewedRetriedAndMergedOnItsHost(t *testing.T) {
	mac, host := linkedHost(t, hostGh)
	p := mac.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot := createBot(p, mac, "Builder")
	moveBot(p, bot, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") })
	in := func(task, state string) (g proto.WorkGet) {
		t.Helper()
		mac.eventually(task+" "+state, func() bool {
			g = work[proto.WorkGet](p, "bottask.get", bot, map[string]any{"taskId": task})
			return g.Row.State == state
		})
		return g
	}
	create := func(text string) string {
		t.Helper()
		return work[proto.WorkDone](p, "bottask.create", bot, map[string]any{"project": mac.Repo, "text": text}).TaskID
	}

	hostScript(t, host, "linked-lead", `mcp delegate_task {"task":"linked-worker","title":"Build","project":"`+host.Repo+`"}`)
	hostScript(t, host, "linked-worker", "put-file a.txt one", "exec "+commitOne, "say built, now linked-submit")
	hostScript(t, host, "linked-submit", `mcp bot_task_submit {"summary":"The file is there"}`)
	task := create("linked-lead")
	in(task, proto.WorkStateReview)
	on := func(fields map[string]any) map[string]any {
		msg := map[string]any{"taskId": task}
		maps.Copy(msg, fields)
		return msg
	}

	changes := work[proto.WorkChanges](p, "bottask.changes", bot, on(map[string]any{"scope": "all"}))
	if len(changes.Branches) != 1 || len(changes.Branches[0].Commits) != 1 || changes.Branches[0].Files[0].Path != "a.txt" {
		t.Fatalf("changes = %+v", changes)
	}
	branch := changes.Branches[0].ID
	diff := work[map[string]any](p, "bottask.diff", bot, on(map[string]any{"branchId": branch, "path": "a.txt", "scope": "all"}))
	if raw, _ := json.Marshal(diff["diff"]); diff["branchId"] != branch || !strings.Contains(string(raw), "one") {
		t.Fatalf("diff = %v", diff)
	}
	proof := work[proto.WorkPR](p, "bottask.pr", bot, on(map[string]any{"branchId": branch})).Proof
	if proof.PR == nil || proof.PR.Number != 7 || proof.Gate != "ready" {
		t.Fatalf("proof = %+v", proof)
	}

	// The second opinion's prompt quotes what was asked, so its own script goes by the tool it is told to use.
	hostScript(t, host, "bot_task_findings", `mcp bot_task_findings {"findings":[{"path":"a.txt","line":1,"side":"new","text":"Only one line"}]}`)
	work[proto.WorkDone](p, "bottask.review", bot, on(map[string]any{"branchId": branch, "agent": "claude"}))
	var reviewed proto.WorkGet
	mac.eventually("the second opinion", func() bool {
		reviewed = work[proto.WorkGet](p, "bottask.get", bot, on(nil))
		return reviewed.Row.State == proto.WorkStateReview && slices.ContainsFunc(reviewed.Runs, func(r proto.WorkRun) bool {
			return r.Kind == proto.WorkRunReview && r.State == proto.WorkRunDone && strings.HasPrefix(r.SessionID, "devbox/")
		})
	})

	proof = work[proto.WorkPR](p, "bottask.pr", bot, on(map[string]any{"branchId": branch})).Proof
	work[proto.WorkDone](p, "bottask.merge", bot, on(map[string]any{"revision": reviewed.Revision, "branchId": branch, "number": 7, "proofRevision": proof.Revision}))
	in(task, proto.WorkStateApproved)
	if merged, err := os.ReadFile(filepath.Join(host.UserHome(), "merged")); err != nil || !strings.Contains(string(merged), "repos/acme/site/pulls/7/merge") {
		t.Fatalf("merged on the host = %q %v", merged, err)
	}

	hostScript(t, host, "linked-boom", "exec true", "crash")
	boom := create("linked-boom")
	if g := in(boom, proto.WorkStateNeeds); g.Row.Reason != "failed" || !slices.Contains(g.Actions, "retry") {
		t.Fatalf("after the crash = %+v %v", g.Row, g.Actions)
	}
	hostScript(t, host, "linked-boom", `mcp bot_task_submit {"summary":"Done"}`)
	work[proto.WorkDone](p, "bottask.retry", bot, map[string]any{"taskId": boom})
	in(boom, proto.WorkStateReview)
}

func TestASearchOfALinkedHostThatIsAwayMatchesWhatATaskAsksUntilTheTaskIsGone(t *testing.T) {
	mac, host := linkedHost(t)
	caps := []string{proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2}
	p := mac.Owner(caps...)
	bot := createBot(p, mac, "Builder")
	moveBot(p, bot, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") })
	there := host.Owner(caps...)
	search := func(query string) proto.WorkList {
		t.Helper()
		return work[proto.WorkList](p, "bottask.list", "", map[string]any{"botIds": []string{bot}, "query": query})
	}
	work[proto.WorkList](p, "bottask.list", "", nil)

	made := work[proto.WorkDone](there, "bottask.create", bot, map[string]any{"project": host.Repo, "text": "Tidy the shed\n\nThen water the ferns by the door."})
	p.WaitFor("the task mirrored", func(m Message) bool {
		var c proto.WorkChanged
		return m.Type == "bottask.changed" && json.Unmarshal([]byte(m.Raw), &c) == nil && c.TaskID == made.TaskID
	})
	db, err := sql.Open("sqlite", "file:"+filepath.Join(mac.Home, "state", "orchestrator.db")+"?_pragma=busy_timeout(5000)")
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	kept := func(part string) (n int) {
		t.Helper()
		if err := db.QueryRow(`SELECT COUNT(*) FROM bot_task_mirror WHERE task_id = ? AND (? = '' OR part = ?)`, made.TaskID, part, part).Scan(&n); err != nil {
			t.Fatal(err)
		}
		return n
	}
	// Read behind the rows, so it may come after the push.
	mac.eventually("its request kept", func() bool { return kept("request") == 1 })
	offline := func() (back func()) {
		t.Helper()
		back = dropLink(t, mac, host)
		mac.eventually("the host offline", func() bool {
			l := search("")
			return len(l.Hosts) == 1 && l.Hosts[0].State == proto.WorkHostOffline
		})
		return back
	}

	relink := offline()
	found := search("water the FERNS")
	c := found.Counts
	if len(found.Rows) != 1 || found.Rows[0].TaskID != made.TaskID || !found.Rows[0].Copy || c.Needs+c.Review+c.Working+c.Planned+c.Approved+c.Closed != 1 {
		t.Fatalf("by the request = %+v", found)
	}
	if missed := search("water the roses"); len(missed.Rows) != 0 {
		t.Fatalf("by other words = %+v", missed.Rows)
	}
	relink()

	work[proto.WorkDone](there, "bottask.close", bot, map[string]any{"taskId": made.TaskID})
	work[proto.WorkDone](there, "bottask.delete", bot, map[string]any{"taskId": made.TaskID})
	mac.eventually("everything kept of the task gone", func() bool { return kept("") == 0 })
	offline()
	if gone := search("water the ferns"); len(gone.Rows) != 0 {
		t.Fatalf("after deleting = %+v", gone.Rows)
	}
}

func TestTheOwnersWordToAWorkerOnALinkedHostIsSentOnToIt(t *testing.T) {
	mac, host := linkedHost(t)
	there := host.Owner(proto.CapOrchestrator)
	phone, parent := phoneChat(t, mac)
	phone.Prompt(parent, `mcp delegate_task {"task":"await go","target":{"environmentId":"devbox"}}`)
	child := hostTask(mac, phone, parent, 1, "working").ChildID

	owner := mac.Owner(proto.CapOrchestrator, proto.CapDelivery)
	owner.Send(map[string]any{"type": "agent.prompt", "id": "again", "agentId": child, "text": "cover the errors too"})
	if m := owner.WaitFor("the answer", func(m Message) bool { return m.ID == "again" }); m.Type != "ack" {
		t.Fatalf("refused: %s", m.Raw)
	}
	if err := os.WriteFile(filepath.Join(host.UserHome(), "go"), nil, 0o600); err != nil {
		t.Fatal(err)
	}
	there.WaitFor("the worker answering it on the host", func(m Message) bool {
		return m.Type == "agent.stream" && m.AgentID == strings.TrimPrefix(child, "devbox/") && strings.Contains(m.Item.Text, "cover the errors too")
	})
}

func TestTheOwnersWordToAHostedBotsWorkerIsSentOnToIt(t *testing.T) {
	mac, host := linkedHost(t, hostGh)
	p := mac.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2, proto.CapDelivery)
	there := host.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot := createBot(p, mac, "Builder")
	moveBot(p, bot, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") })
	hostScript(t, host, "linked-lead", `mcp delegate_task {"task":"linked-worker","title":"Build","project":"`+host.Repo+`"}`)
	hostScript(t, host, "linked-worker", "put-file a.txt one", "exec "+commitOne, "say built, now linked-submit")
	hostScript(t, host, "linked-submit", `mcp bot_task_submit {"summary":"The file is there"}`)
	task := work[proto.WorkDone](p, "bottask.create", bot, map[string]any{"project": mac.Repo, "text": "linked-lead"}).TaskID

	mac.eventually("the hand-in", func() bool {
		rows := work[proto.WorkList](p, "bottask.list", "", map[string]any{"botIds": []string{bot}}).Rows
		return len(rows) == 1 && rows[0].State == proto.WorkStateReview
	})
	// Read on the host: a task opened from here would have this computer follow its sessions first.
	var worker string
	for _, r := range work[proto.WorkGet](there, "bottask.get", bot, map[string]any{"taskId": task}).Runs {
		if r.Kind == proto.WorkRunWorker {
			worker = "devbox/" + r.SessionID
		}
	}

	p.Send(map[string]any{"type": "agent.prompt", "id": "again", "agentId": worker, "text": "cover the errors too"})
	if m := p.WaitFor("the answer", func(m Message) bool { return m.ID == "again" }); m.Type != "ack" {
		t.Fatalf("refused: %s", m.Raw)
	}
	there.WaitFor("the words on the host", func(m Message) bool {
		return m.Type == "agent.stream" && m.AgentID == strings.TrimPrefix(worker, "devbox/") && strings.Contains(m.Item.Text, "cover the errors too")
	})
}

// The host lists the copy for nobody.
func hostHold(t *testing.T, host *Harness, bot string) (paused, held bool) {
	t.Helper()
	db, err := sql.Open("sqlite", "file:"+statedb.Path(host.Home)+"?_pragma=busy_timeout(5000)")
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	if err := db.QueryRow(`SELECT paused, queue_held FROM bots WHERE id = ?`, bot).Scan(&paused, &held); err != nil {
		t.Log(err)
	}
	return paused, held
}

func TestAPausedBotShippedToAHostStartsNoTaskThere(t *testing.T) {
	_, host := linkedHost(t)
	db, err := statedb.Open(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	mac := botstore.Open(db, t.TempDir(), nil)
	b, err := mac.CreateBot(botstore.Bot{Name: "Builder", Paused: true}, []byte("You build."), nil, 1)
	if err != nil {
		t.Fatal(err)
	}
	sh, err := mac.Ship(b.ID)
	if err != nil {
		t.Fatal(err)
	}
	sh.Project = "wt"
	p := host.Owner(proto.CapBotsV2, proto.CapBotsHost, proto.CapOrchestrator, proto.CapBotTasksV2, proto.CapBoard)
	update := func(id string, paused bool) Message {
		t.Helper()
		p.Send(map[string]any{"type": "bot.update", "id": id, "botId": b.ID, "patch": map[string]any{"paused": paused}})
		return p.WaitFor("the reply to "+id, func(m Message) bool { return m.ID == id })
	}
	ship := func(id string) {
		t.Helper()
		p.Send(map[string]any{"type": "bot.host.open", "id": id, "shipment": sh, "from": "mac"})
		if m := p.WaitFor("the bot open", func(m Message) bool { return m.ID == id }); m.Type != "bot.host.opened" {
			t.Fatalf("shipping: %s", m.Raw)
		}
	}
	row := func(task string) proto.WorkRow {
		t.Helper()
		return work[proto.WorkGet](p, "bottask.get", b.ID, map[string]any{"taskId": task}).Row
	}
	if m := update("early", true); m.Type != "error" {
		t.Fatalf("a bot the host has no copy of: %s", m.Raw)
	}
	ship("first")
	if paused, held := hostHold(t, host, b.ID); paused || !held {
		t.Fatalf("the copy is paused %v, its queue held %v", paused, held)
	}
	task := work[proto.WorkDone](p, "bottask.create", b.ID, map[string]any{"project": sh.Project, "text": "Feed the cat"}).TaskID
	if r := row(task); r.State != proto.WorkStatePlanned {
		t.Fatalf("the paused bot's task is %s", r.State)
	}
	ship("again")
	if r := row(task); r.State != proto.WorkStatePlanned {
		t.Fatalf("shipped again, the paused bot's task is %s", r.State)
	}
	if a := p.Board("save", "ticket", map[string]any{"ticket": ticketDraft(host, "Sweep the floor"), "start": false}); a.Type != "ack" {
		t.Fatalf("saving a ticket: %s", a.Raw)
	}
	ticket := p.WaitTicket("the ticket", func(x proto.Ticket) bool { return x.Title == "Sweep the floor" })
	p.Send(map[string]any{"type": "bot.ticket.hand", "id": "hand", "botId": b.ID, "ticketId": ticket.ID})
	if m := p.WaitFor("the hand-off", func(m Message) bool { return m.ID == "hand" }); m.Type == "error" {
		t.Fatalf("Board's hand-off to a held copy: %s", m.Raw)
	}
	if m := update("go", false); m.Type == "error" {
		t.Fatalf("resume: %s", m.Raw)
	}
	host.eventually("the task at work", func() bool { return row(task).State != proto.WorkStatePlanned })
}

func TestATaskThatWaitsForStartStaysBehindWhenItsBotMoves(t *testing.T) {
	mac, _ := linkedHost(t)
	p := mac.Owner(proto.CapBotsV2, proto.CapOrchestrator, proto.CapBotTasksV2)
	bot, home := startBot(p, mac, "Scout")
	p.Send(map[string]any{"type": "bot.update", "id": "ask", "botId": bot, "patch": map[string]any{"newWork": "ask"}})
	waitBot(p, "the bot asking before new work", bot, func(b proto.BotInfo) bool { return b.NewWork == "ask" })
	toolReply(p, home, `delegate_task {"task":"say hi","title":"Say hi","project":"`+mac.Repo+`"}`)
	planned := func() []proto.WorkRow {
		return work[proto.WorkList](p, "bottask.list", "", map[string]any{"botIds": []string{bot}, "states": []string{proto.WorkStatePlanned}}).Rows
	}
	mac.eventually("the task that waits for Start", func() bool { rows := planned(); return len(rows) == 1 && rows[0].Reason == proto.WorkReasonStart })
	held := planned()[0].TaskID
	p.Send(map[string]any{"type": "bot.update", "id": "hold", "botId": bot, "patch": map[string]any{"paused": true}})
	waitBot(p, "the bot paused", bot, func(b proto.BotInfo) bool { return b.Paused })
	work[proto.WorkDone](p, "bottask.create", bot, map[string]any{"project": mac.Repo, "text": "Feed the cat"})

	moveBot(p, bot, "devbox", func(b proto.BotInfo) bool { return strings.HasPrefix(b.HomeAgentID, "devbox/") })
	var rows []proto.WorkRow
	mac.eventually("the queued task on the host", func() bool {
		rows = planned()
		return slices.ContainsFunc(rows, func(r proto.WorkRow) bool { return r.Title == "Feed the cat" && r.Host == "devbox" })
	})
	i := slices.IndexFunc(rows, func(r proto.WorkRow) bool { return r.TaskID == held })
	if i < 0 || rows[i].Host != "" || rows[i].Reason != proto.WorkReasonStart || slices.ContainsFunc(rows, func(r proto.WorkRow) bool { return r.Title == rows[i].Title && r.TaskID != held }) {
		t.Fatalf("planned = %+v", rows)
	}
	if got := work[proto.WorkGet](p, "bottask.get", bot, map[string]any{"taskId": held}).Actions; !slices.Equal(got, []string{proto.WorkActionClose}) {
		t.Errorf("it offers %v", got)
	}
}
