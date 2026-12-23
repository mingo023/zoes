//! What a design pane shows of an agent at work: its pointer on the element it named, or only a line of status when
//! there is none to point at. Pure state; the pane measures, draws and clears.

use super::agent::{Activity, Phase, Viewport};
use std::time::{Duration, Instant};

/// How long the pane says that a review went well.
pub const CHECKED_FOR: Duration = Duration::from_secs(4);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Op {
    id: String,
    phase: Phase,
    rev: i64,
    selector: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub rev: i64,
    /// Laid out, fonts and images in: it can be measured.
    pub ready: bool,
}

/// Why nothing is drawn on the page while an operation runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Paused,
    /// The user picked an element: that selection comes first.
    Picked,
    NoTarget,
    /// The page is not yet the revision the agent works on, or not yet laid out.
    Waiting,
    /// The page is already past the revision the agent works on.
    Behind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// No operation: no pointer, no status.
    Idle,
    /// An operation runs, with the pointer not on the page.
    Quiet(Why),
    /// The pointer goes to the one element `selector` names, if the page finds one.
    Aim(String),
}

/// The last review of the design, and the sizes it asked for as the pane names them.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Check {
    Asked {
        id: String,
        sizes: String,
    },
    Made {
        sizes: String,
        at: Instant,
    },
    /// It was answered with no pictures, which has been said: the operation it ends is not said to fail too.
    Refused,
}

/// What the agent is up to, for a pane that follows one chat on one design.
#[derive(Default, Debug)]
pub struct Follow {
    op: Option<Op>,
    check: Option<Check>,
    paused: bool,
    picked: bool,
}

impl Follow {
    /// Takes an activity the gate admitted for this pane. An operation that ends is forgotten, and says whether it failed.
    pub fn activity(&mut self, a: &Activity) -> Ended {
        if a.phase.ends() {
            self.op = None;
            let failed = a.phase == Phase::Failed;
            let said = self.check.take_if(|c| failed || *c == Check::Refused) == Some(Check::Refused);
            return if failed && !said { Ended::Failed } else { Ended::Quietly };
        }
        if self.op.as_ref().is_none_or(|o| o.id != a.operation_id) {
            self.check.take_if(|c| *c == Check::Refused);
        }
        let kept = self.op.as_ref().filter(|o| o.id == a.operation_id).and_then(|o| o.selector.clone());
        self.op = Some(Op { id: a.operation_id.clone(), phase: a.phase, rev: a.content_rev, selector: a.selector.clone().or(kept) });
        Ended::No
    }

    /// Drops the operation and its review: the pane closed or the link dropped.
    pub fn clear(&mut self) {
        (self.op, self.check) = (None, None);
    }

    /// The agent asked for pictures at `viewports`. Whether that is news.
    pub fn review_asked(&mut self, id: &str, viewports: &[Viewport]) -> bool {
        if matches!(&self.check, Some(Check::Asked { id: known, .. }) if known == id) {
            return false;
        }
        self.check = Some(Check::Asked { id: id.into(), sizes: sizes(viewports) });
        true
    }

    /// The review was answered, with its pictures when `ok`. Whether it is one this pane was asked for.
    pub fn review_answered(&mut self, id: &str, ok: bool, now: Instant) -> bool {
        let Some(Check::Asked { sizes, .. }) = self.check.take_if(|c| matches!(c, Check::Asked { id: known, .. } if known == id)) else { return false };
        self.check = Some(if ok { Check::Made { sizes, at: now } } else { Check::Refused });
        true
    }

    /// The review is called off. Whether it was this pane's.
    pub fn review_over(&mut self, id: &str) -> bool {
        self.check.take_if(|c| matches!(c, Check::Asked { id: known, .. } if known == id)).is_some()
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// The user has an element picked: the overlay waits until they are done with it.
    pub fn set_picked(&mut self, picked: bool) {
        self.picked = picked;
    }

    pub fn working(&self) -> bool {
        self.op.is_some() || matches!(self.check, Some(Check::Asked { .. }))
    }

    /// What to draw now, given the page. Nothing in it is replayed: it is always about the operation as it stands.
    pub fn plan(&self, page: Page) -> Plan {
        let Some(op) = &self.op else { return Plan::Idle };
        let Some(selector) = &op.selector else { return Plan::Quiet(Why::NoTarget) };
        if self.paused {
            return Plan::Quiet(Why::Paused);
        }
        if self.picked {
            return Plan::Quiet(Why::Picked);
        }
        match op.rev {
            r if r < page.rev => Plan::Quiet(Why::Behind),
            r if r > page.rev || !page.ready => Plan::Quiet(Why::Waiting),
            _ => Plan::Aim(selector.clone()),
        }
    }

    /// The line the pane shows of the agent `name`: that it isn't followed, for as long as it isn't, else the review it
    /// asked for or what it does now. `found` is whether the page has the element. None with nothing to say.
    pub fn line(&self, name: &str, found: bool, now: Instant) -> Option<String> {
        if self.paused {
            return Some(format!("Not following {name}").trim_end().into());
        }
        let name = called(name);
        match &self.check {
            Some(Check::Asked { sizes, .. }) => Some(format!("{name} is checking {sizes}")),
            Some(Check::Made { sizes, at }) if now.duration_since(*at) < CHECKED_FOR => Some(format!("{name} checked {sizes}")),
            _ => self.op.as_ref().map(|op| status(name, op, found)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    No,
    Quietly,
    Failed,
}

/// What an agent of no known name is called where it is spoken of.
pub fn called(name: &str) -> &str {
    if name.is_empty() { "The agent" } else { name }
}

fn sizes(viewports: &[Viewport]) -> String {
    let names: Vec<String> = viewports
        .iter()
        .filter_map(|v| {
            let mut letters = v.name.chars();
            Some(letters.next()?.to_uppercase().chain(letters).collect())
        })
        .collect();
    match names.split_last() {
        None => "this design".into(),
        Some((only, [])) => only.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

fn status(name: &str, op: &Op, found: bool) -> String {
    let doing = match op.phase {
        Phase::Inspect => "Looking at",
        Phase::Edit => "Editing",
        Phase::Saved => return format!("{name} · Saved"),
        _ => "Working on",
    };
    match op.selector.as_deref().map(label) {
        Some(on) if !found => format!("{name} · Can't find {on} in this page"),
        Some(on) => format!("{name} · {doing} {on}"),
        None => format!("{name} · {doing} this design"),
    }
}

fn label(selector: &str) -> String {
    let words = selector.strip_prefix('#').filter(|id| id.split(['-', '_']).all(|w| !w.is_empty() && w.chars().all(char::is_alphabetic)));
    words.map_or_else(|| selector.to_string(), |id| id.replace(['-', '_'], " ").to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: Page = Page { rev: 8, ready: true };

    fn act(op: &str, seq: u64, phase: Phase, rev: i64, selector: Option<&str>) -> Activity {
        Activity {
            host_id: "h".into(),
            design_id: "d".into(),
            content_rev: rev,
            agent_id: "a".into(),
            operation_id: op.into(),
            seq,
            phase,
            selector: selector.map(str::to_string),
        }
    }

    fn working(selector: Option<&str>) -> Follow {
        let mut f = Follow::default();
        f.activity(&act("op", 1, Phase::Inspect, 8, selector));
        f
    }

    #[test]
    fn with_no_operation_nothing_is_drawn() {
        assert_eq!(Follow::default().plan(PAGE), Plan::Idle);
    }

    #[test]
    fn an_operation_on_an_element_of_the_revision_shown_aims_at_it() {
        assert_eq!(working(Some("#hero")).plan(PAGE), Plan::Aim("#hero".into()));
    }

    #[test]
    fn a_call_that_named_no_element_shows_status_only() {
        assert_eq!(working(None).plan(PAGE), Plan::Quiet(Why::NoTarget));
    }

    #[test]
    fn a_save_waits_for_the_new_revision_to_be_laid_out_before_it_aims() {
        let mut f = working(Some("#hero"));
        f.activity(&act("op", 2, Phase::Saved, 9, None));
        assert_eq!(f.plan(PAGE), Plan::Quiet(Why::Waiting), "the page is still the preceding revision");
        assert_eq!(f.plan(Page { rev: 9, ready: false }), Plan::Quiet(Why::Waiting), "its page is not laid out");
        assert_eq!(f.plan(Page { rev: 9, ready: true }), Plan::Aim("#hero".into()), "the target of the call outlives the save");
    }

    #[test]
    fn an_operation_on_an_older_revision_than_the_page_does_not_point_into_it() {
        assert_eq!(working(Some("#hero")).plan(Page { rev: 9, ready: true }), Plan::Quiet(Why::Behind));
    }

    #[test]
    fn pausing_stops_the_pointer_but_not_the_operation_and_resuming_aims_where_it_stands() {
        let mut f = working(Some("#hero"));
        f.set_paused(true);
        assert_eq!(f.plan(PAGE), Plan::Quiet(Why::Paused));
        f.activity(&act("op", 2, Phase::Edit, 8, Some("#cta")));
        assert_eq!(f.plan(PAGE), Plan::Quiet(Why::Paused));
        f.set_paused(false);
        assert_eq!(f.plan(PAGE), Plan::Aim("#cta".into()), "the latest target, with no backlog replayed");
    }

    #[test]
    fn the_users_pick_comes_first_and_the_pointer_returns_when_they_are_done() {
        let mut f = working(Some("#hero"));
        f.set_picked(true);
        assert_eq!(f.plan(PAGE), Plan::Quiet(Why::Picked));
        f.set_picked(false);
        assert_eq!(f.plan(PAGE), Plan::Aim("#hero".into()));
    }

    #[test]
    fn a_pause_is_the_users_own_and_outlives_an_operation() {
        let mut f = working(Some("#hero"));
        f.set_paused(true);
        assert_eq!(f.activity(&act("op", 2, Phase::Done, 8, None)), Ended::Quietly);
        f.activity(&act("op2", 1, Phase::Inspect, 8, Some("#a")));
        assert!(f.paused());
    }

    #[test]
    fn finishing_cancelling_or_failing_clears_the_pointer_and_failure_is_told_apart() {
        for (phase, ended) in [(Phase::Done, Ended::Quietly), (Phase::Cancelled, Ended::Quietly), (Phase::Failed, Ended::Failed)] {
            let mut f = working(Some("#hero"));
            assert_eq!(f.activity(&act("op", 2, phase, 8, None)), ended);
            assert_eq!((f.plan(PAGE), f.working()), (Plan::Idle, false));
        }
    }

    #[test]
    fn a_new_target_replaces_the_old_and_a_new_operation_does_not_inherit_one() {
        let mut f = working(Some("#hero"));
        f.activity(&act("op", 2, Phase::Edit, 8, Some("#cta")));
        assert_eq!(f.plan(PAGE), Plan::Aim("#cta".into()));
        f.activity(&act("op2", 1, Phase::Inspect, 8, None));
        assert_eq!(f.plan(PAGE), Plan::Quiet(Why::NoTarget));
    }

    #[test]
    fn clearing_forgets_the_operation() {
        let mut f = working(Some("#hero"));
        f.clear();
        assert_eq!(f.plan(PAGE), Plan::Idle);
    }

    fn says(phase: Phase, selector: Option<&str>, found: bool) -> String {
        let mut f = Follow::default();
        f.activity(&act("op", 1, phase, 8, selector));
        f.line("Codex", found, Instant::now()).unwrap()
    }

    #[test]
    fn the_line_names_the_agent_what_it_does_and_to_what() {
        assert_eq!(says(Phase::Inspect, Some("#hero"), true), "Codex · Looking at hero");
        assert_eq!(says(Phase::Edit, None, true), "Codex · Editing this design");
        assert_eq!(says(Phase::Saved, Some("#hero"), true), "Codex · Saved");
        assert_eq!(says(Phase::Inspect, Some("#gone"), false), "Codex · Can't find gone in this page");
    }

    #[test]
    fn the_line_calls_an_element_by_the_words_of_its_id_or_else_by_its_selector() {
        assert_eq!(says(Phase::Edit, Some("#explore-Button"), true), "Codex · Editing explore button");
        for selector in ["#x7f2", "#a--b", "#hero > p", "nav a", ".cta"] {
            assert_eq!(says(Phase::Edit, Some(selector), true), format!("Codex · Editing {selector}"));
        }
    }

    #[test]
    fn not_following_is_said_even_after_the_operation_ends_and_an_idle_agent_says_nothing() {
        let (mut f, now) = (working(Some("#hero")), Instant::now());
        f.set_paused(true);
        assert_eq!(f.line("Codex", true, now).as_deref(), Some("Not following Codex"));
        f.activity(&act("op", 2, Phase::Done, 8, None));
        assert_eq!(f.line("Codex", true, now).as_deref(), Some("Not following Codex"), "or it could not be followed again");
        f.set_paused(false);
        assert_eq!(f.line("Codex", true, now), None);
    }

    #[test]
    fn not_following_before_any_agent_has_worked_names_none() {
        let mut f = Follow::default();
        f.set_paused(true);
        assert_eq!(f.line("", true, Instant::now()).as_deref(), Some("Not following"));
    }

    fn views(names: &[&str]) -> Vec<Viewport> {
        names.iter().map(|n| Viewport { name: (*n).into(), width: 390, height: 844 }).collect()
    }

    #[test]
    fn a_review_names_the_sizes_it_asked_for_until_four_seconds_after_it_went_well() {
        let (mut f, now) = (working(Some("#hero")), Instant::now());
        assert!(f.review_asked("r1", &views(&["desktop", "phone"])));
        assert!(!f.review_asked("r1", &views(&["desktop", "phone"])), "the same one, judged again");
        assert_eq!(f.line("Claude", true, now).as_deref(), Some("Claude is checking Desktop and Phone"));
        assert!(!f.review_answered("r0", true, now) && f.review_answered("r1", true, now));
        assert_eq!(f.activity(&act("op", 2, Phase::Done, 8, None)), Ended::Quietly);
        let last = now + CHECKED_FOR - Duration::from_millis(1);
        assert_eq!(f.line("Claude", true, last).as_deref(), Some("Claude checked Desktop and Phone"));
        assert_eq!(f.line("Claude", true, now + CHECKED_FOR), None);
    }

    #[test]
    fn one_size_is_named_alone_and_three_with_a_comma() {
        assert_eq!(sizes(&views(&["phone"])), "Phone");
        assert_eq!(sizes(&views(&["desktop", "tablet", "phone"])), "Desktop, Tablet and Phone");
    }

    #[test]
    fn a_review_that_made_no_pictures_is_over_and_its_operation_does_not_fail_a_second_time() {
        let mut f = working(None);
        f.review_asked("r1", &views(&["desktop"]));
        assert!(f.review_answered("r1", false, Instant::now()));
        assert_eq!(f.line("Claude", true, Instant::now()).as_deref(), Some("Claude · Looking at this design"));
        assert_eq!(f.activity(&act("op", 2, Phase::Failed, 8, None)), Ended::Quietly);
        f.activity(&act("op2", 1, Phase::Inspect, 8, None));
        assert_eq!(f.activity(&act("op2", 2, Phase::Failed, 8, None)), Ended::Failed);
    }

    #[test]
    fn a_refused_review_with_nothing_under_way_leaves_the_next_operations_failure_to_be_said() {
        let mut f = Follow::default();
        f.review_asked("r1", &views(&["desktop"]));
        f.review_answered("r1", false, Instant::now());
        f.activity(&act("op", 1, Phase::Edit, 8, None));
        assert_eq!(f.activity(&act("op", 2, Phase::Failed, 8, None)), Ended::Failed);
    }

    #[test]
    fn an_operation_that_fails_is_not_said_to_have_checked_anything() {
        let (mut f, now) = (working(None), Instant::now());
        f.review_asked("r1", &views(&["desktop"]));
        f.review_answered("r1", true, now);
        assert_eq!(f.activity(&act("op", 2, Phase::Failed, 8, None)), Ended::Failed);
        assert_eq!(f.line("Claude", true, now), None);
    }

    #[test]
    fn an_agent_of_no_known_name_is_spoken_of_but_never_named() {
        let mut f = working(None);
        assert_eq!(f.line("", true, Instant::now()).as_deref(), Some("The agent · Looking at this design"));
        f.set_paused(true);
        assert_eq!(f.line("", true, Instant::now()).as_deref(), Some("Not following"));
    }

    #[test]
    fn a_review_called_off_or_cut_with_the_connection_is_no_longer_said() {
        let mut f = Follow::default();
        f.review_asked("r1", &views(&["desktop"]));
        assert!(!f.review_over("r0") && f.review_over("r1"));
        assert_eq!(f.line("Claude", true, Instant::now()), None);
        f.review_asked("r2", &views(&["desktop"]));
        f.clear();
        assert_eq!((f.line("Claude", true, Instant::now()), f.working()), (None, false));
    }
}
