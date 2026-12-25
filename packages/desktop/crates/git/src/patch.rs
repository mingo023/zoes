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
    let head = || file.lines().take_while(|l| !l.starts_with("@@"));
    let after = |prefix: &str| head().find_map(|l| l.strip_prefix(prefix)).map(|p| p.trim_end().trim_matches('"'));
    let named = after("+++ ").and_then(|p| p.strip_prefix("b/")).or_else(|| after("rename to ")).or_else(|| after("--- ").and_then(|p| p.strip_prefix("a/")));
    named.map_or_else(
        || {
            // "a/PATH b/PATH", whose path can hold spaces itself.
            let both = after("diff --git ").unwrap_or_default();
            both.get(both.len() / 2 + 1..).map(|b| b.trim_start_matches("b/")).unwrap_or_default().to_string()
        },
        str::to_string,
    )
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
    fn no_patch_has_no_files() {
        assert!(file_patches("").is_empty());
        assert!(file_patches("could not find pull request diff").is_empty());
    }
}
