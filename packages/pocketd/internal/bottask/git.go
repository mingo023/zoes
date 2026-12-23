package bottask

import (
	"cmp"
	"errors"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"

	"pocketd/internal/gitcmd"
	"pocketd/internal/gitview"
	"pocketd/internal/proto"
)

func gitText(dir string, args ...string) (string, error) {
	out, err := gitcmd.Command(append([]string{"-C", dir}, args...)...).Output()
	return strings.TrimSpace(string(out)), err
}

func checkedOut(tree string) string {
	if fi, err := os.Stat(tree); tree == "" || err != nil || !fi.IsDir() {
		return ""
	}
	name, _ := gitText(tree, "symbolic-ref", "-q", "--short", "HEAD")
	return name
}

func startOf(tree, branch string) string {
	log, _ := gitText(tree, "reflog", "show", "--format=%H", "refs/heads/"+branch, "--")
	lines := strings.Fields(log)
	if len(lines) == 0 {
		head, _ := gitText(tree, "rev-parse", "HEAD")
		return head
	}
	return lines[len(lines)-1]
}

type place struct{ dir, head, source string }

func placeOf(b Branch) (place, bool) {
	if checkedOut(b.Tree) == b.Name && b.Name != "" {
		if head, err := gitText(b.Tree, "rev-parse", "HEAD"); err == nil {
			return place{b.Tree, head, proto.WorkFromTree}, true
		}
	}
	if b.Project == "" || b.Name == "" {
		return place{}, false
	}
	for _, ref := range []string{"refs/heads/", "refs/remotes/origin/"} {
		if head, err := gitText(b.Project, "rev-parse", "--verify", "-q", ref+b.Name+"^{commit}"); err == nil {
			return place{b.Project, head, proto.WorkFromBranch}, true
		}
	}
	return place{}, false
}

func ancestor(dir, a, b string) bool {
	_, err := gitText(dir, "merge-base", "--is-ancestor", a, b)
	return err == nil
}

func mainline(dir string) string {
	if ref, err := gitText(dir, "symbolic-ref", "-q", "refs/remotes/origin/HEAD"); err == nil {
		return ref
	}
	for _, ref := range []string{"refs/remotes/origin/main", "refs/remotes/origin/master", "refs/heads/main", "refs/heads/master"} {
		if _, err := gitText(dir, "rev-parse", "--verify", "-q", ref); err == nil {
			return ref
		}
	}
	return ""
}

// A branch that took in newer mainline commits, by a rebase or a merge, forked there: those commits are none of its
// own.
func forkOf(p place, base string) string {
	fork, err := gitText(p.dir, "merge-base", base, p.head)
	if err != nil {
		fork = base
	}
	if main := mainline(p.dir); main != "" {
		if at, err := gitText(p.dir, "merge-base", main, p.head); err == nil && at != p.head && ancestor(p.dir, fork, at) {
			return at
		}
	}
	return fork
}

func span(p place, b Branch, scope string) (from string, rewritten bool) {
	if scope == proto.WorkScopeRound && b.Returned != "" {
		if ancestor(p.dir, b.Returned, p.head) {
			return b.Returned, false
		}
		rewritten = true
	}
	return forkOf(p, b.Base), rewritten
}

func readBranch(g *gitview.Service, p place, b Branch, scope string) (proto.WorkBranch, bool, error) {
	from, rewritten := span(p, b, scope)
	w := proto.WorkBranch{ID: b.ID, Branch: b.Name, Base: from, Head: p.head, Source: p.source}
	c, err := g.Compare(p.dir, from+".."+p.head, 0, proto.MaxWorkChangedFiles)
	if err != nil {
		return w, rewritten, err
	}
	w.More = c.NextCursor != nil
	for _, f := range c.Files {
		n := proto.WorkFileChange{Path: f.Path, Status: f.Status}
		if f.Added != nil {
			n.Added, n.Removed = *f.Added, *f.Removed
		}
		w.Files = append(w.Files, n)
	}
	log, err := gitText(p.dir, "log", "--format=%H%x00%P%x00%aN%x00%ct%x00%s", "-n", strconv.Itoa(maxCommits), from+".."+p.head, "--")
	if err != nil {
		return w, rewritten, err
	}
	for l := range strings.SplitSeq(log, "\n") {
		if f := strings.SplitN(l, "\x00", 5); len(f) == 5 {
			at, _ := strconv.ParseInt(f[3], 10, 64)
			w.Commits = append(w.Commits, proto.LogCommit{Sha: f[0], Parents: strings.Fields(f[1]), Author: f[2], At: at, Subject: f[4]})
		}
	}
	if p.source == proto.WorkFromTree {
		st, err := g.Status(p.dir, 0, proto.MaxWorkChangedFiles)
		if err != nil {
			return w, rewritten, err
		}
		for _, f := range st.Files {
			w.Uncommitted = append(w.Uncommitted, proto.WorkDirtyFile{Path: f.Path, Status: f.Status})
		}
	}
	return w, rewritten, nil
}

const maxCommits = 500

func readDiff(g *gitview.Service, p place, b Branch, scope, path string, uncommitted bool) (proto.GitDiff, error) {
	if uncommitted {
		return g.Diff(p.dir, path, proto.DiffAt{Kind: "working"}, gitview.DiffOptions{})
	}
	from, _ := span(p, b, scope)
	return g.Diff(p.dir, path, proto.DiffAt{Kind: "base", Rev: from + ".." + p.head}, gitview.DiffOptions{})
}

func changed(b Branch) bool {
	p, ok := placeOf(b)
	if !ok {
		return false
	}
	if p.head != forkOf(p, b.Base) {
		return true
	}
	if p.source != proto.WorkFromTree {
		return false
	}
	dirty, err := gitText(p.dir, "status", "--porcelain")
	return err == nil && dirty != ""
}

func unmerged(b Branch) int {
	p, ok := placeOf(b)
	if !ok {
		return 0
	}
	n, _ := gitText(p.dir, "rev-list", "--count", p.head, "^"+cmp.Or(mainline(p.dir), b.Base))
	count, _ := strconv.Atoi(n)
	return count
}

// Another local branch may hold them, as a second opinion's does, but the task finds its work by this one.
func (s *Tasks) NeedsBranch(project, name string) bool {
	var recorded bool
	if err := s.store.DB().QueryRow(`SELECT EXISTS (SELECT 1 FROM bot_task_branches WHERE project = ? AND branch = ?)`, project, name).Scan(&recorded); err == nil && !recorded {
		return false
	}
	args := []string{"rev-list", "--count", "refs/heads/" + name, "--not", "--remotes"}
	if main := mainline(project); main != "" {
		args = append(args, main)
	}
	n, err := gitText(project, args...)
	return err != nil || n != "0"
}

// Unix ms.
func lastCommit(b Branch) int64 {
	p, ok := placeOf(b)
	if !ok || p.head == b.Base {
		return 0
	}
	at, _ := gitText(p.dir, "show", "-s", "--format=%ct", p.head)
	s, _ := strconv.ParseInt(at, 10, 64)
	return s * 1000
}

var errBranchGone = errors.New("the branch is gone")

// elsewhere is the folder of another worktree that has the branch, where none may start.
func resumeAt(b Branch) (tree, branch, elsewhere string, err error) {
	if b.Name != "" && checkedOut(b.Tree) == b.Name {
		return b.Tree, "", "", nil
	}
	if _, ok := placeOf(b); !ok {
		return "", "", "", errBranchGone
	}
	list, _ := gitText(b.Project, "worktree", "list", "--porcelain")
	for block := range strings.SplitSeq(list, "\n\n") {
		lines := strings.Split(block, "\n")
		at, _ := strings.CutPrefix(lines[0], "worktree ")
		if slices.Contains(lines, "branch refs/heads/"+b.Name) {
			if _, err := os.Stat(at); err == nil {
				return "", "", filepath.FromSlash(at), nil
			}
		}
	}
	return "", b.Name, "", nil
}
