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

func TestSeedingBringsABaseThatIsNotTheRemotesDefaultAndItsUnpushedCommits(t *testing.T) {
	src, from, dst, into := repos(t)
	git(t, from, "checkout", "-q", "main")
	git(t, from, "branch", "develop", "feat")
	git(t, from, "push", "-q", "origin", "develop")
	at := func(tree, ref string) string { return git(t, tree, "rev-parse", ref) }
	if _, err := Seed(src, from, dst, "develop", "", "s1"); err != nil || at(into, "refs/heads/develop") != at(from, "develop") {
		t.Fatalf("pushed base: %v", err)
	}
	write(t, from+"/a.txt", "three\n")
	git(t, from, "commit", "-qam", "three")
	if _, err := Seed(src, from, dst, "main", "", "s1"); err != nil || at(into, "refs/heads/main") != at(from, "main") {
		t.Fatalf("base with an unpushed commit: %v", err)
	}
	git(t, from, "branch", "-qD", "develop")
	git(t, into, "branch", "-qD", "develop")
	git(t, into, "fetch", "-q")
	if _, err := Seed(src, from, dst, "develop", "", "s1"); err != nil || at(into, "refs/heads/develop") != at(from, "origin/develop") {
		t.Fatalf("base only the remote has: %v", err)
	}
}

func TestSeedingAMachineWhoseNewRepositoriesStartOnTheBase(t *testing.T) {
	src, from, _, _ := repos(t)
	git(t, from, "remote", "remove", "origin")
	dst := testHost(t, t.TempDir())
	write(t, dst.Home+"/.gitconfig", "[init]\n\tdefaultBranch = main\n")
	tree, err := Seed(src, from, dst, "main", "", "s1")
	if err != nil || git(t, tree, "rev-parse", "HEAD") != git(t, from, "rev-parse", "main") {
		t.Fatalf("seeded %s: %v", tree, err)
	}
}

func TestSeedingSendsABranchOnlyAForkHas(t *testing.T) {
	src, from, dst, into := repos(t)
	fork := t.TempDir()
	git(t, fork, "init", "--bare", "-q")
	git(t, from, "remote", "add", "fork", fork)
	git(t, from, "push", "-q", "fork", "feat")
	if _, err := Seed(src, from, dst, "main", "feat", "s1"); err != nil || git(t, into, "rev-parse", "refs/heads/feat") != git(t, from, "rev-parse", "feat") {
		t.Fatalf("pushed to a fork: %v", err)
	}
	git(t, into, "branch", "-qD", "feat")
	write(t, from+"/a.txt", "three\n")
	git(t, from, "commit", "-qam", "three")
	if _, err := Seed(src, from, dst, "main", "feat", "s1"); err != nil || git(t, into, "rev-parse", "refs/heads/feat") != git(t, from, "rev-parse", "feat") {
		t.Fatalf("with a commit on top: %v", err)
	}
}
