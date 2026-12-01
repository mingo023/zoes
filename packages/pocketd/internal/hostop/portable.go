package hostop

import (
	"io/fs"
	"os"
	"path/filepath"
	"runtime"
	"strings"
)

// Getenv is the value in env of each of names that is set there. Windows
// names match whatever their case.
func Getenv(env []string, names []string) map[string]string {
	values := map[string]string{}
	for _, kv := range env {
		k, v, ok := strings.Cut(kv, "=")
		if !ok {
			continue
		}
		for _, n := range names {
			if k == n || runtime.GOOS == "windows" && strings.EqualFold(k, n) {
				values[n] = v
			}
		}
	}
	return values
}

// Realpath is path with every link resolved, in / form.
func Realpath(path string) (string, error) {
	real, err := filepath.EvalSymlinks(path)
	if err != nil {
		return "", err
	}
	return filepath.ToSlash(real), nil
}

// Find is the first file under roots whose name matches the glob name, at most
// maxDepth folders down (any depth when 0), following links. A root that
// isn't there is skipped, and "" is none found. The path is its root as given
// with the rest joined by /, so the caller can take the root off it.
func Find(roots []string, name string, maxDepth int) (string, error) {
	if _, err := filepath.Match(name, ""); err != nil {
		return "", err
	}
	seen := map[string]bool{}
	for _, root := range roots {
		if found := find(root, name, maxDepth, 1, seen); found != "" {
			return found, nil
		}
	}
	return "", nil
}

// find looks in dir, depth folders below its root; seen holds the real paths
// already searched, so a link back up doesn't loop.
func find(dir, name string, maxDepth, depth int, seen map[string]bool) string {
	real, err := filepath.EvalSymlinks(dir)
	if err != nil || seen[real] {
		return ""
	}
	seen[real] = true
	des, err := os.ReadDir(dir)
	if err != nil {
		return ""
	}
	var dirs []string
	for _, de := range des {
		path := dir + "/" + de.Name()
		isDir := de.IsDir()
		if de.Type()&fs.ModeSymlink != 0 {
			info, err := os.Stat(path)
			if err != nil {
				continue
			}
			isDir = info.IsDir()
		}
		if isDir {
			dirs = append(dirs, path)
		} else if ok, _ := filepath.Match(name, de.Name()); ok {
			return path
		}
	}
	if maxDepth > 0 && depth >= maxDepth {
		return ""
	}
	for _, d := range dirs {
		if found := find(d, name, maxDepth, depth+1, seen); found != "" {
			return found
		}
	}
	return ""
}
