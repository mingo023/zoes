//! A bot's activity over plain data: how each entry reads and where it goes when pressed, and what a worker's log says
//! of the notes it was given and the branch it left.

use crate::bots::memory::logic::{Scope, scope_label};
use agents::bots::{ActivityEntry, Suggestion};
use ui::StepMark;

const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 1440 * MINUTE_MS;
const WEEK_MS: i64 = 7 * DAY_MS;

/// The colour of a row's state word and its dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Working,
    Needs,
    Failed,
    Done,
    Quiet,
}

/// Where a row goes: a ticket on the Board, the session a run or hand-off ran in, or a worker's log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Open {
    Ticket(String),
    Chat(String),
    Log(String),
}

/// Where a suggestion's evidence shows best: the failed worker's log, else its ticket, else the session it failed in.
pub(crate) fn evidence(s: &Suggestion) -> Option<Open> {
    [(&s.task_id, Open::Log as fn(String) -> Open), (&s.ticket_id, Open::Ticket), (&s.agent_id, Open::Chat)]
        .into_iter()
        .find(|(id, _)| !id.is_empty())
        .map(|(id, open)| open(id.clone()))
}

/// What Ask bot tells the bot: the failure and where its evidence is, for the bot to take up as it takes any work.
pub(crate) fn ask_text(s: &Suggestion) -> String {
    let mut text = format!("A review of your work found: {}.", s.title);
    if !s.why.is_empty() {
        text += &format!("\nWhat failed: {}", s.why);
    }
    let refs: Vec<String> = [("worker", &s.task_id), ("ticket", &s.ticket_id), ("session", &s.agent_id)]
        .into_iter()
        .filter(|(_, id)| !id.is_empty())
        .map(|(what, id)| format!("{what} {id}"))
        .collect();
    if !refs.is_empty() {
        text += &format!("\nEvidence: {}", refs.join(", "));
    }
    text + "\nLook into it and take the next step."
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub id: String,
    pub title: String,
    pub word: &'static str,
    pub tone: Tone,
    pub open: Option<Open>,
    /// A worker's pull request: `owner/name` and number.
    pub pr: Option<(String, u32)>,
    pub at: i64,
}

pub(crate) fn word(e: &ActivityEntry) -> (&'static str, Tone) {
    match (e.kind.as_str(), e.state.as_str()) {
        ("ticket", "todo") => ("To do", Tone::Quiet),
        ("ticket", "queued") => ("Queued", Tone::Quiet),
        ("ticket", "closed") if e.closed_why == "merged" => ("Merged", Tone::Done),
        ("ticket", "closed") => ("Closed", Tone::Quiet),
        ("ticket", _) => match e.status.as_str() {
            "starting" | "working" => ("Working", Tone::Working),
            "needsYou" | "stopped" => ("Needs you", Tone::Needs),
            "failed" => ("Failed", Tone::Failed),
            "done" => ("Done", Tone::Done),
            _ => ("In review", Tone::Quiet),
        },
        ("run", "working") => ("Working", Tone::Working),
        ("run", "done") => ("Done", Tone::Done),
        ("run", "quiet") => ("Nothing new", Tone::Quiet),
        ("run", "failed") => ("Failed", Tone::Failed),
        ("run", "held") => ("Held", Tone::Quiet),
        ("worker", "queued") => ("Queued", Tone::Quiet),
        ("worker", "starting" | "working") => ("Working", Tone::Working),
        ("worker", "completed") => ("Done", Tone::Done),
        ("worker", "failed") => ("Failed", Tone::Failed),
        ("worker", "cancelled") => ("Stopped", Tone::Quiet),
        ("worker", _) => ("Worker", Tone::Quiet),
        ("handoff", "answered") => ("Answered", Tone::Done),
        ("handoff", "noanswer") => ("No answer", Tone::Quiet),
        ("handoff", _) => ("Handed off", Tone::Quiet),
        _ => ("Memory", Tone::Quiet),
    }
}

fn line(e: &ActivityEntry) -> Line {
    let (word, tone) = word(e);
    let open = match e.kind.as_str() {
        "ticket" if !e.ticket_id.is_empty() => Some(Open::Ticket(e.ticket_id.clone())),
        _ if !e.agent_id.is_empty() => Some(Open::Chat(e.agent_id.clone())),
        _ => None,
    };
    let title = if e.title.trim().is_empty() { word.to_string() } else { e.title.clone() };
    Line { id: e.id.clone(), title, word, tone, open, pr: e.pr.as_ref().map(|p| (p.repo.clone(), p.number)), at: e.at }
}

/// Every entry but its memory changes, newest first.
pub(crate) fn all_lines(entries: &[ActivityEntry]) -> Vec<Line> {
    let mut picked: Vec<&ActivityEntry> = entries.iter().filter(|e| e.kind != "memory").collect();
    picked.sort_by_key(|e| std::cmp::Reverse(e.at));
    picked.into_iter().map(line).collect()
}

/// How long ago `at` was, in its largest whole unit: "now", "5m", "3h", "2d" or "1w".
pub(crate) fn age(at: i64, now_ms: i64) -> String {
    let ago = (now_ms - at).max(0);
    match ago {
        a if a < MINUTE_MS => "now".into(),
        a if a < 60 * MINUTE_MS => format!("{}m", a / MINUTE_MS),
        a if a < DAY_MS => format!("{}h", a / (60 * MINUTE_MS)),
        a if a < WEEK_MS => format!("{}d", a / DAY_MS),
        a => format!("{}w", a / WEEK_MS),
    }
}

/// A line's mark, as the chat's worker steps draw it; none for work under way, which spins.
pub(crate) fn mark(tone: Tone) -> Option<StepMark> {
    match tone {
        Tone::Working => None,
        Tone::Needs => Some(StepMark::Look),
        Tone::Failed => Some(StepMark::Failed),
        Tone::Done => Some(StepMark::Done),
        Tone::Quiet => Some(StepMark::Next),
    }
}

pub(super) fn can_bring(branch: &str, repo: &git::Repo) -> bool {
    repo.branch == branch && repo.base.as_deref().is_some_and(|base| git::github::base_branch(base) != branch)
}

/// A note a worker's preamble quoted, as its log lists it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Note {
    pub(crate) text: String,
    pub(crate) source: String,
    pub(crate) scope: String,
}

/// The notes the worker of `task` (session `child`) was given, per its entry in the bot's activity; none when the
/// activity has no such entry yet.
pub(crate) fn given_notes(entries: &[ActivityEntry], task: &str, child: &str, scopes: &[Scope]) -> Option<Vec<Note>> {
    let worker = entries.iter().find(|e| e.kind == "worker" && (e.id == format!("worker:{task}") || (!child.is_empty() && e.agent_id == child)))?;
    Some(
        worker
            .recalled
            .iter()
            .map(|r| Note {
                text: r.text.clone(),
                source: if r.source.label.is_empty() { r.source.kind.clone() } else { r.source.label.clone() },
                scope: scope_label(&r.project, scopes),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bring_requires_the_worker_branch_and_a_different_base() {
        let mut repo = git::Repo { branch: "fix/cart".into(), base: Some("origin/main".into()), ..Default::default() };
        assert!(can_bring("fix/cart", &repo));
        assert!(!can_bring("fix/login", &repo));
        repo.base = Some("origin/fix/cart".into());
        assert!(!can_bring("fix/cart", &repo));
        repo.base = None;
        assert!(!can_bring("fix/cart", &repo));
    }

    fn entry(id: &str, kind: &str, state: &str, at: i64) -> ActivityEntry {
        ActivityEntry { id: id.into(), kind: kind.into(), state: state.into(), at, title: id.into(), ..Default::default() }
    }

    #[test]
    fn an_age_reads_in_its_largest_whole_unit() {
        let now = 1_000 * WEEK_MS;
        let ago = |ms: i64| age(now - ms, now);
        assert_eq!([ago(30_000), ago(5 * MINUTE_MS), ago(3 * 60 * MINUTE_MS), ago(2 * DAY_MS), ago(15 * DAY_MS)], ["now", "5m", "3h", "2d", "2w"]);
        assert_eq!(age(now + 5_000, now), "now");
    }

    #[test]
    fn each_tone_has_the_mark_a_worker_step_of_its_state_has() {
        assert_eq!(mark(Tone::Done), Some(StepMark::Done));
        assert_eq!(mark(Tone::Failed), Some(StepMark::Failed));
        assert_eq!(mark(Tone::Needs), Some(StepMark::Look));
        assert_eq!(mark(Tone::Working), None);
    }

    #[test]
    fn all_a_bot_did_reads_newest_first_without_its_memory() {
        let entries = [entry("run0", "run", "done", 1), entry("mem", "memory", "", 4), entry("run1", "run", "working", 3)];
        assert_eq!(all_lines(&entries).into_iter().map(|l| l.id).collect::<Vec<_>>(), ["run1", "run0"]);
    }

    #[test]
    fn a_ticket_opens_on_the_board_and_a_run_in_its_chat() {
        let t = ActivityEntry { ticket_id: "tk".into(), ..entry("t", "ticket", "todo", 2) };
        let r = ActivityEntry { agent_id: "a1".into(), ..entry("r", "run", "done", 1) };
        assert_eq!(all_lines(&[t, r]).into_iter().map(|l| l.open).collect::<Vec<_>>(), [Some(Open::Ticket("tk".into())), Some(Open::Chat("a1".into()))]);
    }

    #[test]
    fn a_worker_reads_by_its_task_and_carries_its_pr() {
        let golden: serde_json::Value =
            serde_json::from_str(include_str!("../../../../../../pocketd/internal/proto/testdata/golden/server/bot_activity_work.json")).unwrap();
        let entries: Vec<ActivityEntry> = serde_json::from_value(golden["entries"].clone()).unwrap();
        let lines = all_lines(&entries);
        let of = |word: &str| lines.iter().find(|l| l.word == word).unwrap();
        assert_eq!((of("Handed off").id.as_str(), of("Queued").id.as_str()), ("handoff:task-2", "worker:task-4"));
        assert_eq!((of("Done").pr.clone(), of("Done").open.clone()), (Some(("acme/site".into(), 7)), Some(Open::Chat("a2".into()))));
        assert_eq!(word(&entry("r", "run", "held", 1)).0, "Held");
    }

    fn failed_worker() -> Suggestion {
        Suggestion {
            id: "worker:w1".into(),
            at: 5,
            title: "Worker failed: Fix the login".into(),
            why: "go test ./... exited 1".into(),
            agent_id: "s1".into(),
            task_id: "w1".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_suggestion_opens_the_worker_log_first_then_its_ticket_then_its_session() {
        let mut s = failed_worker();
        assert_eq!(evidence(&s), Some(Open::Log("w1".into())));
        s.task_id.clear();
        s.ticket_id = "t1".into();
        assert_eq!(evidence(&s), Some(Open::Ticket("t1".into())));
        s.ticket_id.clear();
        assert_eq!(evidence(&s), Some(Open::Chat("s1".into())));
        s.agent_id.clear();
        assert_eq!(evidence(&s), None);
    }

    #[test]
    fn ask_bot_carries_the_failure_and_its_evidence() {
        assert_eq!(
            ask_text(&failed_worker()),
            "A review of your work found: Worker failed: Fix the login.\nWhat failed: go test ./... exited 1\nEvidence: worker w1, session s1\nLook into it and take the next step."
        );
        let bare = Suggestion { title: "Run failed: Nightly".into(), ..Default::default() };
        assert_eq!(ask_text(&bare), "A review of your work found: Run failed: Nightly.\nLook into it and take the next step.");
    }

    #[test]
    fn a_worker_lists_the_notes_its_preamble_quoted_with_their_source_and_scope() {
        let json = serde_json::json!([
            {"id": "worker:t1", "kind": "worker", "agentId": "w1", "recalled": [
                {"id": "m1", "text": "Keep tabs", "project": "p1", "source": {"kind": "chat", "label": "chat Dec 1"}},
                {"id": "m2", "text": "Ask first", "source": {"kind": "owner"}}
            ]},
            {"id": "worker:t2", "kind": "worker", "agentId": "w2"}
        ]);
        let entries: Vec<ActivityEntry> = serde_json::from_value(json).unwrap();
        let scopes = [Scope { id: "p1".into(), name: "app".into() }];
        let note = |text: &str, source: &str, scope: &str| Note { text: text.into(), source: source.into(), scope: scope.into() };
        assert_eq!(given_notes(&entries, "t1", "w1", &scopes), Some(vec![note("Keep tabs", "chat Dec 1", "app"), note("Ask first", "owner", "All projects")]));
        assert_eq!(given_notes(&entries, "t2", "w2", &scopes), Some(vec![]), "a worker that was given none says so");
        assert_eq!(given_notes(&entries, "t3", "w3", &scopes), None, "a worker the activity doesn't list yet says nothing");
    }
}
