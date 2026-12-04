package botstore

import (
	"fmt"
	"slices"
)

// HopError is a hand-off the chain check refuses. Code is CodeNotAMember, CodeChainTooDeep or CodeChainLoop. From
// and To are the bots: ids as CheckHop returns them, names once a caller swaps them in for the message. To is ""
// for a worker start.
type HopError struct{ Code, From, To string }

// Error speaks to the bot that tried the hand-off and says what to do instead.
func (e *HopError) Error() string {
	to := e.To
	if to == "" {
		to = "a worker"
	}
	switch e.Code {
	case CodeNotAMember:
		return fmt.Sprintf("%s is not a member of a group you share; hand work only to members of your groups, or leave bot out to start a worker", to)
	case CodeChainLoop:
		return fmt.Sprintf("%s is already working on this job further up the chain; report back to whoever handed it to you instead", to)
	case CodeChainTooDeep:
		return fmt.Sprintf("You can't hand this to %s: a worker hands nothing on, and a job goes at most %d hand-offs below where it started. Do the work or report back", to, MaxChainDepth)
	}
	return e.Code
}

// CheckHop rules on a run handing work to the bot to ("" starts a worker); shares says whether the two bots share a
// group. A worker is a leaf; a worker start is otherwise always allowed; else the target must be a member, must not
// be in the chain already (that includes the caller itself), and must sit at most MaxChainDepth hops below the root.
func CheckHop(from Run, to string, shares bool) *HopError {
	hop := &HopError{From: from.BotID, To: to}
	switch {
	case from.Kind == KindWorker:
		hop.Code = CodeChainTooDeep
	case to == "":
		return nil
	case !shares:
		hop.Code = CodeNotAMember
	case slices.Contains(from.Chain, to):
		hop.Code = CodeChainLoop
	case from.Depth+1 > MaxChainDepth:
		hop.Code = CodeChainTooDeep
	default:
		return nil
	}
	return hop
}
