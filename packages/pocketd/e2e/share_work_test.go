//go:build unix

package e2e

import (
	"crypto/rand"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"pocketd/internal/proto"
)

func TestAHostTaskReadsAnUncommittedEditAndReturnsItsChangeAsABranch(t *testing.T) {
	mac, host := linkedHost(t)
	t.Cleanup(func() {
		if t.Failed() {
			for _, h := range []*Harness{mac, host} {
				b, _ := os.ReadFile(filepath.Join(h.Home, "logs", "pocketd.log"))
				t.Log(string(b))
			}
		}
	})
	if err := os.WriteFile(filepath.Join(mac.Repo, "caller.txt"), []byte("not committed\n"), 0600); err != nil {
		t.Fatal(err)
	}
	phone, parent := phoneChat(t, mac)
	phone.Prompt(parent, `mcp delegate_task {"task":"copy-file caller.txt result.txt","title":"Desktop tests","target":{"environmentId":"devbox"}}`)
	var task proto.Delegation
	mac.eventually("task result", func() bool {
		tasks := delegationsOf(phone, parent)
		if len(tasks) == 0 {
			return false
		}
		task = tasks[0]
		if task.Status == "failed" {
			t.Fatalf("%+v", task)
		}
		return task.Status == "completed"
	})
	if task.ResultBranch != "zoes/task-desktop-tests" || !strings.Contains(task.Summary, "not committed") {
		t.Fatalf("%+v", task)
	}
	out, err := exec.Command("git", "-C", mac.Repo, "show", task.ResultBranch+":result.txt").CombinedOutput()
	if err != nil || string(out) != "not committed\n" {
		t.Fatalf("%s %v", out, err)
	}
	if _, err = os.Stat(filepath.Join(mac.Repo, "result.txt")); !os.IsNotExist(err) {
		t.Fatal("result merged", err)
	}
}

func signedForTasks(h *Harness) {
	dir := filepath.Join(h.UserHome(), ".claude")
	if err := os.MkdirAll(dir, 0700); err != nil {
		h.t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, ".credentials.json"), []byte(`{"claudeAiOauth":{"accessToken":"test-task-token"}}`), 0600); err != nil {
		h.t.Fatal(err)
	}
}
func setTaskLimit(p *Phone, id string, limit int) {
	p.Send(map[string]any{"type": "machine.tasks.set", "id": "limit-" + id, "settings": map[string]any{"machineId": id, "limit": limit, "throughMac": false}})
	p.WaitFor("task limit saved", func(m Message) bool { return m.Type == "ack" && m.ID == "limit-"+id })
}
func TestTenAutoTasksSpreadAndRespectTheMachineLimits(t *testing.T) {
	mac, _ := linkedHost(t, signedForTasks)
	signedForTasks(mac)
	owner := mac.Owner(proto.CapShareWork)
	setTaskLimit(owner, "", 5)
	setTaskLimit(owner, "devbox", 5)
	if out, code := mac.Pocketd("config", "set", "orchestrator.perSession", "20"); code != 0 {
		t.Fatalf("%s", out)
	}
	phone, parent := phoneChat(t, mac)
	phone.Prompt(parent, `mcp-ten delegate_task {"task":"hang","target":{"environmentId":"auto"}}`)
	mac.eventually("ten placed tasks", func() bool {
		tasks := delegationsOf(phone, parent)
		if len(tasks) != 10 {
			return false
		}
		counts := map[string]int{}
		for _, task := range tasks {
			if task.Status == "failed" {
				t.Fatalf("%+v", task)
			}
			if task.Status != "working" {
				return false
			}
			counts[task.EnvironmentID]++
		}
		if counts[""] > 5 || counts["devbox"] > 5 {
			t.Fatal(counts)
		}
		return counts[""] == 5 && counts["devbox"] == 5
	})
}

func hostRelay(t *testing.T, on, localAllowed bool) (*Harness, *Phone, string) {
	t.Helper()
	mac, host := linkedHost(t)
	owner := mac.Owner(proto.CapShareWork, proto.CapMachinePolicy)
	if localAllowed {
		owner.Send(map[string]any{"type": "machine.policy.set", "id": "allow-mac", "policy": proto.MachinePolicy{MachineID: "", AgentsFromOthers: "run", HighestAccess: "edits"}})
		owner.WaitFor("Mac policy saved", func(m Message) bool { return m.Type == "ack" && m.ID == "allow-mac" })
	}
	owner.Send(map[string]any{"type": "machine.tasks.set", "id": "host-bridge", "settings": proto.MachineTasks{MachineID: "devbox", Limit: 8, ThroughMac: on}})
	owner.WaitFor("host toggle saved", func(m Message) bool { return m.Type == "ack" && m.ID == "host-bridge" })
	phone, parent := phoneChat(t, host)
	return host, phone, parent
}
func relayTask(t *testing.T, p *Phone, parent string) proto.Delegation {
	t.Helper()
	p.Prompt(parent, `mcp delegate_task {"task":"copy-file caller.txt result.txt","title":"Through Mac","target":{"environmentId":"this-mac"}}`)
	var task proto.Delegation
	p.WaitFor("host relay terminal result", func(m Message) bool {
		if m.Type != "delegation.update" || m.AgentID != parent {
			return false
		}
		var update proto.DelegationUpdate
		if err := json.Unmarshal([]byte(m.Raw), &update); err != nil {
			t.Fatal(err)
		}
		task = update.Delegation
		return task.Status == "completed" || task.Status == "failed"
	})
	return task
}
func TestAHostCannotRequestTasksThroughTheMacWhileTheToggleIsOff(t *testing.T) {
	_, phone, parent := hostRelay(t, false, true)
	if task := relayTask(t, phone, parent); task.Status != "failed" {
		t.Fatal(task)
	}
}
func TestAHostCannotUseThisMacWhileItsPolicyIsNothing(t *testing.T) {
	_, phone, parent := hostRelay(t, true, false)
	if task := relayTask(t, phone, parent); task.Status != "failed" || !strings.Contains(task.Error, "available") {
		t.Fatal(task)
	}
}
func TestAnEnabledHostReturnsItsTaskBranchThroughTheMacsExistingConnection(t *testing.T) {
	host, phone, parent := hostRelay(t, true, true)
	if err := os.WriteFile(filepath.Join(host.Repo, "caller.txt"), []byte("from host\n"), 0600); err != nil {
		t.Fatal(err)
	}
	task := relayTask(t, phone, parent)
	if task.Status != "completed" || task.ResultBranch != "zoes/task-through-mac" {
		t.Fatal(task)
	}
	out, err := exec.Command("git", "-C", host.Repo, "show", task.ResultBranch+":result.txt").CombinedOutput()
	if err != nil || string(out) != "from host\n" {
		t.Fatalf("%s %v", out, err)
	}
}

func TestABundleOverFiftyMegabytesAsksBeforeSendingAnyCode(t *testing.T) {
	mac, host := linkedHost(t)
	data := make([]byte, 51*1024*1024)
	if _, err := rand.Read(data); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(mac.Repo, "large.bin"), data, 0600); err != nil {
		t.Fatal(err)
	}
	owner := mac.Owner(proto.CapMachinePolicy)
	phone, parent := phoneChat(t, mac)
	phone.Prompt(parent, `mcp delegate_task {"task":"large task","target":{"environmentId":"devbox"}}`)
	card := machineCard(owner, "send")
	if card.Machine.Bytes <= 50*1024*1024 {
		t.Fatal(card.Machine.Bytes)
	}
	if entries, err := os.ReadDir(filepath.Join(host.UserHome(), ".zoes", "move")); err == nil && len(entries) > 0 {
		t.Fatal("code sent before approval")
	}
	answerMachine(owner, card, "deny")
	phone.WaitFor("large task denied", func(m Message) bool {
		return m.Type == "delegation.update" && m.AgentID == parent && m.Delegation.Status == "failed"
	})
}

func TestTheHostsOwnDaemonStoresTheLimitChosenOnTheMac(t *testing.T) {
	mac, host := linkedHost(t)
	owner := mac.Owner(proto.CapShareWork)
	setTaskLimit(owner, "devbox", 3)
	native := host.Owner(proto.CapShareWork)
	native.WaitFor("the host's own agent limit", func(m Message) bool {
		if m.Type != "machine.tasks.list" {
			return false
		}
		var list proto.MachineTasksList
		if err := json.Unmarshal([]byte(m.Raw), &list); err != nil {
			t.Fatal(err)
		}
		for _, row := range list.Items {
			if row.MachineID == "" && row.Limit == 3 {
				return true
			}
		}
		return false
	})
}

func TestAutoPlacementSkipsAnOfflineHostWithoutWaitingForIt(t *testing.T) {
	mac, host := linkedHost(t, signedForTasks)
	signedForTasks(mac)
	dropLink(t, mac, host)
	phone, parent := phoneChat(t, mac)
	phone.Prompt(parent, `mcp delegate_task {"task":"hang","target":{"environmentId":"auto"}}`)
	task := hostTask(mac, phone, parent, 1, "working")
	if task.EnvironmentID != "" {
		t.Fatal("placed on an offline machine", task)
	}
}
