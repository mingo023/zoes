package botstore

import (
	"errors"
	"strings"
	"testing"
)

func run(kind string, depth int, chain ...string) Run {
	return Run{ID: "run_x", BotID: chain[len(chain)-1], Kind: kind, Chain: chain, Depth: depth}
}

// Each case is one hop the chain check rules on; code "" means the hop is allowed.
func TestCheckHopRulesOnEveryKindOfHandOff(t *testing.T) {
	for _, c := range []struct {
		name   string
		from   Run
		to     string
		shares bool
		code   string
	}{
		{"a bot hands work to a member it shares a group with", run(KindChat, 0, "bot_pm"), "bot_qa", true, ""},
		{"a bot starts a worker", run(KindChat, 0, "bot_pm"), "", false, ""},
		{"a bot at the deepest hop still starts a worker", run(KindDelegated, MaxChainDepth, "bot_a", "bot_b", "bot_c", "bot_d", "bot_e", "bot_f"), "", false, ""},
		{"a worker hands nothing to a bot", run(KindWorker, 1, "bot_pm", "bot_tl"), "bot_qa", true, CodeChainTooDeep},
		{"a worker starts no worker", run(KindWorker, 1, "bot_pm", "bot_tl"), "", true, CodeChainTooDeep},
		{"a bot in no shared group is not a member", run(KindChat, 0, "bot_pm"), "bot_seo", false, CodeNotAMember},
		{"not a member wins over a loop", run(KindDelegated, 1, "bot_pm", "bot_tl"), "bot_pm", false, CodeNotAMember},
		{"handing the job back to an ancestor is a loop", run(KindDelegated, 2, "bot_pm", "bot_tl", "bot_qa"), "bot_pm", true, CodeChainLoop},
		{"handing the job to yourself is a loop", run(KindDelegated, 1, "bot_pm", "bot_tl"), "bot_tl", true, CodeChainLoop},
		{"the fifth hop below the root is allowed", run(KindDelegated, MaxChainDepth-1, "bot_a", "bot_b", "bot_c", "bot_d", "bot_e"), "bot_f", true, ""},
		{"the sixth hop below the root is too deep", run(KindDelegated, MaxChainDepth, "bot_a", "bot_b", "bot_c", "bot_d", "bot_e", "bot_f"), "bot_g", true, CodeChainTooDeep},
		{"an automation root hands work on like a chat", run(KindAutomation, 0, "bot_seo"), "bot_writer", true, ""},
	} {
		err := CheckHop(c.from, c.to, c.shares)
		switch {
		case c.code == "" && err != nil:
			t.Errorf("%s: refused with %s", c.name, err.Code)
		case c.code != "" && err == nil:
			t.Errorf("%s: allowed, want %s", c.name, c.code)
		case c.code != "" && (err.Code != c.code || err.From != c.from.BotID || err.To != c.to):
			t.Errorf("%s: %+v, want code %s from %s to %s", c.name, err, c.code, c.from.BotID, c.to)
		}
	}
}

// A HopError is an error whose message names the bots and says what to do instead.
func TestAHopErrorTellsTheBotWhatToDoInstead(t *testing.T) {
	for code, want := range map[string]string{
		CodeNotAMember:   "QA is not a member of a group you share",
		CodeChainLoop:    "QA is already working on this job",
		CodeChainTooDeep: "at most 5 hand-offs",
	} {
		var err error = &HopError{Code: code, From: "PM", To: "QA"}
		var h *HopError
		if !errors.As(err, &h) || h.Code != code {
			t.Fatalf("%s: errors.As found %+v", code, h)
		}
		if !strings.Contains(err.Error(), want) {
			t.Errorf("%s: %q, want it to say %q", code, err.Error(), want)
		}
	}
}
