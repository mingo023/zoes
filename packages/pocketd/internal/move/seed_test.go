package move

import "testing"

func TestSeedingAMachineBringsTheBaseTheUnpushedBranchAndTheSecretsOnce(t *testing.T) {
	src, from, _, _ := repos(t)
	dst := testHost(t, t.TempDir())
	git(t, from, "config", "user.email", "ada@example.com")
	write(t, from+"/.env", "KEY=1")
	tree, err := Seed(src, from, dst, "main", "feat", "s1")
	if err != nil {
		t.Fatal(err)
	}
	if tree != dst.Home+"/code/app" || git(t, tree, "rev-parse", "refs/heads/feat") != git(t, from, "rev-parse", "feat") {
		t.Fatalf("seeded %s without the branch", tree)
	}
	if git(t, tree, "rev-parse", "HEAD") != git(t, from, "rev-parse", "main") {
		t.Fatal("not at the base")
	}
	if !exists(dst, tree+"/.env") {
		t.Fatal(".env stayed behind")
	}
	if again, err := Seed(src, from, dst, "main", "feat", "s1"); err != nil || again != tree {
		t.Fatalf("again: %s, %v", again, err)
	}
	if src.GitConfig(from, "user.email") != "ada@example.com" || src.GitConfig(from, "zoes.none") != "" {
		t.Fatal("wrong git config")
	}
}
