package main

import (
	"errors"
	"flag"
	"io"
	"testing"
)

func parseBotsGitHubAppArgs(args ...string) (botsGitHubApp, error) {
	flags := flag.NewFlagSet("t", flag.ContinueOnError)
	flags.SetOutput(io.Discard)
	return parseBotsGitHubApp(flags, args)
}

func TestSettingTheBotsAppTakesItsIdAndKey(t *testing.T) {
	r, err := parseBotsGitHubAppArgs("--app-id", "123456", "--key", "/tmp/app.pem")
	if want := (botsGitHubApp{id: "123456", key: "/tmp/app.pem"}); err != nil || r != want {
		t.Fatalf("r = %+v, err = %v", r, err)
	}
}

func TestClearingTheBotsAppTakesNothingElse(t *testing.T) {
	r, err := parseBotsGitHubAppArgs("--clear")
	if want := (botsGitHubApp{clear: true}); err != nil || r != want {
		t.Fatalf("r = %+v, err = %v", r, err)
	}
}

func TestTheBotsAppNeedsANumericIdAndAKeyOrClearAlone(t *testing.T) {
	for _, args := range [][]string{
		{},
		{"--app-id", "123456"},
		{"--key", "/tmp/app.pem"},
		{"--app-id", "my-app", "--key", "/tmp/app.pem"},
		{"--clear", "--app-id", "123456"},
		{"--app-id", "123456", "--key", "/tmp/app.pem", "extra"},
	} {
		if _, err := parseBotsGitHubAppArgs(args...); !errors.Is(err, errUsage) {
			t.Errorf("%v: err = %v", args, err)
		}
	}
}
