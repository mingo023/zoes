package move

import (
	"strings"
)

// CopiedRefs holds the branches Seed brought, whose commits src has whether or not a remote does.
const CopiedRefs = "refs/zoes/copied"

// Seed puts project on dst in ~/code, from its remote where dst can read it and from src where it can't, with base to
// start from, the commits of branch that only src has, and the files a move copies. It answers with the folder.
func Seed(src *Host, project string, dst *Host, base, branch, id string) (string, error) {
	origin, _ := src.origin(project)
	into := dst.Home + "/code/" + baseName(project)
	if !seeded(dst, into, origin) {
		if base == "" {
			head, err := src.git(project, nil, "symbolic-ref", "-q", "--short", "HEAD")
			if err != nil {
				return "", err
			}
			base = head
		}
		if _, err := CloneProject(src, project, dst, origin, into, base, id, false); err != nil {
			return "", err
		}
	}
	// git moves no branch that is checked out.
	if _, err := dst.git(into, nil, "checkout", "-q", "--detach"); err != nil {
		return "", err
	}
	for _, b := range []string{base, branch} {
		if err := sendBranch(src, project, dst, into, b, id); err != nil {
			return "", err
		}
	}
	if _, err := dst.git(into, nil, "rev-parse", "-q", "--verify", "refs/heads/"+base); err != nil {
		// A clone has only its default branch, and a new worktree starts from a branch of its own. With no base on the
		// remote either, the launch says so.
		_, _ = dst.git(into, nil, "branch", "-q", "--no-track", "--", base, "refs/remotes/origin/"+base)
	}
	if _, err := dst.git(into, nil, "fetch", "-q", ".", "refs/heads/*:"+CopiedRefs+"/*"); err != nil {
		return "", err
	}
	_, err := CopyFiles(src, project, dst, into)
	return into, err
}

// seeded is a clone that finished before; one cut short has no commit to be at.
func seeded(dst *Host, into, origin string) bool {
	has, _ := dst.origin(into)
	if !SameOrigin(has, origin) {
		return false
	}
	_, err := dst.git(into, nil, "rev-parse", "-q", "--verify", "HEAD^{commit}")
	return err == nil
}

// sendBranch brings a branch of project to dst, unless dst has all of it from the remote.
func sendBranch(src *Host, project string, dst *Host, into, branch, id string) error {
	if branch == "" {
		return nil
	}
	ref := "refs/heads/" + branch
	tip, err := src.git(project, nil, "rev-parse", "-q", "--verify", ref+"^{commit}")
	if err != nil {
		// Not a branch here.
		return nil
	}
	if _, err := dst.git(into, nil, "merge-base", "--is-ancestor", tip, "refs/remotes/origin/"+branch); err == nil {
		return nil
	}
	if _, err := dst.git(into, nil, "cat-file", "-e", tip+"^{commit}"); err == nil {
		_, err = dst.git(into, nil, "update-ref", ref, tip)
		return err
	}
	heads, err := dst.git(into, nil, "for-each-ref", "--format=%(objectname)", "refs/heads")
	if err != nil {
		return err
	}
	has := strings.Fields(heads)
	if _, err := dst.git(into, nil, "rev-parse", "-q", "--verify", "refs/remotes/origin/HEAD"); err == nil {
		// src may not have fetched what dst cloned, so what both have is where the branch left origin.
		edge, err := src.git(project, nil, "rev-list", "--boundary", ref, "--not", "--remotes=origin")
		if err != nil {
			return err
		}
		for _, line := range strings.Fields(edge) {
			oid, ok := strings.CutPrefix(line, "-")
			if !ok {
				continue
			}
			if _, err := dst.git(into, nil, "cat-file", "-e", oid+"^{commit}"); err == nil {
				has = append(has, oid)
			}
		}
	}
	dir := src.Shared + "/move"
	if err := src.mkdir(dir); err != nil {
		return err
	}
	file := dir + "/" + id + ".branch.pack"
	defer src.remove(file)
	if _, err := src.git(project, nil, append([]string{"bundle", "create", "-q", file, "--ignore-missing", ref, "--not"}, has...)...); err != nil {
		return err
	}
	data, err := src.read(file)
	if err != nil {
		return err
	}
	sent, err := Send(dst, Pack{Bundle: data}, id)
	if err != nil {
		return err
	}
	defer dst.remove(sent)
	_, err = dst.git(into, nil, "fetch", "-q", sent, "+"+ref+":"+ref)
	return err
}

// GitConfig is a value of project's git config, "" when it has none.
func (h *Host) GitConfig(project, key string) string {
	value, _ := h.run(project, nil, "git", "config", "--get", key)
	return value
}
