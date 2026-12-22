package bottask

import (
	"os"
	"os/exec"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"testing"

	"pocketd/internal/gitview"
	"pocketd/internal/proto"
)

func git(t *testing.T, dir string, args ...string) string {
	t.Helper()
	c := exec.Command("git", append([]string{"-C", dir, "-c", "user.name=Mira", "-c", "user.email=mira@example.test", "-c", "commit.gpgsign=false"}, args...)...)
	out, err := c.CombinedOutput()
	if err != nil {
		t.Fatalf("git %v: %v\n%s", args, err, out)
	}
	return strings.TrimSpace(string(out))
}

func write(t *testing.T, dir, name, text string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(filepath.Join(dir, name)), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, name), []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
}

func commit(t *testing.T, dir, name, text, subject string) string {
	t.Helper()
	write(t, dir, name, text)
	git(t, dir, "add", "-A")
	git(t, dir, "commit", "-m", subject)
	return git(t, dir, "rev-parse", "HEAD")
}

// worked is a project whose main checkout went on after a worker's branch "fix/cart" left it, and that worker's tree.
func worked(t *testing.T) (project, tree, base, head string) {
	t.Helper()
	root := t.TempDir()
	project, tree = filepath.Join(root, "store"), filepath.Join(root, "fix-cart")
	if err := os.Mkdir(project, 0o700); err != nil {
		t.Fatal(err)
	}
	git(t, project, "init", "-b", "main")
	base = commit(t, project, "src/cart.ts", "one\ntwo\nthree\n", "Start")
	git(t, project, "worktree", "add", "-b", "fix/cart", tree)
	head = commit(t, tree, "src/cart.ts", "one\nTWO\nthree\nfour\n", "Keep the cart")
	commit(t, project, "README.md", "Store\n", "Say what it is")
	return project, tree, base, head
}

func TestABranchReadsTheSameWithAndWithoutItsWorktree(t *testing.T) {
	project, tree, base, head := worked(t)
	b := Branch{ID: "bb_1", Project: project, Tree: tree, Name: "fix/cart", Base: startOf(tree, "fix/cart")}
	if b.Base != base {
		t.Fatalf("started at %s, want %s", b.Base, base)
	}
	g := gitview.New(nil)
	read := func(source string) (proto.WorkBranch, proto.GitDiff) {
		t.Helper()
		p, ok := placeOf(b)
		if !ok || p.source != source {
			t.Fatalf("place = %+v, %v; want %s", p, ok, source)
		}
		w, _, err := readBranch(g, p, b, "all")
		if err != nil {
			t.Fatal(err)
		}
		d, err := readDiff(g, p, b, "all", "src/cart.ts", false)
		if err != nil {
			t.Fatal(err)
		}
		return w, d
	}
	withTree, treeDiff := read(proto.WorkFromTree)
	git(t, project, "worktree", "remove", "--force", tree)
	alone, aloneDiff := read(proto.WorkFromBranch)

	want := []proto.WorkFileChange{{Path: "src/cart.ts", Status: "M", Added: 2, Removed: 1}}
	for _, w := range []proto.WorkBranch{withTree, alone} {
		if !slices.Equal(w.Files, want) || w.Head != head || w.Base != base || len(w.Commits) != 1 || w.Commits[0].Subject != "Keep the cart" {
			t.Errorf("read %+v", w)
		}
	}
	if treeDiff.Added != 2 || treeDiff.Removed != 1 || !reflect.DeepEqual(treeDiff.Lines, aloneDiff.Lines) {
		t.Errorf("diffs differ: %+v and %+v", treeDiff, aloneDiff)
	}
}

func TestSinceTheSendBackShowsOnlyLaterCommitsUntilHistoryIsRewritten(t *testing.T) {
	_, tree, base, head := worked(t)
	g := gitview.New(nil)
	b := Branch{Tree: tree, Name: "fix/cart", Base: base, Returned: head}
	commit(t, tree, "src/coupon.ts", "keep\n", "Keep the coupon")
	files := func() (names []string, rewritten bool) {
		p, _ := placeOf(b)
		w, rewritten, err := readBranch(g, p, b, proto.WorkScopeRound)
		if err != nil {
			t.Fatal(err)
		}
		for _, f := range w.Files {
			names = append(names, f.Path)
		}
		return names, rewritten
	}
	if names, rewritten := files(); rewritten || !slices.Equal(names, []string{"src/coupon.ts"}) {
		t.Fatalf("since the send back: %v, %v", names, rewritten)
	}
	git(t, tree, "rebase", "main")
	if names, rewritten := files(); !rewritten || !slices.Equal(names, []string{"src/cart.ts", "src/coupon.ts"}) {
		t.Fatalf("after a rebase: %v, %v; want both of its own files and none of main's", names, rewritten)
	}
}

func TestANewWorkerGoesOnWhereTheBranchIsAndNeverInAnotherFolder(t *testing.T) {
	project, tree, base, _ := worked(t)
	b := Branch{Project: project, Tree: tree, Name: "fix/cart", Base: base}
	if at, _, _, err := resumeAt(b); at != tree || err != nil {
		t.Fatalf("with its worktree: %q, %v", at, err)
	}
	git(t, project, "worktree", "remove", "--force", tree)
	if at, branch, _, err := resumeAt(b); at != "" || branch != "fix/cart" || err != nil {
		t.Fatalf("without it: %q %q, %v", at, branch, err)
	}
	git(t, project, "checkout", "-q", "fix/cart")
	if at, branch, elsewhere, _ := resumeAt(b); at != "" || branch != "" || elsewhere != project {
		t.Fatalf("checked out in the project folder: %q %q %q", at, branch, elsewhere)
	}
	git(t, project, "checkout", "-q", "main")
	git(t, project, "branch", "-D", "fix/cart")
	if _, _, _, err := resumeAt(b); err == nil {
		t.Fatal("a branch that is gone has nowhere to go on")
	}
}
