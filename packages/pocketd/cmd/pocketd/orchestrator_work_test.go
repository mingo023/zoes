package main

import (
	"testing"
	"testing/synctest"
)

func TestABusySessionsWorkIsShownOnceASecond(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		shown := make(chan string, 10)
		hear := workShown(func(session string) { shown <- session })
		for range 5 {
			hear("a")
		}
		if got := <-shown; got != "a" || len(shown) != 0 {
			t.Fatalf("%q, then %d more", got, len(shown))
		}
		hear("a")
		if got := <-shown; got != "a" {
			t.Fatalf("the work after it: %q", got)
		}
	})
}
