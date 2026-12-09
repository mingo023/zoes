package awake

import (
	"context"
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
