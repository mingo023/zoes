package main

import (
	"errors"
	"strings"
	"testing"
)

func TestGitCredentialGetAnswersWithTheReposAppToken(t *testing.T) {
	var asked []string
	token := func(repo string) (string, error) {
		asked = append(asked, repo)
		return "ghs_abc", nil
	}
	var out strings.Builder
	in := "protocol=https\nhost=github.com\npath=o/r.git\n\n"
	if err := credential("get", strings.NewReader(in), &out, token); err != nil {
		t.Fatal(err)
	}
	if out.String() != "username=x-access-token\npassword=ghs_abc\n" {
		t.Errorf("out = %q", out.String())
	}
	if len(asked) != 1 || asked[0] != "o/r" {
		t.Errorf("asked = %q", asked)
	}
}

func TestGitCredentialIgnoresStoreEraseAndOtherHosts(t *testing.T) {
	token := func(string) (string, error) { return "ghs_abc", nil }
	for _, c := range []struct{ action, in string }{
		{"store", "protocol=https\nhost=github.com\npath=o/r.git\nusername=x-access-token\npassword=ghs_abc\n"},
		{"erase", "protocol=https\nhost=github.com\npath=o/r.git\n"},
		{"get", "protocol=https\nhost=gitlab.com\npath=o/r.git\n"},
		{"get", "protocol=http\nhost=github.com\npath=o/r.git\n"},
		{"get", "protocol=https\nhost=github.com\n"},
	} {
		var out strings.Builder
		if err := credential(c.action, strings.NewReader(c.in), &out, token); err != nil || out.Len() != 0 {
			t.Errorf("%s %q: out = %q, %v", c.action, c.in, out.String(), err)
		}
	}
}

func TestGitCredentialPrintsNothingWhenPocketdHasNoToken(t *testing.T) {
	var out strings.Builder
	in := "protocol=https\nhost=github.com\npath=o/r.git\n"
	err := credential("get", strings.NewReader(in), &out, func(string) (string, error) { return "", errors.New("not installed") })
	if err != nil || out.Len() != 0 {
		t.Errorf("out = %q, %v", out.String(), err)
	}
}
