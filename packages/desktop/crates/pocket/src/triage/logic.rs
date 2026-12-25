use crate::git_ui::pull_request::plural;
use git::github::{Mergeable, Pr, Review, base_branch};
use git::triage::{Item, Standing};
use theme::{FAILED_TEXT, MERGED_TEXT, SUCCESS_TEXT, TEXT_2, TEXT_3, Token, WAITING_TEXT};

/// Below this the page shows the list or the PR, not both.
const ONE_PANE: f32 = 740.;

/// How wide the list is on a page `page` wide in a window `window` wide; `None` when it has the page to itself.
pub(super) fn list_width(window: f32, page: f32) -> Option<f32> {
    (page >= ONE_PANE).then(|| (window * 0.33).clamp(330., 500.).min(page * 0.45))
}

/// Which view tabs fit in `room`, as how many of them, and whether their counts do.
pub(super) fn tabs_fit(room: f32) -> (usize, bool) {
    match room {
        r if r >= 262. => (3, true),
        r if r >= 200. => (3, false),
        r if r >= 130. => (2, false),
        _ => (1, false),
    }
}

/// The views on a strip with room for `shown`, as places in `View::ALL`; the one picked takes the last tab when it isn't there.
pub(super) fn strip(view: usize, shown: usize) -> Vec<usize> {
    let mut tabs: Vec<usize> = (0..shown).collect();
    if let Some(last) = tabs.last_mut().filter(|last| view > **last) {
        *last = view;
    }
    tabs
}

/// What a row says about where its PR stands, and in what colour.
pub(super) fn said(item: &Item) -> (String, Token) {
    let failed = || format!("{} failed", plural(item.checks.failed.into(), "check"));
    match item.standing() {
        Standing::ReviewRequested => ("Review requested".into(), TEXT_2),
        Standing::ChecksFailed { .. } => (failed(), FAILED_TEXT),
        Standing::ChangesRequested { mine: true } => ("Changes requested".into(), FAILED_TEXT),
        Standing::ChangesRequested { mine: false } => ("Changes requested".into(), TEXT_3),
        Standing::Conflicts => (format!("Conflicts with {}", base_branch(&item.base)), FAILED_TEXT),
        Standing::Ready => ("Ready to merge".into(), SUCCESS_TEXT),
        Standing::Merged => ("Merged".into(), MERGED_TEXT),
        Standing::Closed => ("Closed".into(), TEXT_3),
        Standing::Draft => ("Draft".into(), TEXT_3),
        Standing::ChecksRunning => ("Checks in progress".into(), WAITING_TEXT),
        Standing::Approved => ("Approved".into(), TEXT_3),
        Standing::Waiting => ("Review pending".into(), TEXT_3),
    }
}

/// [`said`] for the PR's own page, whose checks say themselves that they failed.
pub(super) fn standing(item: &Item) -> Option<(String, Token)> {
    match item.standing() {
        Standing::ChecksFailed { .. } if item.review == Review::ChangesRequested => Some(("Changes requested".into(), FAILED_TEXT)),
        Standing::ChecksFailed { .. } => None,
        _ => Some(said(item)),
    }
}

/// The PR as far as the list knows it, shown until its own page is read.
pub(super) fn provisional(item: &Item) -> Pr {
    Pr {
        number: item.number,
        title: item.title.clone(),
        url: item.url.clone(),
        state: item.state,
        draft: item.draft,
        checks: item.checks,
        review: item.review,
        mergeable: item.mergeable,
        blocked: item.blocked,
        base: item.base.clone(),
        author: item.author.clone(),
        opened: item.opened,
        additions: item.additions,
        deletions: item.deletions,
        ..Pr::default()
    }
}

/// What the ask box offers to send, most pressing first.
pub(super) fn ideas(item: &Item, pr: &Pr) -> Vec<&'static str> {
    let mine = item.mine();
    [
        (mine && pr.checks.failed > 0, "Fix the failed checks"),
        (mine && pr.unresolved().next().is_some(), "Answer the review"),
        (mine && pr.mergeable == Mergeable::Conflicting, "Resolve the conflict"),
        (item.asked, "Review this PR"),
        (item.state == git::github::PrState::Open, "What could break?"),
        (true, "Explain it"),
    ]
    .into_iter()
    .filter_map(|(offered, idea)| offered.then_some(idea))
    .take(3)
    .collect()
}

/// `text` for an agent that starts on the PR and knows nothing of it.
pub(super) fn first_prompt(text: &str, url: &str) -> String {
    format!("{}\n\nPull request: {url}", text.trim())
}

/// What Esc does on the page, nearest thing first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Escape {
    ClearSearch,
    LeaveField,
    Overview,
    BackToList,
    LeavePage,
}

pub(super) fn escape(searching: bool, typing: bool, on_overview: bool, covers_list: bool) -> Escape {
    match () {
        _ if searching => Escape::ClearSearch,
        _ if typing => Escape::LeaveField,
        _ if !on_overview => Escape::Overview,
        _ if covers_list => Escape::BackToList,
        _ => Escape::LeavePage,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Key {
    Search,
    Ask,
    Step(isize),
    Open,
}

pub(super) fn key(key: &str) -> Option<Key> {
    match key {
        "/" => Some(Key::Search),
        "a" => Some(Key::Ask),
        "j" | "down" => Some(Key::Step(1)),
        "k" | "up" => Some(Key::Step(-1)),
        "enter" => Some(Key::Open),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use git::github::{Checks, Thread};

    #[test]
    fn the_list_takes_a_third_of_the_window_within_bounds_and_all_of_a_narrow_page() {
        assert_eq!(list_width(1440., 1128.), Some(475.2));
        assert_eq!(list_width(2000., 1700.), Some(500.));
        assert_eq!(list_width(900., 740.), Some(330.));
        assert_eq!(list_width(1000., 739.), None);
    }

    #[test]
    fn esc_clears_the_search_then_leaves_the_field_then_the_tab_then_the_pr_then_the_page() {
        assert_eq!(escape(false, true, false, true), Escape::LeaveField);
        assert_eq!(escape(true, true, false, true), Escape::ClearSearch);
        assert_eq!(escape(false, false, false, true), Escape::Overview);
        assert_eq!(escape(false, false, true, true), Escape::BackToList);
        assert_eq!(escape(false, false, true, false), Escape::LeavePage);
    }

    #[test]
    fn the_picked_view_always_has_a_tab() {
        assert_eq!([strip(0, 3), strip(2, 3), strip(4, 3)], [[0, 1, 2], [0, 1, 2], [0, 1, 4]]);
        assert_eq!([strip(1, 2), strip(3, 2)], [[0, 1], [0, 3]]);
        assert_eq!([strip(0, 1), strip(1, 1)], [[0], [1]]);
    }

    #[test]
    fn failed_checks_are_said_once_on_the_prs_own_page() {
        let failing = Item { author: "me".into(), account: "me".into(), checks: Checks { failed: 2, ..Checks::default() }, ..Item::default() };
        assert_eq!(said(&failing).0, "2 checks failed");
        assert_eq!(standing(&failing), None);
        let reviewed = Item { review: Review::ChangesRequested, ..failing };
        assert_eq!(standing(&reviewed).map(|(s, _)| s).as_deref(), Some("Changes requested"));
    }

    #[test]
    fn my_pr_offers_its_fixes_and_theirs_a_review() {
        let mine = Item { author: "me".into(), account: "me".into(), ..Item::default() };
        let pr = Pr { checks: Checks { failed: 1, ..Checks::default() }, threads: vec![Thread::default()], ..Pr::default() };
        assert_eq!(ideas(&mine, &pr), ["Fix the failed checks", "Answer the review", "What could break?"]);
        let asked = Item { author: "rina".into(), asked: true, ..mine };
        assert_eq!(ideas(&asked, &pr), ["Review this PR", "What could break?", "Explain it"]);
    }
}
