package bottask

import (
	"context"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// mergeClaim is a task's merge under way. GitHub takes none back, so nothing else changes the task until it is written
// down. It is kept in memory only: one that dies with pocketd holds nothing up, and the next merge finds the pull
// request merged and writes that down.
type mergeClaim struct {
	over chan struct{}
	pr   *proto.ProofPR // set once GitHub merged it
}

// claim makes a merge of task id the only change to it until release runs. It waits for one under way.
func (s *Tasks) claim(ctx context.Context, id string) (release func(), err error) {
	mine := &mergeClaim{over: make(chan struct{})}
	for {
		var other *mergeClaim
		// In a transaction, so whatever began to write before the claim has written.
		if err := s.store.Tx(func(*orch.Tx) error {
			s.mu.Lock()
			defer s.mu.Unlock()
			if other = s.merges[id]; other == nil {
				s.merges[id] = mine
			}
			return nil
		}); err != nil {
			return nil, err
		}
		if other == nil {
			break
		}
		select {
		case <-other.over:
		case <-ctx.Done():
			return nil, ctx.Err()
		}
	}
	return func() {
		s.mu.Lock()
		delete(s.merges, id)
		s.mu.Unlock()
		close(mine.over)
		s.touch(id)
	}, nil
}

// merging is the merge under way on task id, nil for none.
func (s *Tasks) merging(id string) *mergeClaim {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.merges[id]
}

// merge merges a branch's pull request as its owner saw it, under the claim its caller holds. One merged by an attempt
// that died before it was written down counts as merged now.
func (s *Tasks) merge(ctx context.Context, v *view, r proto.BotTaskRequest) error {
	b := v.branch(r.BranchID)
	if b == nil {
		return refuse(orch.CodeNotFound, "This branch is none of the task's")
	}
	if _, err := ruleFor(v.Task, Event{Kind: evMerge, OpenPR: true}); err != nil {
		return err
	}
	claim := s.merging(v.ID)
	if claim.pr == nil {
		pr, err := s.mergeNow(ctx, v, b, r)
		if err != nil {
			return err
		}
		claim.pr = pr
	}
	b.PR = claim.pr.PRRef
	if err := v.step(Event{Kind: evMerge, OpenPR: true}); err != nil {
		return err
	}
	v.log(proto.WorkEventMerged, byOwner, proto.WorkEvent{Text: claim.pr.URL})
	return nil
}

func (s *Tasks) mergeNow(ctx context.Context, v *view, b *Branch, r proto.BotTaskRequest) (*proto.ProofPR, error) {
	p, err := s.host.Prove(ctx, v.bot, b.Tree, b.Name)
	if err != nil {
		return nil, err
	}
	if p.PR == nil || p.PR.Number != r.Number {
		return nil, refuse(orch.CodeConflict, "This branch has no such pull request")
	}
	if !p.Merged {
		switch {
		case p.Problem != "" || p.Gate != "ready":
			return nil, refuse(orch.CodeConflict, "This pull request can't be merged now")
		case p.Revision != r.ProofRevision:
			return nil, refuse(proto.CodeStale, "The pull request changed since you checked it. Check it again, then merge")
		}
		// Its owner leaving can't stop GitHub, only keep it from being written down.
		if err := s.host.Merge(context.WithoutCancel(ctx), b.Tree, p.PR.PRRef, p.Commit); err != nil {
			return nil, refuse(orch.CodeUnavailable, err.Error())
		}
	}
	return p.PR, nil
}
