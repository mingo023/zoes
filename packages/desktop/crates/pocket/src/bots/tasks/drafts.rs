//! What the owner wrote on a task and hasn't sent: a comment, what to change, and notes on lines, kept in
//! `desktop.json`. What goes back is written against the task as it stood, and waits for its owner once that changed.

use agents::bots::work::{TaskKey, WorkNote};
use std::collections::BTreeMap;
use store::prefs::bots::{DraftNote, TaskDraft};

/// The most notes pocketd takes with one send back.
pub(crate) const MOST_NOTES: usize = 100;

pub(crate) type Drafts = BTreeMap<String, TaskDraft>;

/// The task as the page shows it: its round, and pocketd's revision of it.
#[derive(Clone, Copy)]
pub(crate) struct At<'a> {
    pub round: u32,
    pub revision: &'a str,
}

pub(crate) fn id(key: &TaskKey) -> String {
    format!("{}/{}", key.bot, key.task)
}

pub(crate) fn same_line(a: &WorkNote, b: &WorkNote) -> bool {
    (&a.branch_id, &a.path, &a.side, a.line) == (&b.branch_id, &b.path, &b.side, b.line)
}

/// Changes `key`'s draft; an empty one isn't kept.
pub(crate) fn change(drafts: &mut Drafts, key: &TaskKey, change: impl FnOnce(&mut TaskDraft)) {
    let mut d = drafts.remove(&id(key)).unwrap_or_default();
    change(&mut d);
    if !unsent(&d) {
        (d.round, d.revision) = Default::default();
    }
    if unsent(&d) || !d.comment.is_empty() {
        drafts.insert(id(key), d);
    }
}

/// Ties what goes back to the task as it stands when its first word or note is written.
fn begin(d: &mut TaskDraft, at: At) {
    if !unsent(d) {
        review(d, at);
    }
}

/// The owner read what the task came to; what they wrote is about that now. Its notes still wait, each on its line.
pub(crate) fn review(d: &mut TaskDraft, at: At) {
    (d.round, d.revision) = (at.round, at.revision.to_string());
}

/// What happened to the task since the draft was begun, for its owner to look at before it goes.
pub(crate) fn overtaken(d: &TaskDraft, at: At) -> Option<String> {
    let what = if d.round == at.round { "The work changed.".to_string() } else { format!("Round {} arrived.", at.round) };
    (unsent(d) && d.revision != at.revision).then(|| format!("{what} Review your feedback before sending."))
}

fn find<'a>(d: &'a TaskDraft, at: &WorkNote) -> Option<&'a DraftNote> {
    d.notes.iter().find(|n| same_line(&n.note, at))
}

/// The notes that go with a send back.
pub(crate) fn added(d: &TaskDraft) -> impl Iterator<Item = &DraftNote> {
    d.notes.iter().filter(|n| !n.note.text.is_empty())
}

/// What the editor on `at` holds.
pub(crate) fn text(d: &TaskDraft, at: &WorkNote) -> String {
    find(d, at).map(|n| n.typed.clone().unwrap_or_else(|| n.note.text.clone())).unwrap_or_default()
}

pub(crate) fn is_added(d: &TaskDraft, at: &WorkNote) -> bool {
    find(d, at).is_some_and(|n| !n.note.text.is_empty())
}

pub(crate) fn full(d: &TaskDraft) -> bool {
    added(d).count() >= MOST_NOTES
}

pub(crate) fn write(d: &mut TaskDraft, text: String, at: At) {
    begin(d, at);
    d.back = text;
}

/// Keeps what is typed on `line` until it is added.
pub(crate) fn typed(d: &mut TaskDraft, line: &WorkNote, text: &str, at: At) {
    begin(d, at);
    match d.notes.iter_mut().find(|n| same_line(&n.note, line)) {
        Some(n) => n.typed = (text != n.note.text).then(|| text.to_string()),
        None if text.is_empty() => {}
        None => {
            let note = WorkNote { text: String::new(), ..line.clone() };
            d.notes.push(DraftNote { note, typed: Some(text.to_string()), revision: at.revision.into() });
        }
    }
    d.notes.retain(|n| !n.note.text.is_empty() || n.typed.as_ref().is_some_and(|t| !t.is_empty()));
}

/// Puts the note on `line` as it now stands there.
pub(crate) fn add(d: &mut TaskDraft, line: &WorkNote, text: &str, at: At) {
    begin(d, at);
    let made = DraftNote { note: WorkNote { text: text.trim().to_string(), ..line.clone() }, typed: None, revision: at.revision.into() };
    match d.notes.iter_mut().find(|n| same_line(&n.note, line)) {
        Some(n) => *n = made,
        None => d.notes.push(made),
    }
}

pub(crate) fn remove(d: &mut TaskDraft, line: &WorkNote) {
    d.notes.retain(|n| !same_line(&n.note, line));
}

/// Takes out what pocketd took, and keeps what was written since.
pub(crate) fn sent(d: &mut TaskDraft, text: &str, notes: &[WorkNote]) {
    if d.back.trim() == text {
        d.back.clear();
    }
    for n in d.notes.iter_mut().filter(|n| notes.contains(&n.note)) {
        n.note.text.clear();
    }
    d.notes.retain(|n| !n.note.text.is_empty() || n.typed.is_some());
}

/// Whether the note's line is in code the task has since moved past.
pub(crate) fn earlier(n: &DraftNote, at: At) -> bool {
    n.revision != at.revision
}

/// Whether the note on `line` waits for its owner to say where it belongs now.
pub(crate) fn astray(d: &TaskDraft, line: &WorkNote, at: At) -> bool {
    find(d, line).is_some_and(|n| earlier(n, at))
}

/// Whether the draft can go: words or a note, read against the task as it is now, and every note on its line there.
pub(crate) fn sendable(d: &TaskDraft, at: At) -> bool {
    (!d.back.trim().is_empty() || added(d).next().is_some()) && overtaken(d, at).is_none() && !added(d).any(|n| earlier(n, at))
}

/// Whether anything written would be left behind by an approval.
pub(crate) fn unsent(d: &TaskDraft) -> bool {
    !d.back.trim().is_empty() || !d.notes.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: At = At { round: 2, revision: "9f2c" };
    const THREE: At = At { round: 3, revision: "77ab" };

    fn line(line: u32) -> WorkNote {
        WorkNote { branch_id: "b".into(), path: "a.ts".into(), side: "new".into(), line, head: "one".into(), ..Default::default() }
    }

    #[test]
    fn a_note_goes_only_once_added_and_keeps_what_was_typed_until_then() {
        let mut d = TaskDraft::default();
        typed(&mut d, &line(4), "Round it", TWO);
        assert_eq!((added(&d).count(), text(&d, &line(4)).as_str(), text(&d, &line(5)).as_str()), (0, "Round it", ""));
        add(&mut d, &line(4), " Round it ", TWO);
        typed(&mut d, &line(4), "Round it up", TWO);
        assert_eq!(added(&d).map(|n| n.note.text.as_str()).collect::<Vec<_>>(), ["Round it"]);
        assert_eq!(text(&d, &line(4)), "Round it up");
        remove(&mut d, &line(4));
        assert!(d.notes.is_empty());
    }

    #[test]
    fn a_note_with_nothing_in_it_is_not_kept() {
        let mut d = TaskDraft::default();
        typed(&mut d, &line(4), "R", TWO);
        typed(&mut d, &line(4), "", TWO);
        assert!(d.notes.is_empty());
    }

    #[test]
    fn a_new_round_on_the_same_commit_holds_every_note_until_it_is_put_on_a_line_again() {
        let mut d = TaskDraft::default();
        add(&mut d, &line(4), "Round it", TWO);
        write(&mut d, "And test it".into(), TWO);
        assert!(sendable(&d, TWO));
        assert_eq!(overtaken(&d, THREE).as_deref(), Some("Round 3 arrived. Review your feedback before sending."));
        review(&mut d, THREE);
        assert!(overtaken(&d, THREE).is_none() && astray(&d, &line(4), THREE) && !sendable(&d, THREE));
        add(&mut d, &line(4), "Round it", THREE);
        assert!(sendable(&d, THREE));
    }

    #[test]
    fn a_note_from_an_earlier_round_is_still_held_after_a_restart() {
        let mut d = TaskDraft::default();
        add(&mut d, &line(4), "Round it", TWO);
        let kept: TaskDraft = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!((kept.round, kept.revision.as_str()), (2, "9f2c"));
        assert!(sendable(&kept, TWO) && !sendable(&kept, THREE) && astray(&kept, &line(4), THREE));
    }

    #[test]
    fn words_alone_wait_for_a_look_at_work_that_changed_in_the_same_round() {
        let (mut d, moved) = (TaskDraft::default(), At { revision: "c41d", ..TWO });
        write(&mut d, "Test it".into(), TWO);
        write(&mut d, "Test it twice".into(), moved);
        assert_eq!(overtaken(&d, moved).as_deref(), Some("The work changed. Review your feedback before sending."));
        assert!(!sendable(&d, moved));
        review(&mut d, moved);
        assert!(sendable(&d, moved));
    }

    #[test]
    fn what_was_written_while_the_rest_was_sent_stays() {
        let mut d = TaskDraft::default();
        write(&mut d, "Test it".into(), TWO);
        add(&mut d, &line(4), "Round it", TWO);
        add(&mut d, &line(5), "Name it", TWO);
        let went: Vec<WorkNote> = added(&d).map(|n| n.note.clone()).collect();
        typed(&mut d, &line(4), "Round it up", TWO);
        let mut later = d.clone();
        write(&mut later, "Test it twice".into(), TWO);
        sent(&mut d, "Test it", &went);
        sent(&mut later, "Test it", &went);
        assert_eq!((d.back.as_str(), d.notes.len(), text(&d, &line(4)).as_str(), added(&d).count()), ("", 1, "Round it up", 0));
        assert_eq!(later.back, "Test it twice");
    }

    #[test]
    fn a_task_with_nothing_written_keeps_no_draft() {
        let (mut drafts, key) = (Drafts::default(), TaskKey::new("b", "t"));
        change(&mut drafts, &key, |d| d.comment = "Why?".into());
        assert_eq!(drafts.len(), 1);
        change(&mut drafts, &key, |d| d.comment.clear());
        assert!(drafts.is_empty());
    }
}
