package mcp

import (
	"go/ast"
	"go/parser"
	"go/token"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"testing"
)

// Codes a refusal carries, which the rules quote.
var notTools = []string{"bot_paused", "chain_too_deep", "self_handoff", "unknown_bot"}

func TestEveryToolAPromptOrARuleNamesExists(t *testing.T) {
	tools := map[string]bool{}
	for _, tool := range allTools() {
		tools[tool.Name] = true
	}
	name := regexp.MustCompile(`\b[a-z]+(_[a-z]+)+\b`)
	check := func(where, text string) int {
		names := name.FindAllString(text, -1)
		for _, n := range names {
			if !tools[n] && !slices.Contains(notTools, n) {
				t.Errorf("%s names %s, which is no tool", where, n)
			}
		}
		return len(names)
	}
	rules, err := filepath.Glob("../bots/rules/*.md")
	if err != nil || len(rules) == 0 {
		t.Fatal(rules, err)
	}
	found := 0
	for _, path := range rules {
		text, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		found += check(path, string(text))
	}
	if found == 0 {
		t.Error("the rules name no tool")
	}
	for path, only := range map[string][]string{"../automation/results.go": nil, "../bots/guard.go": nil, "../bots/preamble.go": nil, "../bottask/words.go": nil,
		"../orch/decide.go": {"WakeText", "botNoThreads"}, "../tidyup/tidyup.go": nil} {
		file, err := parser.ParseFile(token.NewFileSet(), path, nil, 0)
		if err != nil {
			t.Fatal(err)
		}
		found := 0
		ast.Inspect(file, func(n ast.Node) bool {
			if f, ok := n.(*ast.FuncDecl); ok && only != nil && !slices.Contains(only, f.Name.Name) {
				return false
			}
			if v, ok := n.(*ast.ValueSpec); ok && only != nil && !slices.Contains(only, v.Names[0].Name) {
				return false
			}
			lit, ok := n.(*ast.BasicLit)
			if !ok || lit.Kind != token.STRING {
				return true
			}
			if text, _ := strconv.Unquote(lit.Value); strings.Contains(text, " ") {
				found += check(path, text)
			}
			return true
		})
		if found == 0 {
			t.Errorf("%s names no tool", path)
		}
	}
}
