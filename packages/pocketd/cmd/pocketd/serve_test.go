package main

import (
	"context"
	"path/filepath"
	"testing"
	"time"

	"pocketd/internal/awake"
	"pocketd/internal/devices"
	"pocketd/internal/statedb/dbtest"
)

func legacyStore(t *testing.T) *devices.Store {
	t.Helper()
	s, err := devices.Open(dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db")), "old-token")
	if err != nil {
		t.Fatal(err)
	}
	return s
}

func TestServeStartsTheGraceAndKeepsTheLegacyDeviceUntilItEnds(t *testing.T) {
	s := legacyStore(t)
	if err := endGrace(s, func(id, _ string) { t.Errorf("closed %s", id) }); err != nil {
		t.Fatal(err)
	}
	if list := s.List(); list[0].GraceEndsAt < time.Now().Add(devices.Grace-time.Minute).UnixMilli() {
		t.Fatalf("%+v", list[0])
	}
	if _, ok := s.Lookup("old-token"); !ok {
		t.Fatal("the old token stopped working in its grace")
	}
}

func TestServeAfterTheGraceForgetsTheLegacyDeviceAndClosesItsSockets(t *testing.T) {
	s := legacyStore(t)
	s.StartGrace(time.Now().Add(-devices.Grace))
	var closed []string
	if err := endGrace(s, func(id, reason string) { closed = append(closed, id+" "+reason) }); err != nil {
		t.Fatal(err)
	}
	if len(closed) != 1 || closed[0] != "legacy revoked" || s.Has(devices.LegacyID) {
		t.Fatalf("closed %v, has legacy %v", closed, s.Has(devices.LegacyID))
	}
}

func TestServeClosesTheLegacySocketsEvenWhenForgettingTheDeviceFailsToSave(t *testing.T) {
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	s, err := devices.Open(db, "old-token")
	if err != nil {
		t.Fatal(err)
	}
	s.StartGrace(time.Now().Add(-devices.Grace))
	db.Close()
	var closed []string
	if err := endGrace(s, func(id, reason string) { closed = append(closed, id+" "+reason) }); err != nil {
		t.Fatal(err)
	}
	if len(closed) != 1 || closed[0] != "legacy revoked" {
		t.Fatalf("closed %v", closed)
	}
	if _, ok := s.Lookup("old-token"); ok {
		t.Fatal("the old token works after its grace")
	}
}

type releaseSleeper struct{ released chan struct{} }

func (s releaseSleeper) Hold(context.Context, string) error { return nil }
func (s releaseSleeper) Release() error {
	close(s.released)
	return nil
}

func TestStoppingTheKeeperReleasesItsHoldBeforeReturning(t *testing.T) {
	s := releaseSleeper{released: make(chan struct{})}
	held := make(chan bool, 1)
	k := &awake.Keeper{S: s, Enabled: func() bool { return true }, Linger: func() time.Duration { return time.Hour },
		After: time.After, OnHeld: func(on bool) { held <- on }}
	kick := make(chan struct{}, 1)
	stop := keep(context.Background(), k, kick, func() bool { return true })
	kick <- struct{}{}
	if !<-held {
		t.Fatal("the keeper didn't hold")
	}

	stop()

	select {
	case <-s.released:
	default:
		t.Fatal("stop returned before the hold was released")
	}
}
