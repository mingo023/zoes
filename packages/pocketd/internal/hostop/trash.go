package hostop

import (
	"cmp"
	"errors"
	"fmt"
	"io/fs"
	"net/url"
	"os"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"time"
)

// Trash moves path where the OS's file manager would put it, or into
// fallback where there is no such place, and returns where it went.
func Trash(path, fallback string) (string, error) {
	home, err := os.UserHomeDir()
	switch {
	case err != nil:
		return "", err
	case runtime.GOOS == "darwin":
		return trashInto(path, filepath.Join(home, ".Trash"))
	case runtime.GOOS == "linux":
		return trashXDG(path, cmp.Or(os.Getenv("XDG_DATA_HOME"), filepath.Join(home, ".local", "share")))
	}
	return trashInto(path, fallback)
}

func trashInto(path, dir string) (string, error) {
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return "", err
	}
	for n := 1; ; n++ {
		dst := filepath.Join(dir, numbered(filepath.Base(path), n))
		if _, err := os.Lstat(dst); errors.Is(err, fs.ErrNotExist) {
			return dst, os.Rename(path, dst)
		}
	}
}

// trashXDG follows the freedesktop.org Trash spec: the .trashinfo, made
// exclusively, claims the name before the file moves.
func trashXDG(path, dataHome string) (string, error) {
	trash, err := xdgTrash(path, dataHome)
	if err != nil {
		return "", err
	}
	for _, d := range []string{"files", "info"} {
		if err := os.MkdirAll(filepath.Join(trash, d), 0o700); err != nil {
			return "", err
		}
	}
	for n := 1; ; n++ {
		name := numbered(filepath.Base(path), n)
		info := filepath.Join(trash, "info", name+".trashinfo")
		f, err := os.OpenFile(info, os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0o600)
		if errors.Is(err, fs.ErrExist) {
			continue
		}
		if err != nil {
			return "", err
		}
		dst := filepath.Join(trash, "files", name)
		if _, err := os.Lstat(dst); err == nil {
			f.Close()
			continue
		}
		_, err = fmt.Fprintf(f, "[Trash Info]\nPath=%s\nDeletionDate=%s\n", (&url.URL{Path: path}).EscapedPath(), time.Now().Format("2006-01-02T15:04:05"))
		if cerr := f.Close(); err == nil {
			err = cerr
		}
		if err == nil {
			err = os.Rename(path, dst)
		}
		if err != nil {
			os.Remove(info)
			return "", err
		}
		return dst, nil
	}
}

// xdgTrash is the home trash, or for a file on another filesystem, which a
// rename can't cross, the trash at the top of that filesystem.
func xdgTrash(path, dataHome string) (string, error) {
	home := filepath.Join(dataHome, "Trash")
	if err := os.MkdirAll(home, 0o700); err != nil {
		return "", err
	}
	if same, err := sameDevice(path, home); same || err != nil {
		return home, err
	}
	top, err := filepath.EvalSymlinks(filepath.Dir(path))
	if err != nil {
		return "", err
	}
	for top != filepath.Dir(top) {
		if same, err := sameDevice(top, filepath.Dir(top)); !same || err != nil {
			break
		}
		top = filepath.Dir(top)
	}
	return topdirTrash(top), nil
}

// topdirTrash is $top/.Trash/$uid when $top/.Trash is a sticky folder, not
// a link, where that can be made, else $top/.Trash-$uid.
func topdirTrash(top string) string {
	uid := strconv.Itoa(os.Getuid())
	shared := filepath.Join(top, ".Trash")
	if fi, err := os.Lstat(shared); err == nil && fi.IsDir() && fi.Mode()&fs.ModeSticky != 0 {
		own := filepath.Join(shared, uid)
		if err := os.Mkdir(own, 0o700); err == nil || errors.Is(err, fs.ErrExist) {
			return own
		}
	}
	return filepath.Join(top, ".Trash-"+uid)
}

// numbered is name for n 1, else "a 2.txt" style.
func numbered(name string, n int) string {
	if n == 1 {
		return name
	}
	ext := filepath.Ext(name)
	if ext == name {
		ext = ""
	}
	return fmt.Sprintf("%s %d%s", strings.TrimSuffix(name, ext), n, ext)
}
