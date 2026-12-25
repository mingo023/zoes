use crate::diff::{Kind, Line, parse};

/// One file of a patch over several.
#[derive(Clone, Debug, PartialEq)]
pub struct FilePatch {
    pub path: String,
    pub added: usize,
    pub removed: usize,
    /// Empty for a file whose content isn't shown: binary, renamed or only its mode changed.
    pub lines: Vec<Line>,
}

/// The files of a `git diff` over several, in its order.
pub fn file_patches(diff: &str) -> Vec<FilePatch> {
    let mut starts: Vec<usize> = diff.match_indices("\ndiff --git ").map(|(i, _)| i + 1).collect();
    if diff.starts_with("diff --git ") {
        starts.insert(0, 0);
    }
    let ends = starts.iter().skip(1).copied().chain([diff.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(&start, end)| {
            let file = &diff[start..end];
            let lines = parse(file);
            let count = |kind: Kind| lines.iter().filter(|l| l.kind == kind).count();
            FilePatch { path: path(file), added: count(Kind::Add), removed: count(Kind::Del), lines }
        })
        .collect()
}

/// A file's path once patched, or the one it had when the patch deletes it.
fn path(file: &str) -> String {
    let after = |prefix: &str| file.lines().take_while(|l| !l.starts_with("@@")).find_map(|l| l.strip_prefix(prefix)).map(str::trim_end);
    let side = |prefix: &str, side: &str| after(prefix).and_then(|p| unquoted(p).strip_prefix(side).map(str::to_string));
    side("+++ ", "b/").or_else(|| after("rename to ").map(unquoted)).or_else(|| side("--- ", "a/")).unwrap_or_else(|| {
        // "a/PATH b/PATH", whose path can hold spaces itself.
        let both = after("diff --git ").unwrap_or_default();
        let new = unquoted(both.get(both.len() / 2 + 1..).unwrap_or_default());
        new.strip_prefix("b/").unwrap_or(&new).to_string()
    })
}

/// A path as git prints it: in quotes with C escapes, its other bytes in octal, when it holds more than plain ASCII.
fn unquoted(path: &str) -> String {
    let Some(quoted) = path.strip_prefix('"').and_then(|p| p.strip_suffix('"')) else { return path.to_string() };
    let mut out = Vec::new();
    let mut bytes = quoted.bytes();
    while let Some(b) = bytes.next() {
        let escaped = if b == b'\\' { bytes.next() } else { None };
        out.push(match escaped {
            None => b,
            Some(b'a') => 7,
            Some(b'b') => 8,
            Some(b't') => b'\t',
            Some(b'n') => b'\n',
            Some(b'v') => 11,
            Some(b'f') => 12,
            Some(b'r') => b'\r',
            Some(high @ b'0'..=b'3') => [high, bytes.next().unwrap_or(b'0'), bytes.next().unwrap_or(b'0')].iter().fold(0, |n, d| n << 3 | (d & 7)),
            Some(other) => other,
        });
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::file_patches;

    const PATCH: &str = "diff --git a/src/a.rs b/src/a.rs\nindex 1..2 100644\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,2 +1,3 @@\n one\n-two\n+2\n+++ b/fake\n\
diff --git a/gone.rs b/gone.rs\ndeleted file mode 100644\n--- a/gone.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-bye\n\
diff --git a/old name.rs b/new name.rs\nsimilarity index 100%\nrename from old name.rs\nrename to new name.rs\n\
diff --git a/my logo.png b/my logo.png\nindex 1..2 100644\nBinary files a/my logo.png and b/my logo.png differ\n";

    #[test]
    fn each_file_keeps_its_own_lines_and_counts() {
        let got: Vec<_> = file_patches(PATCH).into_iter().map(|f| (f.path, f.added, f.removed, f.lines.len())).collect();
        let want = [("src/a.rs", 2, 1, 5), ("gone.rs", 0, 1, 2), ("new name.rs", 0, 0, 0), ("my logo.png", 0, 0, 0)];
        assert_eq!(got, want.map(|(p, a, r, n)| (p.to_string(), a, r, n)));
    }

    #[test]
    fn a_path_git_quotes_reads_as_it_is_on_disk() {
        let patch = r#"diff --git "a/caf\303\251 \"x\".txt" "b/caf\303\251 \"x\".txt"
--- "a/caf\303\251 \"x\".txt"
+++ "b/caf\303\251 \"x\".txt"
@@ -1 +1 @@
-one
+two
diff --git "a/\303\251.png" "b/\303\251.png"
Binary files "a/\303\251.png" and "b/\303\251.png" differ
"#;
        assert_eq!(file_patches(patch).into_iter().map(|f| f.path).collect::<Vec<_>>(), ["café \"x\".txt", "é.png"]);
    }

    #[test]
    fn no_patch_has_no_files() {
        assert!(file_patches("").is_empty());
        assert!(file_patches("could not find pull request diff").is_empty());
    }
}
