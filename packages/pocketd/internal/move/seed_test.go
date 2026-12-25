package move

import (
	"crypto/rand"
	"testing"

	"pocketd/internal/ops"
)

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

func TestSeedingAMachineThatClonedNewerCommitsSendsOnlyTheUnpushedOnes(t *testing.T) {
	src, from, dst, into := repos(t)
	git(t, from, "checkout", "-q", "main")
	big := make([]byte, 1<<20)
	rand.Read(big)
	write(t, from+"/big.bin", string(big))
	git(t, from, "add", ".")
	git(t, from, "commit", "-qm", "big")
	git(t, from, "push", "-q")
	git(t, from, "checkout", "-qb", "late")
	write(t, from+"/a.txt", "late\n")
	git(t, from, "commit", "-qam", "late")
	git(t, into, "pull", "-q")
	write(t, into+"/b.txt", "theirs\n")
	git(t, into, "add", ".")
	git(t, into, "commit", "-qm", "theirs")
	git(t, into, "push", "-q")
	sent, call := 0, dst.Call
	dst.Call = func(m ops.Msg) (ops.Msg, error) {
		sent += len(m.Data)
		return call(m)
	}
	if _, err := Seed(src, from, dst, "main", "late", "s1"); err != nil || git(t, into, "rev-parse", "refs/heads/late") != git(t, from, "rev-parse", "late") {
		t.Fatalf("seeded: %v", err)
	}
	if sent == 0 || sent > 1<<16 {
		t.Fatalf("sent %d bytes", sent)
	}
}
