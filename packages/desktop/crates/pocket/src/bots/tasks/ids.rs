//! The names a capture finds the parts of a task by. Each is made of what a part is, never of where it stands or what it
//! says, so it holds through a new order, another theme and another width.

use super::blocks::{Block, Section};
use agents::bots::work::{Part, WorkCache, WorkNote, WorkRow};
use gpui_kit::*;

/// `text` as part of an id a capture finds things by.
pub(crate) fn segment(text: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    text.bytes().map(|b| if plain(b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub(crate) fn host_id(host: &str) -> String {
    if host.is_empty() { "local".into() } else { segment(host) }
}

/// A state as a capture names it.
pub(crate) fn state_id(state: &str) -> &str {
    match state {
        "needs" => "needs-you",
        "review" => "to-review",
        other => other,
    }
}

pub(super) fn task(what: &str, row: &WorkRow) -> SharedString {
    format!("{what}-{}-{}-{}", host_id(&row.host), row.bot_id, row.task_id).into()
}

pub(super) fn note(n: &WorkNote) -> String {
    format!("task-note-{}-{}-{}-{}", segment(&n.branch_id), segment(&n.path), n.side, n.line)
}

/// A line of a diff by the commit, the side and the number it has there.
pub(super) fn line(head: &str, l: &git::Line, i: usize) -> SharedString {
    match (l.kind, l.old, l.new) {
        (git::Kind::Del, Some(n), _) => format!("diff-{head}-old-{n}"),
        (git::Kind::Hunk, ..) | (_, _, None) => format!("diff-{head}-hunk-{i}"),
        (_, _, Some(n)) => format!("diff-{head}-new-{n}"),
    }
    .into()
}

fn part(s: Section) -> &'static str {
    match s {
        Section::Changes => "changes",
        Section::Checks => "checks",
        Section::Proof => "proof",
        Section::Decisions => "decisions",
        Section::Findings => "opinion",
        Section::Runs => "runs",
        Section::Activity => "activity",
        Section::Comments => "comments",
    }
}

/// The names a block stands under, outermost first: the part of the page it is in, then the record it shows.
pub(super) fn scopes(t: &WorkCache, block: &Block) -> Vec<String> {
    let Some(page) = &t.page else { return Vec::new() };
    let row = &page.row;
    let handin = || page.handin.as_ref().map(|h| format!("task-handin-{}", h.id));
    let branches = t.changes.iter().flat_map(|c| &c.branches).collect::<Vec<_>>();
    let on = |b: usize| branches.get(b).map(|b| format!("task-branch-{}", segment(&b.id)));
    let file = |path: &str, loose: bool| Some(format!("task-file-{}-{}", if loose { "uncommitted" } else { "committed" }, segment(path)));
    let (part, of): (&str, Vec<Option<String>>) = match block {
        Block::Copy => ("copy", vec![]),
        Block::Title => ("title", vec![]),
        Block::Byline => ("request", vec![Some(format!("task-state-{}", state_id(&row.state)))]),
        Block::Request => ("request", vec![Some("task-request-body".into())]),
        Block::PastRound(n) => ("round", vec![Some(format!("task-history-{n}"))]),
        Block::NoRound(_) => ("round", vec![]),
        Block::Queue => ("queue", vec![]),
        Block::Ask(i) => {
            let ask = page.asks.get(*i);
            let kind = if ask.is_some_and(|a| a.kind == "permission") { "permission" } else { "question" };
            (kind, vec![ask.map(|a| format!("task-ask-{}", a.request_id))])
        }
        Block::Trouble => ("recovery", vec![Some(format!("task-reason-{}", row.reason))]),
        Block::Live => ("step", vec![]),
        Block::Feedback(..) | Block::FeedbackResent | Block::FeedbackWait | Block::FeedbackFailed => ("feedback", vec![]),
        Block::FeedbackNote(i, _) => ("feedback", vec![t.comments.get(*i).map(|c| format!("task-feedback-{}-notes", c.id))]),
        Block::Unsent | Block::UnsentNote(_) => ("unsent", vec![]),
        Block::Decided => ("decision", vec![]),
        Block::LastHandin | Block::Outcome => ("summary", vec![handin()]),
        Block::Section(s) => (part(*s), vec![]),
        Block::ChangesNote(_) | Block::More => ("changes", vec![]),
        Block::Failed(p) => match p {
            Part::Page => ("page", vec![]),
            Part::Activity => ("activity", vec![]),
            Part::Comments => ("comments", vec![]),
            _ => ("changes", vec![]),
        },
        Block::Branch(b) | Block::Uncommitted(b) => ("changes", vec![on(*b)]),
        Block::Commit(b, i) => ("changes", vec![on(*b), branches.get(*b).and_then(|b| b.commits.get(*i)).map(|c| format!("task-commit-{}", c.sha))]),
        Block::PrRun(b, i) => {
            let pr = branches.get(*b).and_then(|b| b.pr.as_ref());
            let run = pr.and_then(|p| p.runs.get(*i)).map(|r| format!("task-pr-check-{}", segment(&r.name)));
            ("changes", vec![on(*b), pr.map(|p| format!("task-pr-{}", p.number)), run])
        }
        Block::File(b, i) => ("changes", vec![on(*b), branches.get(*b).and_then(|b| b.files.get(*i)).and_then(|f| file(&f.path, false))]),
        Block::Loose(b, i) => ("changes", vec![on(*b), branches.get(*b).and_then(|b| b.uncommitted.get(*i)).and_then(|f| file(&f.path, true))]),
        Block::Diff(k) => ("changes", vec![Some(format!("task-branch-{}", segment(&k.branch))), file(&k.path, k.uncommitted), Some("task-diff-body".into())]),
        Block::Check(i, _) => {
            let check = page.handin.as_ref().and_then(|h| h.checks.get(*i));
            let name = check.map(|c| if c.criterion.is_empty() { i.to_string() } else { segment(&c.criterion) });
            ("checks", vec![handin(), name.map(|n| format!("task-check-{n}"))])
        }
        Block::Passes(_) => ("checks", vec![handin()]),
        Block::Proof(i) => ("proof", vec![page.proof.get(*i).map(|p| format!("task-proof-{}", p.id))]),
        Block::Decision(i) => ("decisions", vec![handin(), Some(format!("task-decision-{i}"))]),
        Block::Opinion(i) => ("opinion", vec![page.runs.get(*i).map(|r| format!("run-{}", r.id))]),
        Block::Finding(i) => ("opinion", vec![page.findings.get(*i).map(|f| format!("task-finding-{}", segment(&f.id)))]),
        // The leaves inside already have the record's plain name.
        Block::Run(i) => ("runs", vec![page.runs.get(*i).map(|r| format!("run-{}", r.id))]),
        Block::Older(p) => (if *p == Part::Activity { "activity" } else { "comments" }, vec![]),
        Block::Event(_, id) => ("activity", vec![Some(format!("event-{id}"))]),
        Block::Comment(_, id) => ("comments", vec![Some(format!("comment-{id}"))]),
        Block::Memory(i) => ("comments", vec![page.memory.get(*i).map(|m| format!("memory-{}", m.id))]),
        Block::Remembered(i) => ("comments", vec![Some(format!("remembered-{i}"))]),
        Block::End => return Vec::new(),
    };
    std::iter::once(format!("task-section-{part}")).chain(of.into_iter().flatten()).collect()
}

/// `body` under `names`, outermost first.
pub(super) fn under(names: Vec<String>, body: Div) -> AnyElement {
    names.into_iter().rev().fold(body.into_any_element(), |body, name| div().id(SharedString::from(name)).w_full().child(body).into_any_element())
}

#[cfg(test)]
mod tests {
    use super::{Block, WorkCache, host_id, scopes, segment};
    use agents::bots::work::{WorkBranch, WorkChanges, WorkFileChange, WorkTask};

    #[test]
    fn an_id_escapes_what_could_part_it_and_only_once() {
        assert_eq!((segment("src/a b.rs"), segment("é_1")), ("src%2Fa%20b%2Ers".into(), "%C3%A9_1".into()));
        assert_eq!((host_id(""), host_id("mac-mini")), ("local".into(), "mac%2Dmini".into()));
    }

    #[test]
    fn a_file_is_named_by_its_branch_and_path_wherever_it_stands() {
        let files = |paths: &[&str]| paths.iter().map(|p| WorkFileChange { path: p.to_string(), ..Default::default() }).collect();
        let of = |paths: &[&str]| WorkCache {
            page: Some(WorkTask::default()),
            changes: Some(WorkChanges { branches: vec![WorkBranch { id: "bb_1".into(), files: files(paths), ..Default::default() }], ..Default::default() }),
            ..Default::default()
        };
        let named = ["task-section-changes", "task-branch-bb_1", "task-file-committed-a%2Ets"];
        assert_eq!(scopes(&of(&["a.ts"]), &Block::File(0, 0)), named);
        assert_eq!(scopes(&of(&["b.ts", "a.ts"]), &Block::File(0, 1)), named);
    }
}
