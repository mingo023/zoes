package codex

import "pocketd/internal/proto"

// tokens is what codex counts of one model call, or of a thread so far; its input includes what came from cache.
type tokens struct {
	TotalTokens       int64 `json:"totalTokens"`
	InputTokens       int64 `json:"inputTokens"`
	CachedInputTokens int64 `json:"cachedInputTokens"`
	OutputTokens      int64 `json:"outputTokens"`
}

// spend totals a turn's usage as what each thread's running total grew by, the chat's and its sub-agents'.
type spend struct {
	total, counted map[string]tokens // by thread: codex's latest total, and what turn results already took of it
}

func (s *Session) tally(thread string, total, last tokens) {
	own := thread == "" || thread == s.thread
	if !own && s.agents[thread] == "" {
		return
	}
	if s.spent.total == nil {
		s.spent.total, s.spent.counted = map[string]tokens{}, map[string]tokens{}
	}
	if _, known := s.spent.counted[thread]; !known {
		// Between turns, as after a resume, the chat's total is what earlier turns took.
		base := total
		if !own || s.turning {
			base = tokens{InputTokens: total.InputTokens - last.InputTokens, CachedInputTokens: total.CachedInputTokens - last.CachedInputTokens, OutputTokens: total.OutputTokens - last.OutputTokens}
		}
		s.spent.counted[thread] = base
	}
	s.spent.total[thread] = total
}

// take is what the threads grew by since the last take, nil when codex reported nothing.
func (s *spend) take() *proto.TurnUsage {
	var u proto.TurnUsage
	for thread, total := range s.total {
		was := s.counted[thread]
		cached := total.CachedInputTokens - was.CachedInputTokens
		u.InputTokens += int(total.InputTokens - was.InputTokens - cached)
		u.OutputTokens += int(total.OutputTokens - was.OutputTokens)
		u.CacheReadTokens += int(cached)
		s.counted[thread] = total
	}
	if u == (proto.TurnUsage{}) {
		return nil
	}
	return &u
}
