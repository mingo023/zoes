package claude

import "pocketd/internal/proto"

// Claude writes a message once for each of its blocks, each with the whole message's usage, so a message counts once,
// by its id.
type spend struct {
	turn    map[string]proto.TurnUsage
	counted map[string]bool
}

func (s *spend) add(p Line) {
	m := p.l.Message
	if p.l.Type != "assistant" || m.Usage == nil || m.ID == "" || s.counted[m.ID] {
		return
	}
	if s.turn == nil {
		s.turn, s.counted = map[string]proto.TurnUsage{}, map[string]bool{}
	}
	s.turn[m.ID] = proto.TurnUsage{
		InputTokens:     int(m.Usage.InputTokens + m.Usage.CacheCreationInputTokens),
		OutputTokens:    int(m.Usage.OutputTokens),
		CacheReadTokens: int(m.Usage.CacheReadInputTokens),
	}
}

// nil when Claude reported none.
func (s *spend) take() *proto.TurnUsage {
	var total proto.TurnUsage
	for id, u := range s.turn {
		total.InputTokens += u.InputTokens
		total.OutputTokens += u.OutputTokens
		total.CacheReadTokens += u.CacheReadTokens
		s.counted[id] = true
	}
	clear(s.turn)
	if total == (proto.TurnUsage{}) {
		return nil
	}
	return &total
}
