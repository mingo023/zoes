//! What the library says about what was just done, how long it says it, and what taking a move back sends.

use agents::design::{Design as Record, Pending, UNFILED};
use std::collections::VecDeque;
use std::time::Duration;

const SUCCESS_STAYS: Duration = Duration::from_secs(5);

/// Designs to put in one folder; `None` is Unfiled.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Move {
    pub(super) designs: Vec<String>,
    pub(super) folder: Option<String>,
}

impl Move {
    fn asked(pending: &Pending) -> Option<Self> {
        match pending {
            Pending::Move { design_ids, folder_id } => Some(Self { designs: design_ids.clone(), folder: folder_id.clone() }),
            _ => None,
        }
    }
}

struct Notice {
    text: String,
    failed: bool,
    back: Vec<Move>,
}

struct Sent {
    ask: Move,
    /// What puts everything where it was, one per folder it came from.
    back: Vec<Move>,
}

/// An undo under way. pocketd refuses a write made against an older catalog than its own, so each move waits until the one before it was read back.
struct Undoing {
    flying: Option<Move>,
    left: VecDeque<Move>,
    after: i64,
}

#[derive(Default)]
pub(super) struct Notices {
    shown: Option<Notice>,
    sent: Vec<Sent>,
    undoing: Option<Undoing>,
}

/// What puts the designs `ask` moves back where the catalog has them now, a move for each folder they are in.
fn way_back(ask: &Move, catalog: &[Record]) -> Vec<Move> {
    let mut back: Vec<Move> = Vec::new();
    let moving = ask.designs.iter().filter_map(|id| catalog.iter().find(|d| &d.id == id));
    for record in moving.filter(|d| d.folder_id != ask.folder) {
        match back.iter_mut().find(|m| m.folder == record.folder_id) {
            Some(m) => m.designs.push(record.id.clone()),
            None => back.push(Move { designs: vec![record.id.clone()], folder: record.folder_id.clone() }),
        }
    }
    back
}

impl Notices {
    pub(super) fn text(&self) -> Option<&str> {
        self.shown.as_ref().map(|n| n.text.as_str())
    }

    pub(super) fn can_undo(&self) -> bool {
        self.shown.as_ref().is_some_and(|n| !n.back.is_empty())
    }

    /// How long the notice stays by itself; `None` until something is done.
    pub(super) fn stays(&self) -> Option<Duration> {
        self.shown.as_ref().filter(|n| !n.failed).map(|_| SUCCESS_STAYS)
    }

    fn show(&mut self, text: String, back: Vec<Move>) {
        self.shown = Some(Notice { text, failed: false, back });
    }

    pub(super) fn failed(&mut self, text: String) {
        self.shown = Some(Notice { text, failed: true, back: Vec::new() });
    }

    /// Its time is up, or the user went somewhere else: a success goes, a failure waits to be acted on.
    pub(super) fn pass(&mut self) {
        self.shown = self.shown.take().filter(|n| n.failed);
    }

    /// The user did something else.
    pub(super) fn clear(&mut self) {
        self.shown = None;
    }

    /// `ask` is going out over `catalog`.
    pub(super) fn sending(&mut self, ask: Move, catalog: &[Record]) {
        let back = way_back(&ask, catalog);
        self.sent.push(Sent { ask, back });
    }

    /// Takes pocketd's yes to `pending`, `folder` being the name of the one it moved into, and returns the next move of an undo when it can go at once.
    pub(super) fn done(&mut self, pending: &Pending, folder: Option<&str>, version: Option<i64>, have: i64) -> Option<Move> {
        let ask = Move::asked(pending);
        if let Some(undoing) = self.undoing.as_mut().filter(|u| ask.is_some() && u.flying == ask) {
            undoing.flying = None;
            undoing.after = version.unwrap_or(have);
            if undoing.left.is_empty() {
                self.undoing = None;
                self.show("Move undone".to_string(), Vec::new());
            }
            return self.listed(have);
        }
        let back = ask.and_then(|ask| self.take_sent(&ask)).unwrap_or_default();
        self.show(done_text(pending, folder), back);
        None
    }

    /// The first move of taking the last one back.
    pub(super) fn undo(&mut self) -> Option<Move> {
        let mut left: VecDeque<Move> = self.shown.take()?.back.into();
        let first = left.pop_front()?;
        self.undoing = Some(Undoing { flying: Some(first.clone()), left, after: 0 });
        Some(first)
    }

    /// The catalog was read again, at `version`: the next move of an undo, if that is what it waited for.
    pub(super) fn listed(&mut self, version: i64) -> Option<Move> {
        let undoing = self.undoing.as_mut().filter(|u| u.flying.is_none() && u.after <= version)?;
        undoing.flying = undoing.left.pop_front();
        undoing.flying.clone()
    }

    /// `pending` was refused, never went out, or lost its answer; what is left of an undo it was part of stays where it is.
    pub(super) fn dropped(&mut self, pending: &Pending) {
        let Some(ask) = Move::asked(pending) else { return };
        if self.undoing.as_ref().is_some_and(|u| u.flying.as_ref() == Some(&ask)) {
            self.undoing = None;
        } else {
            self.take_sent(&ask);
        }
    }

    fn take_sent(&mut self, ask: &Move) -> Option<Vec<Move>> {
        let at = self.sent.iter().position(|s| &s.ask == ask)?;
        Some(self.sent.remove(at).back)
    }
}

fn done_text(pending: &Pending, folder: Option<&str>) -> String {
    match pending {
        Pending::FolderCreate { name, design_ids, .. } if !design_ids.is_empty() => format!("Created {name} and moved {} in", count(design_ids.len())),
        Pending::FolderCreate { name, .. } => format!("Created {name}"),
        Pending::FolderRename { name, .. } => format!("Renamed to {name}"),
        Pending::FolderDelete { .. } => "Folder deleted. Its designs are in Unfiled".to_string(),
        Pending::Move { folder_id: None, .. } => format!("Moved to {UNFILED}"),
        Pending::Move { .. } => folder.map_or("Moved".to_string(), |name| format!("Moved to {name}")),
        Pending::Save { .. } => "Saved".to_string(),
        Pending::Import { .. } => "Saved to Designs".to_string(),
        Pending::List { .. } | Pending::Get { .. } | Pending::Bind { .. } => String::new(),
    }
}

fn count(n: usize) -> String {
    if n == 1 { "1 design".to_string() } else { format!("{n} designs") }
}

#[cfg(test)]
mod tests {
    use super::{Move, Notices, SUCCESS_STAYS, done_text};
    use agents::design::{Design, Pending};

    fn design(id: &str, folder: Option<&str>) -> Design {
        Design {
            id: id.into(),
            project_id: None,
            folder_id: folder.map(Into::into),
            title: id.into(),
            content_rev: 1,
            origin_host_id: String::new(),
            created_at: 0,
            updated_at: 0,
        }
    }

    fn to(designs: &[&str], folder: Option<&str>) -> Move {
        Move { designs: designs.iter().map(|d| d.to_string()).collect(), folder: folder.map(str::to_string) }
    }

    fn asked(m: &Move) -> Pending {
        Pending::Move { design_ids: m.designs.clone(), folder_id: m.folder.clone() }
    }

    /// Two designs of a folder, one of none and one already there, moved together to `Summer` and answered at version 5.
    fn moved() -> Notices {
        let catalog = [design("a", Some("x")), design("b", None), design("c", Some("x")), design("d", Some("summer"))];
        let ask = to(&["a", "b", "c", "d"], Some("summer"));
        let mut notices = Notices::default();
        notices.sending(ask.clone(), &catalog);
        assert_eq!(notices.done(&asked(&ask), Some("Summer"), Some(5), 4), None);
        notices
    }

    #[test]
    fn a_folder_made_with_designs_says_how_many_went_in() {
        let made =
            |ids: &[&str]| Pending::FolderCreate { create_id: "c".into(), name: "Summer".into(), design_ids: ids.iter().map(|i| i.to_string()).collect() };
        assert_eq!(done_text(&made(&["a", "b"]), None), "Created Summer and moved 2 designs in");
        assert_eq!(done_text(&made(&["a"]), None), "Created Summer and moved 1 design in");
        assert_eq!(done_text(&made(&[]), None), "Created Summer");
    }

    #[test]
    fn a_success_leaves_after_five_seconds_and_a_failure_stays_until_something_is_done() {
        let mut notices = moved();
        assert_eq!(notices.stays(), Some(SUCCESS_STAYS));
        notices.pass();
        assert_eq!(notices.text(), None);
        notices.failed("Offline. Nothing was changed.".into());
        assert_eq!(notices.stays(), None);
        notices.pass();
        assert_eq!(notices.text(), Some("Offline. Nothing was changed."));
        notices.clear();
        assert_eq!(notices.text(), None);
    }

    #[test]
    fn a_move_says_where_it_went_and_only_a_move_offers_to_be_undone() {
        let mut notices = moved();
        assert_eq!((notices.text(), notices.can_undo()), (Some("Moved to Summer"), true));
        notices.done(&Pending::FolderRename { folder_id: "x".into(), name: "Winter".into() }, None, Some(6), 5);
        assert_eq!((notices.text(), notices.can_undo()), (Some("Renamed to Winter"), false));
        let out = to(&["a"], None);
        notices.sending(out.clone(), &[design("a", Some("x"))]);
        notices.done(&asked(&out), None, Some(7), 6);
        assert_eq!(notices.text(), Some("Moved to Unfiled"));
    }

    #[test]
    fn undo_sends_one_move_for_each_folder_the_designs_came_from() {
        let mut notices = moved();
        let first = notices.undo().unwrap();
        assert_eq!(first, to(&["a", "c"], Some("x")));
        assert_eq!((notices.text(), notices.can_undo()), (None, false));
        notices.done(&asked(&first), Some("X"), Some(6), 6);
        assert_eq!(notices.text(), None);
    }

    #[test]
    fn each_move_of_an_undo_waits_until_the_one_before_it_is_in_the_catalog() {
        let mut notices = moved();
        let first = notices.undo().unwrap();
        assert_eq!(notices.listed(5), None, "the first is still unanswered");
        assert_eq!(notices.done(&asked(&first), Some("X"), Some(6), 5), None);
        assert_eq!(notices.listed(5), None, "an older catalog");
        let second = notices.listed(6).unwrap();
        assert_eq!(second, to(&["b"], None));
        assert_eq!(notices.listed(6), None, "it goes once");
        assert_eq!(notices.done(&asked(&second), None, Some(7), 6), None);
        assert_eq!((notices.text(), notices.can_undo()), (Some("Move undone"), false));
    }

    #[test]
    fn an_undo_goes_on_at_once_when_the_catalog_was_read_before_the_answer_came() {
        let mut notices = moved();
        let first = notices.undo().unwrap();
        assert_eq!(notices.done(&asked(&first), Some("X"), Some(6), 6), Some(to(&["b"], None)));
    }

    #[test]
    fn a_refused_or_lost_move_stops_the_undo_and_is_not_offered_back() {
        let mut notices = moved();
        let first = notices.undo().unwrap();
        notices.dropped(&asked(&first));
        assert_eq!(notices.listed(9), None);
        let ask = to(&["a"], None);
        notices.sending(ask.clone(), &[design("a", Some("x"))]);
        notices.dropped(&asked(&ask));
        notices.sending(ask.clone(), &[design("a", Some("y"))]);
        notices.done(&asked(&ask), None, Some(9), 9);
        assert_eq!(notices.undo(), Some(to(&["a"], Some("y"))));
    }
}
