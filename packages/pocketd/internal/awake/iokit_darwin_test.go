package awake

import (
	"context"
	"errors"
	"testing"
)

func TestIOKitHoldsThenReleases(t *testing.T) {
	s := &IOKit{}
	if err := s.Hold(context.Background(), "pocketd test"); err != nil {
		t.Fatal(err)
	}
	if err := s.Release(); err != nil {
		t.Fatal(err)
	}
}

func TestIOKitHoldsNothingOnceItsContextIsDone(t *testing.T) {
	s := &IOKit{}
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	if err := s.Hold(ctx, "pocketd test"); !errors.Is(err, context.Canceled) {
		t.Fatalf("Hold = %v, want the context's error", err)
	}
	if s.held {
		t.Fatal("a cancelled Hold took an assertion")
	}
}
