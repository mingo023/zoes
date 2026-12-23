//! What the owner did to tasks, until pocketd took or refused it: what follows once it did, and what changed when the
//! task had moved on.

use super::drafts::At;
use super::{Enter, drafts, logic};
use crate::bots::writes::CHECKING;
use crate::desktop::Desktop;
use agents::bots::work::{Change, Part, Refused, STALE, Sending, TaskKey, WorkCache, WorkNote};
use gpui_kit::*;
use std::time::{Duration, Instant};

/// How long a receipt stays.
const RECEIPT: Duration = Duration::from_millis(1400);
pub(super) const CHECK_STAYS: &str = "This task changed. Check what will stay before closing.";
/// What a change whose answer was lost and that pocketd turns out not to have made is refused with.
const UNMADE: &str = "unmade";

/// The task as it stood when the owner decided on it.
#[derive(Clone, Default, Debug, PartialEq)]
pub(super) struct Seen {
    round: u32,
    state: String,
    handin: String,
    heads: Vec<(String, String)>,
}

impl Seen {
    pub(super) fn of(t: &WorkCache) -> Self {
        let page = t.page.as_ref();
        Self {
            round: page.map_or(0, |p| p.row.round),
            state: page.map(|p| p.row.state.clone()).unwrap_or_default(),
            handin: page.and_then(|p| p.handin.as_ref()).map(|h| h.id.clone()).unwrap_or_default(),
            heads: t.changes.iter().flat_map(|c| &c.branches).map(|b| (b.branch.clone(), b.head.clone())).collect(),
        }
    }

    /// What is different in the task as read again; empty until it was.
    fn changed(&self, t: &WorkCache) -> String {
        let now = Seen::of(t);
        if now.state != self.state {
            return format!("It is now {}.", logic::word(&now.state));
        }
        if (now.round, &now.handin) != (self.round, &self.handin) {
            return format!("New hand-in for round {}.", now.round);
        }
        let moved = now.heads.iter().find(|(branch, head)| self.heads.iter().any(|(b, h)| b == branch && h != head));
        moved.map(|(branch, head)| format!("{branch} moved to {}.", logic::short(head))).unwrap_or_default()
    }

    /// "This task changed. New hand-in for round 3. Review it again.", as it bears on `action`.
    fn moved(&self, action: &str, t: &WorkCache) -> String {
        let state = t.page.as_ref().map_or("", |p| p.row.state.as_str());
        if let Some(page) = t.page.as_ref().filter(|_| state != self.state && matches!(state, "approved" | "closed")) {
            return super::page::settled(page);
        }
        match action {
            "close" => return CHECK_STAYS.into(),
            "stop" if self.state == "working" && state != self.state => return "This work has already stopped.".into(),
            _ => {}
        }
        match self.changed(t) {
            what if what.is_empty() => "This task changed. Review it again.".into(),
            what => format!("This task changed. {what} Review it again."),
        }
    }
}

/// What the owner decides on, as it stood when they were asked.
#[derive(Clone)]
pub(super) struct Held {
    pub key: TaskKey,
    pub revision: String,
    pub runs_revision: String,
    seen: Seen,
}

impl Held {
    pub(super) fn of(key: &TaskKey, t: &WorkCache) -> Self {
        Self { key: key.clone(), revision: revision(t), runs_revision: t.page.as_ref().map(|p| p.runs_revision.clone()).unwrap_or_default(), seen: Seen::of(t) }
    }

    /// How the task moved on so that `action` no longer fits it. Its computer going away is no such move.
    pub(super) fn moved(&self, action: &str, t: &WorkCache) -> Option<String> {
        let page = t.page.as_ref()?;
        let stays = action == "close" && !page.copy && page.runs_revision != self.runs_revision;
        (stays || page.revision != self.revision || !(page.copy || page.offers(action))).then(|| self.seen.moved(action, t))
    }
}

/// What the page says over its foot once a decision was called off because the task moved on.
pub(super) struct Moved {
    pub key: TaskKey,
    pub id: String,
    pub said: String,
}

pub(super) fn at(t: &WorkCache) -> At<'_> {
    t.page.as_ref().map_or(At { round: 0, revision: "" }, |p| At { round: p.row.round, revision: &p.revision })
}

pub(super) fn revision(t: &WorkCache) -> String {
    t.page.as_ref().map(|p| p.revision.clone()).unwrap_or_default()
}

/// What to do once pocketd took a change.
pub(super) enum Then {
    Nothing,
    /// Goes on to the first of `after` that still waits.
    Approved {
        said: String,
        after: Vec<TaskKey>,
    },
    /// Goes to the row beside it.
    Deleted {
        next: Option<TaskKey>,
    },
    /// What was sent goes from the draft; what was written since stays.
    SentBack {
        round: u32,
        text: String,
        notes: Vec<WorkNote>,
    },
    Commented {
        text: String,
    },
    Retried,
}

pub(super) struct Sent {
    key: TaskKey,
    request: String,
    seen: Seen,
    then: Then,
    /// The page as it was looked at when this was sent.
    visit: usize,
    /// The page was told that pocketd refused it.
    told: bool,
}

/// An answer on its way: the task goes on to the next once it no longer asks.
pub(super) struct Answered {
    pub key: TaskKey,
    pub request: String,
    pub visit: usize,
    pub after: Vec<TaskKey>,
}

/// A line that stands over the footer for a moment.
pub(super) struct Receipt {
    /// What it is of: a request's id, or what happened.
    pub of: String,
    pub text: String,
    /// Whether a check pops beside it.
    pub check: bool,
    pub n: usize,
}

/// A change as its button says it while it is on its way, and as the line for a failed one names it.
pub(super) fn named(change: &Change) -> (&'static str, &'static str) {
    match change {
        Change::Start => ("Starting…", "start this task"),
        Change::Move { .. } => ("Moving…", "move this task"),
        Change::Approve { .. } => ("Approving…", "approve this task"),
        Change::SendBack { .. } => ("Sending…", "send this back"),
        Change::Comment { .. } => ("Sending…", "send your comment"),
        Change::Stop { .. } => ("Stopping…", "stop this task"),
        Change::Close { .. } => ("Closing…", "close this task"),
        Change::Reopen => ("Reopening…", "reopen this task"),
        Change::Retry => ("Retrying…", "retry"),
        Change::Delete => ("Deleting…", "delete this task"),
        Change::Review { .. } => ("Starting…", "start the review"),
        Change::Merge { .. } => ("Merging…", "merge the pull request"),
    }
}

/// What the footer says of `change` on its way when none of its buttons does.
pub(super) fn unsaid(change: &Change, stop_in_more: bool) -> Option<&'static str> {
    let apart = match change {
        Change::Move { .. } | Change::Close { .. } | Change::Delete | Change::Review { .. } => true,
        Change::Stop { .. } => stop_in_more,
        _ => false,
    };
    apart.then(|| named(change).0)
}

/// What a change is called in the ids its state is found by.
pub(super) fn slug(change: &Change) -> &'static str {
    match change {
        Change::Start => "start",
        Change::Move { .. } => "move",
        Change::Approve { .. } => "approve",
        Change::SendBack { .. } => "send-back",
        Change::Comment { .. } => "comment",
        Change::Stop { .. } => "stop",
        Change::Close { .. } => "close",
        Change::Reopen => "reopen",
        Change::Retry => "retry",
        Change::Delete => "delete",
        Change::Review { .. } => "review",
        Change::Merge { .. } => "merge",
    }
}

/// Whether the answer to `s` was lost with the connection, and what became of it isn't known yet.
pub(super) fn lost(s: &Sending) -> bool {
    s.failed.as_ref().is_some_and(|f| f.code.is_empty())
}

/// The change on its way, or lost on it, that no other may cross; a comment crosses none.
pub(super) fn pending(t: &WorkCache) -> Option<&Change> {
    t.sending.iter().find(|s| (s.failed.is_none() || lost(s)) && !matches!(s.change, Change::Comment { .. })).map(|s| &s.change)
}

/// Whether the task as read again shows `s` was made; none where nothing in it tells.
fn made(s: &Sending, seen: &Seen, t: &WorkCache) -> Option<bool> {
    let page = t.page.as_ref()?;
    let state = page.row.state.as_str();
    let since = |on: bool, was: bool| if was { None } else { Some(on) };
    match &s.change {
        Change::Approve { .. } => since(state == "approved", seen.state == "approved"),
        Change::Close { .. } => since(state == "closed", seen.state == "closed"),
        Change::Merge { .. } => Some(page.decision.as_ref().is_some_and(|d| d.kind == "merge")).filter(|merged| *merged || seen.state == "review"),
        Change::Start => Some(state != "planned"),
        Change::Stop { .. } => Some(state != seen.state),
        Change::Reopen => Some(!matches!(state, "approved" | "closed")),
        Change::Retry => Some(state != "needs"),
        Change::Delete => Some(false),
        // Either is kept as a comment under the id it was sent with.
        Change::SendBack { .. } | Change::Comment { .. } => Some(t.comments.iter().any(|c| c.id == s.request)),
        Change::Move { .. } | Change::Review { .. } => None,
    }
}

/// "Couldn’t approve this task. No connection.", or what changed when the task had moved on.
pub(super) fn refusal(s: &Sending, seen: Option<&Seen>, t: &WorkCache) -> String {
    let Some(why) = &s.failed else { return CHECKING.into() };
    if lost(s) {
        return CHECKING.into();
    }
    if why.code != STALE {
        return format!("Couldn’t {}. {}", named(&s.change).1, why.message);
    }
    if matches!(s.change, Change::Merge { .. }) && seen.is_none_or(|seen| seen.changed(t).is_empty()) {
        return "The pull request changed. Check it again.".into();
    }
    seen.map_or_else(|| "This task changed. Review it again.".into(), |seen| seen.moved(slug(&s.change), t))
}

impl Desktop {
    /// Sends `change` for task `key`, and does `then` once pocketd took it.
    pub(super) fn act_on_task(&mut self, key: &TaskKey, change: Change, then: Then, cx: &mut Context<Self>) {
        let seen = self.agents.work.tasks.get(key).map(Seen::of).unwrap_or_default();
        let request = self.agents.work.change(&self.outbox.local, key, change);
        let visit = self.bot_screens.tasks.visit;
        self.bot_screens.tasks.moved = None;
        if !matches!(then, Then::Approved { .. } | Then::Deleted { .. }) {
            self.bot_screens.tasks.followed = Some(key.clone());
        }
        self.bot_screens.tasks.sent.push(Sent { key: key.clone(), request, seen, then, visit, told: false });
        cx.notify();
    }

    pub(super) fn seen_when_sent(&self, request: &str) -> Option<&Seen> {
        self.bot_screens.tasks.sent.iter().find(|s| s.request == request).map(|s| &s.seen)
    }

    pub(super) fn retry_change(&mut self, key: &TaskKey, request: &str, cx: &mut Context<Self>) {
        if !self.task_away(key) {
            self.agents.work.retry(&self.outbox.local, key, request);
            if let Some(s) = self.bot_screens.tasks.sent.iter_mut().find(|s| s.request == request) {
                s.told = false;
            }
        }
        cx.notify();
    }

    /// Whether nothing can be done to the task now: its computer, or this one's pocketd, can't be reached.
    pub(super) fn task_away(&self, key: &TaskKey) -> bool {
        self.bot_screens.writes.down() || self.agents.work.tasks.get(key).and_then(|t| t.page.as_ref()).is_some_and(|p| p.copy)
    }

    pub(super) fn drop_change(&mut self, key: &TaskKey, request: &str, cx: &mut Context<Self>) {
        self.agents.work.discard(key, request);
        self.bot_screens.tasks.sent.retain(|s| s.request != request);
        cx.notify();
    }

    /// Settles the changes whose answer was lost, once their task was read again: made after all, or not.
    fn reconcile_acts(&mut self) {
        let mut settled = Vec::new();
        for s in &self.bot_screens.tasks.sent {
            let Some(t) = self.agents.work.tasks.get(&s.key) else { continue };
            let reading = [Part::Page, Part::Comments].iter().any(|p| self.agents.work.reading(&s.key, p) || t.failed.contains_key(p));
            if self.agents.work.open.as_ref() != Some(&s.key) || reading || self.task_away(&s.key) {
                continue;
            }
            let sending = t.sending.iter().find(|x| x.request == s.request && lost(x));
            settled.extend(sending.and_then(|x| Some((s.key.clone(), s.request.clone(), made(x, &s.seen, t)?))));
        }
        for (key, request, made) in settled {
            let Some(t) = self.agents.work.tasks.get_mut(&key) else { continue };
            if made {
                t.sending.retain(|s| s.request != request);
            } else if let Some(s) = t.sending.iter_mut().find(|s| s.request == request) {
                s.failed = Some(Refused { code: UNMADE.into(), message: "The connection was lost.".into() });
            }
        }
    }

    /// Puts the focus on what the page says of a decision pocketd refused because the task had moved on.
    fn tell_of_refusals(&mut self, cx: &mut Context<Self>) {
        let mut told = false;
        for s in self.bot_screens.tasks.sent.iter_mut().filter(|s| !s.told && self.bot_screens.tasks.picked.as_ref() == Some(&s.key)) {
            let stale = |x: &Sending| x.request == s.request && x.failed.as_ref().is_some_and(|f| f.code == STALE);
            s.told = self.agents.work.tasks.get(&s.key).is_some_and(|t| t.sending.iter().any(stale));
            told |= s.told;
        }
        if told && self.on_tasks() && self.bot_screens.tasks.footer.editing.is_none() {
            self.bot_screens.tasks.form.in_window(cx, |d, window, cx| window.focus(&d.bot_screens.tasks.notice, cx));
        }
    }

    /// Follows up on the changes pocketd took since the last look. One it refused waits to be sent again or dropped.
    pub(super) fn settle_acts(&mut self, cx: &mut Context<Self>) {
        self.reconcile_acts();
        self.tell_of_refusals(cx);
        // The page goes away with these, so none is waited for.
        let leaves = |then: &Then| matches!(then, Then::Approved { .. } | Then::Deleted { .. });
        let waiting = |s: &Sent| {
            let left = |x: &Sending| x.request == s.request && !(x.taken && leaves(&s.then));
            self.agents.work.tasks.get(&s.key).is_some_and(|t| t.sending.iter().any(left))
        };
        let (left, done): (Vec<Sent>, Vec<Sent>) = std::mem::take(&mut self.bot_screens.tasks.sent).into_iter().partition(waiting);
        self.bot_screens.tasks.sent = left;
        for Sent { key, request, then, visit, .. } in done {
            if matches!(then, Then::Deleted { .. }) && self.store.bots.drafts.remove(&drafts::id(&key)).is_some() {
                self.save_soon(cx);
            }
            match then {
                Then::Nothing => {}
                Then::Approved { said, after } => {
                    self.show_receipt(&request, said, true, cx);
                    self.go_on(&key, &after, visit, cx);
                }
                Then::Deleted { next } if self.on_tasks() && self.bot_screens.tasks.picked.as_ref() == Some(&key) => {
                    let reading = self.bot_screens.tasks.reading;
                    self.put_task_away();
                    if let Some(next) = next.filter(|n| self.agents.work.row(n).is_some()) {
                        self.show_task(next, Some(Enter::Fade), cx);
                        self.bot_screens.tasks.reading = reading;
                    }
                }
                Then::Deleted { .. } => {}
                Then::SentBack { round, text, notes } => {
                    drafts::change(&mut self.store.bots.drafts, &key, |d| drafts::sent(d, &text, &notes));
                    self.save_soon(cx);
                    self.shut_editor_of(&key);
                    self.show_receipt(&request, format!("Sent back · Round {round}"), false, cx);
                    if self.bot_screens.tasks.picked.as_ref() == Some(&key) {
                        self.bot_screens.tasks.reader.returned = Some(Instant::now());
                    }
                }
                Then::Retried => self.show_receipt(&request, "Retry started".into(), false, cx),
                Then::Commented { text } => {
                    drafts::change(&mut self.store.bots.drafts, &key, |d| {
                        if d.comment.trim() == text {
                            d.comment.clear();
                        }
                    });
                    self.save_soon(cx);
                    self.shut_editor_of(&key);
                }
            }
        }
        for a in std::mem::take(&mut self.bot_screens.tasks.answered) {
            let Some(row) = self.agents.work.row(&a.key) else { continue };
            match row.state.as_str() {
                // Another question is left, or this answer is still on its way.
                "needs" if matches!(row.reason.as_str(), "question" | "permission") => self.bot_screens.tasks.answered.push(a),
                state if logic::goes_on(state, &a.after, &self.bot_screens.tasks.rows, &a.key) => self.go_on(&a.key, &a.after, a.visit, cx),
                _ => {}
            }
        }
    }

    /// Shows the next waiting task in place of `done`, if the page never left that one since.
    fn go_on(&mut self, done: &TaskKey, after: &[TaskKey], visit: usize, cx: &mut Context<Self>) {
        let t = &self.bot_screens.tasks;
        if !self.on_tasks() || t.picked.as_ref() != Some(done) || t.visit != visit {
            return;
        }
        match logic::advance(after, &t.rows, done) {
            Some(next) => {
                t.reveal(&next);
                let reading = t.reading;
                self.show_task(next, Some(Enter::Slide), cx);
                self.bot_screens.tasks.reading = reading;
            }
            None => {
                let reading = t.reading;
                self.put_task_away();
                let t = &mut self.bot_screens.tasks;
                (t.reading, t.ended) = (reading, reading);
                t.reader.enter(Enter::Slide);
            }
        }
        self.bot_screens.tasks.decided = Some((done.clone(), Instant::now()));
        cx.notify();
    }

    pub(super) fn show_receipt(&mut self, of: &str, text: String, check: bool, cx: &mut Context<Self>) {
        let t = &mut self.bot_screens.tasks;
        t.receipts += 1;
        let n = t.receipts;
        t.receipt = Some(Receipt { of: of.into(), text, check, n });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RECEIPT).await;
            this.update(cx, |d, cx| {
                if d.bot_screens.tasks.receipt.as_ref().is_some_and(|r| r.n == n) {
                    d.bot_screens.tasks.receipt = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Change, Held, Refused, STALE, Seen, Sending, TaskKey, WorkCache, made, pending, refusal, unsaid};
    use agents::bots::work::{WorkBranch, WorkChanges, WorkComment, WorkHandin, WorkRow, WorkTask};

    fn task(round: u32, handin: &str, head: &str) -> WorkCache {
        let page = WorkTask {
            row: WorkRow { state: "review".into(), round, ..Default::default() },
            handin: Some(WorkHandin { id: handin.into(), ..Default::default() }),
            ..Default::default()
        };
        let changes = WorkChanges { branches: vec![WorkBranch { branch: "fix/cart".into(), head: head.into(), ..Default::default() }], ..Default::default() };
        WorkCache { page: Some(page), changes: Some(changes), ..Default::default() }
    }

    fn refused(code: &str) -> Sending {
        Sending {
            request: "r".into(),
            change: Change::Approve { revision: "1".into() },
            failed: Some(Refused { code: code.into(), message: "No connection.".into() }),
            taken: false,
        }
    }

    #[test]
    fn a_change_with_no_button_in_the_footer_is_said_beside_the_others() {
        let close = Change::Close { revision: String::new(), runs_revision: String::new() };
        let moved = Change::Move { before: String::new() };
        assert_eq!([close, moved, Change::Delete].map(|c| unsaid(&c, false)), [Some("Closing…"), Some("Moving…"), Some("Deleting…")]);
        assert_eq!([Change::Start, Change::Reopen, Change::Retry].map(|c| unsaid(&c, false)), [None; 3]);
        let stop = Change::Stop { revision: String::new(), runs_revision: String::new() };
        assert_eq!([true, false].map(|in_more| unsaid(&stop, in_more)), [Some("Stopping…"), None]);
    }

    #[test]
    fn a_task_that_moved_on_says_what_moved() {
        let seen = Seen::of(&task(1, "bh_1", "c41d9aa22"));
        let said = |now: &WorkCache| refusal(&refused(STALE), Some(&seen), now);
        assert_eq!(said(&task(1, "bh_1", "c41d9aa22")), "This task changed. Review it again.");
        assert_eq!(said(&task(2, "bh_2", "c41d9aa22")), "This task changed. New hand-in for round 2. Review it again.");
        assert_eq!(said(&task(1, "bh_1", "bd20a4f11")), "This task changed. fix/cart moved to bd20a4f. Review it again.");
        let mut closed = task(1, "bh_1", "c41d9aa22");
        let page = closed.page.as_mut().unwrap();
        (page.row.state, page.row.reason) = ("closed".into(), "owner".into());
        assert!(said(&closed).starts_with("Closed by you · "));
    }

    #[test]
    fn a_decision_holds_only_for_the_task_as_it_was_shown() {
        let page = |change: fn(&mut WorkTask)| {
            let mut t = task(2, "bh_2", "c41d9aa22");
            let p = t.page.as_mut().unwrap();
            (p.revision, p.actions) = ("9f2c".into(), vec!["approve".into()]);
            change(p);
            t
        };
        let held = Held::of(&TaskKey::new("mira", "bt_1"), &page(|_| {}));
        let stops = |now: &WorkCache| held.moved("approve", now);
        assert_eq!(stops(&page(|_| {})), None);
        assert_eq!(stops(&page(|p| (p.copy, p.actions) = (true, Vec::new()))), None);
        assert_eq!(
            stops(&page(|p| (p.revision, p.row.round) = ("77ab".into(), 3))).as_deref(),
            Some("This task changed. New hand-in for round 3. Review it again.")
        );
        let ended = page(|p| (p.runs_revision, p.actions) = ("5c1".into(), vec!["approve".into(), "close".into()]));
        assert_eq!((stops(&ended), held.moved("close", &ended).as_deref()), (None, Some(super::CHECK_STAYS)));
        assert_eq!(stops(&page(|p| p.actions.clear())).as_deref(), Some("This task changed. Review it again."));
    }

    #[test]
    fn a_change_that_could_not_be_made_names_itself_and_why() {
        assert_eq!(refusal(&refused("unavailable"), None, &task(1, "a", "b")), "Couldn’t approve this task. No connection.");
    }

    #[test]
    fn a_change_whose_answer_was_lost_is_settled_by_the_task_as_read_again() {
        let seen = Seen::of(&task(1, "bh_1", "c41d9aa22"));
        let lost = |change| Sending { change, ..refused("") };
        let became = |state: &str| {
            let mut t = task(1, "bh_1", "c41d9aa22");
            t.page.as_mut().unwrap().row.state = state.into();
            t
        };
        let approve = lost(Change::Approve { revision: "1".into() });
        assert_eq!(["approved", "review", "closed"].map(|s| made(&approve, &seen, &became(s))), [Some(true), Some(false), Some(false)]);
        let mut now = became("working");
        let back = lost(Change::SendBack { revision: "1".into(), text: "Again".into(), notes: Vec::new() });
        assert_eq!(made(&back, &seen, &now), Some(false));
        now.comments = vec![WorkComment { id: "r".into(), ..Default::default() }];
        assert_eq!(made(&back, &seen, &now), Some(true));
        assert_eq!(made(&lost(Change::Move { before: String::new() }), &seen, &now), None);
        now.sending = vec![approve];
        assert!(pending(&now).is_some());
    }
}
