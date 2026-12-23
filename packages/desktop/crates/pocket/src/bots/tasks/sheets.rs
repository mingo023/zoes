//! The sheets that ask before a decision on a task: approve, merge, close, delete and a second opinion. Each holds the
//! task it was opened on, whatever the page shows by then.

use super::acts::{self, CHECK_STAYS, Held, Moved, Then};
use super::new_task::SHEET;
use super::page::{clock, note, off};
use super::{drafts, ids, logic};
use crate::bot_chat::proof::{checklist, merge_label, problem_line};
use crate::bots::keys::arrow;
use crate::bots::soul::settings::Harness;
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::modals::focus::{mark, stop};
use agents::bots::work::{Change, Part, TaskKey, WorkBranch, WorkCache, WorkCheck, WorkRun, WorkTask, WorkUnmerged};
use agents::goals::Goal;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::{StepMark, Variant};

pub(crate) enum Sheet {
    New,
    Approve {
        of: Held,
        round: u32,
        title: String,
        after: Vec<TaskKey>,
        /// The changes weren't read when it opened: it keeps a line for how that goes, so its buttons stay still.
        waits: bool,
    },
    /// `branch` is the id of the branch whose pull request it merges.
    Merge {
        of: Held,
        branch: String,
        after: Vec<TaskKey>,
    },
    /// `leaves` is what the owner was told stays.
    Close {
        of: Held,
        title: String,
        leaves: String,
    },
    Delete {
        of: Held,
        title: String,
    },
    Review {
        of: Held,
        branch: String,
        /// The agent that did the work, and the one the owner chose instead of the default; "" for none.
        did: String,
        agent: String,
        /// The focus of the chosen agent's row.
        row: FocusHandle,
        rows: ScrollHandle,
        body: ScrollHandle,
    },
    /// Closing `goal`, as it stood when asked, from `bot`'s threads.
    Goal {
        bot: String,
        goal: Goal,
    },
}

impl Sheet {
    /// The task it asks about and what it would do to it, by pocketd's name; none for a new one.
    fn asks(&self) -> Option<(&Held, &'static str)> {
        Some(match self {
            Sheet::New | Sheet::Goal { .. } => return None,
            Sheet::Approve { of, .. } => (of, "approve"),
            Sheet::Merge { of, .. } => (of, "merge"),
            Sheet::Close { of, .. } => (of, "close"),
            Sheet::Delete { of, .. } => (of, "delete"),
            Sheet::Review { of, .. } => (of, "review"),
        })
    }
}

/// How task `t` moved on under `sheet`. A sheet the owner left, `open` no more, asks nothing that could go stale.
fn moved_under(open: bool, sheet: &Sheet, t: &WorkCache) -> Option<Moved> {
    let (held, action) = sheet.asks().filter(|_| open)?;
    let stays = |now: String| matches!(sheet, Sheet::Close { leaves, .. } if *leaves != now);
    let told = t.page.as_ref().filter(|p| !p.copy).is_some_and(|p| stays(leaves(p)));
    let said = held.moved(action, t).or_else(|| told.then(|| CHECK_STAYS.to_string()))?;
    Some(Moved { key: held.key.clone(), id: format!("{action}-stale"), said })
}

/// A sheet `width` wide: its title, its body and its buttons. Only the body scrolls in a short window.
pub(crate) fn task_sheet(title: String, width: f32, body: impl IntoElement, buttons: Vec<Stateful<Div>>, window: &Window, cx: &mut Context<Desktop>) -> Div {
    sheet_frame(title.into_any_element(), width, body, in_a_row(buttons), None, window, cx)
}

pub(super) fn in_a_row(buttons: Vec<Stateful<Div>>) -> Div {
    div().flex().justify_end().gap(px(8.)).children(buttons)
}

/// The same, with a body scrolled by `over`'s handle under its layer.
pub(super) fn sheet_frame(
    title: AnyElement,
    width: f32,
    body: impl IntoElement,
    foot: Div,
    over: Option<(&ScrollHandle, Div)>,
    window: &Window,
    cx: &mut Context<Desktop>,
) -> Div {
    let most = window.viewport_size().height - px(32.);
    let (scroll, layer) = over.unzip();
    let close = stop(ui::icon_button("task-sheet-close", "x")).on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx)));
    let sheet = ui::sheet(div().w(px(width)).max_w(relative(0.94)).max_h(most).p(px(20.)).flex().flex_col().gap(px(16.)))
        .rounded(px(16.))
        .occlude()
        .group(SHEET)
        .child(
            div()
                .flex()
                .flex_none()
                .items_start()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().text_size(px(17.)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(title))
                .child(close),
        )
        // The room its fields' rings stand in, which scrolling would cut off.
        .child(div().id("task-sheet-body").m(px(-2.)).p(px(2.)).min_h_0().overflow_y_scroll().when_some(scroll, |d, s| d.track_scroll(s)).child(body))
        .child(foot.flex_none())
        .children(layer);
    div().absolute().inset_0().flex().items_center().justify_center().child(sheet)
}

/// The branch a second opinion reads.
pub(super) fn reviewed(t: &WorkCache) -> Option<&WorkBranch> {
    t.changes.as_ref()?.branches.iter().find(|b| !b.files.is_empty())
}

fn whole(id: String) -> Stateful<Div> {
    div().id(SharedString::from(id)).size_full()
}

fn said(text: impl Into<SharedString>) -> Div {
    div().text_size(px(14.)).line_height(px(21.)).text_color(TEXT_BODY).child(text.into())
}

/// What keeps the changes of `t` from the owner; none once they are read.
fn changes_state(t: &WorkCache) -> Option<&'static str> {
    match (t.failed.contains_key(&Part::Changes), &t.changes) {
        (true, _) => Some("Couldn’t load the changes."),
        (false, None) => Some("Changes are still loading."),
        (false, Some(_)) => None,
    }
}

fn column() -> Div {
    div().flex().flex_col().gap(px(8.))
}

/// How far a scrolled row moves to be whole inside `view`.
fn into_view(row: (Pixels, Pixels), view: (Pixels, Pixels)) -> Pixels {
    (view.0 - row.0).max(px(0.)) + (view.1 - row.1).min(px(0.))
}

fn wrong(check: &WorkCheck) -> Option<&'static str> {
    match check.status.as_str() {
        "failed" => Some("Failed"),
        "passed" if check.outdated => Some("Out of date"),
        "passed" => None,
        _ => Some("Not checked"),
    }
}

/// Every check of the hand-in that didn't pass on the latest commit.
fn exceptions(page: &WorkTask) -> Vec<Stateful<Div>> {
    let checks = page.handin.iter().flat_map(|h| &h.checks);
    checks
        .filter_map(|c| {
            let (word, ink) = wrong(c).map(|w| (w, if w == "Failed" { FAILED_TEXT } else { WAITING_TEXT }))?;
            let id = if c.criterion.is_empty() { ids::segment(&c.text) } else { ids::segment(&c.criterion) };
            Some(
                div()
                    .id(SharedString::from(format!("sheet-exception-{id}")))
                    .flex()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .child(div().flex_1().min_w_0().text_color(TEXT).child(c.text.clone()))
                    .child(div().flex_none().text_color(ink).child(word)),
            )
        })
        .collect()
}

pub(crate) fn cancel(cx: &mut Context<Desktop>) -> Stateful<Div> {
    stop(ui::large(ui::button("task-sheet-cancel", Variant::Ghost, None, "Cancel")))
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx)))
}

/// "3 unmerged commits will stay on fix/cart. Active runs will stop."
fn leaves(page: &WorkTask) -> String {
    let stays = |b: &WorkUnmerged| format!("{} will stay on {}.", crate::util::plural(b.unmerged as usize, "unmerged commit", "unmerged commits"), b.branch);
    let said = page.unmerged_branches.iter().map(stays).collect::<Vec<_>>().join("\n");
    match page.offers("stop") {
        true if page.unmerged_branches.len() > 1 => said + "\nActive runs will stop.",
        true => said + " Active runs will stop.",
        false => said,
    }
}

/// The agents that can give a second opinion: pocketd starts one as it starts a bot's run.
fn reviewers(offered: &[Harness]) -> Vec<&'static str> {
    offered.iter().filter(|h| h.pickable()).map(|h| h.id).collect()
}

/// The agent whose run last wrote `branch`, or the task's last where no run says.
fn author<'a>(runs: &'a [WorkRun], branch: &str) -> &'a str {
    let mut wrote = runs.iter().rev().filter(|r| r.kind != "review");
    let last = wrote.clone().next();
    wrote.find(|r| r.branch == branch).or(last).map_or("", |r| &r.agent)
}

/// The one of `all` to ask: the owner's `pick`, else another agent than `did`, which did the work, where there is one.
fn reviewer(all: &[&'static str], pick: &str, did: &str) -> &'static str {
    all.iter().find(|a| **a == pick).or(all.iter().find(|a| **a != did)).or(all.first()).copied().unwrap_or_default()
}

impl Desktop {
    fn open_sheet(&mut self, sheet: Sheet, window: &mut Window, cx: &mut Context<Self>) {
        self.bot_screens.tasks.moved = None;
        self.bot_screens.tasks.sheet = Some(sheet);
        self.open(Overlay::BotTask, window, cx);
        window.focus(&self.bot_screens.sheet_focus.cancel, cx);
    }

    pub(in crate::bots) fn open_goal_sheet(&mut self, bot: String, goal: Goal, window: &mut Window, cx: &mut Context<Self>) {
        self.open_sheet(Sheet::Goal { bot, goal }, window, cx);
    }

    /// The goal the open sheet would close, and the bot whose threads it was asked from.
    pub(in crate::bots) fn asked_goal(&self) -> Option<(String, Goal)> {
        match self.bot_screens.tasks.sheet.as_ref()? {
            Sheet::Goal { bot, goal } => Some((bot.clone(), goal.clone())),
            _ => None,
        }
    }

    pub(super) fn ask_approve(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, t)) = self.picked_task() else { return };
        let Some(page) = t.page.as_ref().filter(|p| p.offers("approve") && t.round == 0) else { return };
        let after = logic::queue_after(&self.bot_screens.tasks.rows, key);
        let waits = changes_state(t).is_some();
        let sheet = Sheet::Approve { of: Held::of(key, t), round: page.row.round, title: page.row.title.clone(), after, waits };
        self.open_sheet(sheet, window, cx);
    }

    /// Asks before merging branch `branch`'s pull request, reading it anew.
    pub(super) fn ask_merge(&mut self, branch: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, t)) = self.picked_task() else { return };
        if !t.page.as_ref().is_some_and(|p| p.offers("merge") && t.round == 0) {
            return;
        }
        let after = logic::queue_after(&self.bot_screens.tasks.rows, key);
        let key = key.clone();
        let sheet = Sheet::Merge { of: Held::of(&key, t), branch: branch.into(), after };
        self.check_pr(&key, branch, cx);
        self.open_sheet(sheet, window, cx);
    }

    fn check_pr(&mut self, key: &TaskKey, branch: &str, cx: &mut Context<Self>) {
        let part = Part::Pr(branch.into());
        if let Some(t) = self.agents.work.tasks.get_mut(key) {
            t.prs.remove(branch);
            t.failed.remove(&part);
        }
        self.agents.work.read(&self.outbox.local, key, part);
        cx.notify();
    }

    /// Reads the pull request the open sheet would merge anew.
    pub(super) fn recheck_merge(&mut self, cx: &mut Context<Self>) {
        if let Some(Sheet::Merge { of, branch, .. }) = &self.bot_screens.tasks.sheet {
            let (key, branch) = (of.key.clone(), branch.clone());
            self.check_pr(&key, &branch, cx);
        }
    }

    /// Closes the task, asking first when that leaves commits nobody merged.
    pub(super) fn ask_close_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, t)) = self.picked_task() else { return };
        let Some(page) = t.page.as_ref().filter(|p| p.offers("close")) else { return };
        let (of, title) = (Held::of(key, t), page.row.title.clone());
        if !page.unmerged_branches.is_empty() {
            let leaves = leaves(page);
            return self.open_sheet(Sheet::Close { of, title, leaves }, window, cx);
        }
        self.close_menus(cx);
        self.act_on_task(&of.key, Change::Close { revision: of.revision, runs_revision: of.runs_revision }, Then::Nothing, cx);
    }

    pub(super) fn ask_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, t)) = self.picked_task() else { return };
        let Some(page) = t.page.as_ref().filter(|p| p.offers("delete")) else { return };
        let sheet = Sheet::Delete { of: Held::of(key, t), title: page.row.title.clone() };
        self.open_sheet(sheet, window, cx);
    }

    /// The agents on the task's own computer that can give a second opinion.
    fn reviewers_of(&self, key: &TaskKey) -> Vec<&'static str> {
        self.agents.work.row(key).map(|r| reviewers(self.bot_choices().available(&r.host))).unwrap_or_default()
    }

    /// Asks a linked computer which agents it has, unless it said: nothing else does once it is set up.
    pub(super) fn read_agents_of(&self, key: &TaskKey) {
        if let Some(row) = self.agents.work.row(key).filter(|r| !r.host.is_empty() && !self.agents.host_providers.contains_key(&r.host)) {
            self.outbox.host_providers_fresh(&row.host);
        }
    }

    pub(super) fn ask_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, t)) = self.picked_task() else { return };
        let Some(page) = t.page.as_ref().filter(|p| p.offers("review")) else { return };
        let Some(branch) = reviewed(t) else { return };
        let did = author(&page.runs, &branch.branch).to_string();
        let (row, any) = (cx.focus_handle(), !self.reviewers_of(key).is_empty());
        let sheet = Sheet::Review {
            of: Held::of(key, t),
            branch: branch.id.clone(),
            did,
            agent: String::new(),
            row: row.clone(),
            rows: ScrollHandle::new(),
            body: ScrollHandle::new(),
        };
        self.read_agents_of(key);
        self.open_sheet(sheet, window, cx);
        if any {
            window.focus(&row, cx);
        }
    }

    /// What moved on under the open sheet, and the action that no longer fits: the task itself, or what its owner was told.
    fn sheet_moved(&self) -> Option<Moved> {
        let sheet = self.bot_screens.tasks.sheet.as_ref()?;
        let (held, _) = sheet.asks()?;
        let t = self.agents.work.tasks.get(&held.key).filter(|t| !t.gone)?;
        moved_under(self.overlay == Some(Overlay::BotTask), sheet, t)
    }

    /// Shuts a sheet whose task moved on, and says on the page what did.
    pub(super) fn drop_moved_sheet(&mut self, cx: &mut Context<Self>) {
        let Some(moved) = self.sheet_moved() else { return };
        (self.bot_screens.tasks.sheet, self.bot_screens.tasks.moved) = (None, Some(moved));
        self.bot_screens.tasks.form.in_window(cx, |d, window, cx| {
            if d.overlay == Some(Overlay::BotTask) && d.bot_screens.tasks.sheet.is_none() {
                d.close_overlay(window, cx);
            }
            window.focus(&d.bot_screens.tasks.notice, cx);
        });
    }

    /// Moves the focus off a button that went dim with its computer, onto the line that says so.
    pub(super) fn heed_offline_sheet(&mut self, cx: &mut Context<Self>) {
        if self.bot_screens.tasks.sheet.as_ref().is_none_or(|s| self.sheet_offline(s).is_none()) {
            return;
        }
        self.bot_screens.tasks.form.in_window(cx, |d, window, cx| {
            let f = &d.bot_screens.sheet_focus;
            if f.confirm.is_focused(window) {
                window.focus(&f.notice, cx);
            }
        });
    }

    /// The task of `sheet` while only its computer's last word on it is here.
    fn sheet_offline(&self, sheet: &Sheet) -> Option<&WorkTask> {
        let (held, _) = sheet.asks()?;
        self.agents.work.tasks.get(&held.key)?.page.as_ref().filter(|p| p.copy)
    }

    /// Does what the open sheet asked about, unless the task moved on under it.
    fn confirm_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((held, action)) = self.bot_screens.tasks.sheet.as_ref().and_then(Sheet::asks) else { return };
        if self.sheet_moved().is_some() {
            return self.drop_moved_sheet(cx);
        }
        if !self.agents.work.tasks.get(&held.key).and_then(|t| t.page.as_ref()).is_some_and(|p| p.offers(action)) || self.bot_screens.writes.down() {
            return cx.notify();
        }
        let sheet = self.bot_screens.tasks.sheet.take();
        self.close_overlay(window, cx);
        let Some(sheet) = sheet else { return };
        match sheet {
            Sheet::New | Sheet::Goal { .. } => {}
            Sheet::Approve { of: Held { key, revision, .. }, title, after, .. } => {
                self.act_on_task(&key, Change::Approve { revision }, Then::Approved { said: format!("Approved · {title}"), after }, cx);
            }
            Sheet::Merge { of: Held { key, revision, .. }, branch, after } => {
                let Some(t) = self.agents.work.tasks.get(&key) else { return };
                let Some((p, pr)) = t.prs.get(&branch).and_then(|p| Some((p, p.pr.as_ref()?))) else { return };
                let review = t.page.as_ref().filter(|p| p.row.state == "review");
                let then = review.map_or(Then::Nothing, |p| Then::Approved { said: format!("Merged and approved · {}", p.row.title), after });
                let change = Change::Merge { revision, branch, number: pr.number, proof_revision: p.revision.clone() };
                self.act_on_task(&key, change, then, cx);
            }
            Sheet::Close { of: Held { key, revision, runs_revision, .. }, .. } => {
                self.act_on_task(&key, Change::Close { revision, runs_revision }, Then::Nothing, cx)
            }
            Sheet::Delete { of: Held { key, .. }, .. } => {
                let rows = &self.bot_screens.tasks.rows;
                let next = [true, false].into_iter().find_map(|forward| logic::beside(rows, Some(&key), forward));
                self.act_on_task(&key, Change::Delete, Then::Deleted { next }, cx);
            }
            Sheet::Review { of: Held { key, .. }, branch, did, agent, .. } => {
                let agent = reviewer(&self.reviewers_of(&key), &agent, &did).to_string();
                self.act_on_task(&key, Change::Review { branch, agent }, Then::Nothing, cx)
            }
        }
    }

    fn confirm_button(&self, v: Variant, label: impl Into<SharedString>, ready: bool, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let b = ui::large(ui::button("task-sheet-confirm", v, None, label.into()));
        let b = self.bot_screens.sheet_focus.confirm(b, ready, window);
        if ready { b.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.confirm_task(window, cx))) } else { b }
    }

    fn cancel_sheet(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        self.bot_screens.sheet_focus.cancel(cancel(cx), window)
    }

    pub(crate) fn task_sheet_view(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(sheet) = &self.bot_screens.tasks.sheet else { return div() };
        let subject = sheet.asks().map(|(held, action)| {
            let host = self.agents.work.row(&held.key).map(|r| r.host.clone()).unwrap_or_default();
            (action, format!("sheet-subject-{}-{}-{}", ids::host_id(&host), held.key.bot, held.key.task))
        });
        let sheet = self.task_sheet_of(window, cx);
        match subject {
            // `task-sheet-close` is the × button's.
            Some((action, of)) => div()
                .absolute()
                .inset_0()
                .child(whole(if action == "close" { "task-sheet-close-task".into() } else { format!("task-sheet-{action}") }).child(whole(of).child(sheet))),
            None => {
                let id = if self.asked_goal().is_some() { "goal-close-sheet" } else { "task-sheet-new" };
                div().absolute().inset_0().child(whole(id.into()).child(sheet))
            }
        }
    }

    fn task_sheet_of(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(sheet) = &self.bot_screens.tasks.sheet else { return div() };
        let copy = self.sheet_offline(sheet);
        let fits = copy.is_none() && !self.bot_screens.writes.down();
        let offline = copy.map(|p| self.sheet_offline_note(p, cx));
        let cancel = self.cancel_sheet(window, cx);
        let task = |key: &TaskKey| self.agents.work.tasks.get(key).filter(|t| !t.gone);
        match sheet {
            Sheet::New => self.new_task_view(window, cx),
            Sheet::Goal { bot, goal } => self.close_goal_sheet(bot, goal, window, cx),
            Sheet::Approve { of, round, title, waits, .. } => {
                let key = &of.key;
                let Some(t) = task(key) else { return self.removed(window, cx) };
                let wrong = t.page.as_ref().map(exceptions).unwrap_or_default();
                let unsent = drafts::unsent(&self.task_draft(key));
                let body = column()
                    .child(said(format!("This accepts round {round}. Your files, branch and pull request stay as they are.")))
                    .when(*waits, |d| d.child(said(changes_state(t).unwrap_or("Changes loaded.")).id("approve-changes-status")))
                    .when(!wrong.is_empty(), |d| d.child(div().pt(px(4.)).flex().flex_col().gap(px(6.)).children(wrong)))
                    .when(unsent, |d| d.child(said("Your notes won’t be sent.").text_color(WAITING_TEXT)))
                    .children(offline);
                let go = self.confirm_button(Variant::Primary, "Approve", fits && acts::pending(t).is_none(), window, cx);
                task_sheet(format!("Approve ‘{title}’?"), 440., body, vec![cancel, go], window, cx)
            }
            Sheet::Merge { of, branch, .. } => {
                let key = &of.key;
                let Some(t) = task(key) else { return self.removed(window, cx) };
                self.merge_sheet(key, t, branch, offline, window, cx)
            }
            Sheet::Close { of, title, .. } => {
                let Some(page) = task(&of.key).and_then(|t| t.page.as_ref()) else { return self.removed(window, cx) };
                let go = self.confirm_button(Variant::Primary, "Close task", fits, window, cx);
                task_sheet(format!("Close ‘{title}’?"), 440., column().child(said(leaves(page))).children(offline), vec![cancel, go], window, cx)
            }
            Sheet::Delete { of, title } => {
                if task(&of.key).is_none() {
                    return self.removed(window, cx);
                }
                let go = self.confirm_button(Variant::Danger, "Delete task", fits, window, cx);
                let body = said("This deletes the task, proof and comments. Your branch, worktree and pull request stay. You can’t undo this.");
                task_sheet(format!("Delete ‘{title}’?"), 440., column().child(body).children(offline), vec![cancel, go], window, cx)
            }
            Sheet::Review { of, branch, did, agent, row, rows: lines, body: scroll } => {
                let Some(t) = task(&of.key) else { return self.removed(window, cx) };
                let at = t.changes.iter().flat_map(|c| &c.branches).find(|b| b.id == *branch);
                let all = self.reviewers_of(&of.key);
                let ready = !all.is_empty();
                let rows = self.reviewer_rows(&all, reviewer(&all, agent, did), row, lines, window, cx);
                let what = at.map(|b| format!("Read-only review of {} at {}.", b.branch, logic::short(&b.head))).unwrap_or_default();
                let body = if ready { column().child(said(what)).child(rows) } else { column().child(said("No agent available for read-only review.")) };
                let body = body.children(offline);
                let go = self.confirm_button(Variant::Primary, "Start review", ready && fits, window, cx);
                sheet_frame("Second opinion".into_any_element(), 420., body, in_a_row(vec![cancel, go]), Some((scroll, div().absolute())), window, cx)
            }
        }
    }

    /// The agents to choose from: one stop, where the arrows choose the one beside.
    fn reviewer_rows(
        &self,
        all: &[&'static str],
        agent: &str,
        focus: &FocusHandle,
        lines: &ScrollHandle,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let at = all.iter().position(|a| *a == agent).unwrap_or_default();
        let rows = all.iter().enumerate().map(|(i, &id)| {
            let on = at == i;
            let row = ui::menu_pick(SharedString::from(format!("task-reviewer-{id}")), provider_icon(id, 14., TEXT), provider_name(id), on)
                .role(Role::RadioButton)
                .aria_label(provider_name(id))
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.choose_reviewer(id, window, cx)));
            match on {
                true => stop(row).track_focus(focus).when(focus.is_focused(window), |d| d.child(mark("focused"))),
                false => row,
            }
        });
        let (rows, all) = (rows.collect::<Vec<_>>(), all.to_vec());
        column().id("task-reviewers").track_scroll(lines).role(Role::RadioGroup).aria_label("Agent").children(rows).on_key_down(cx.listener(
            move |this, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.modifiers.modified() {
                    return;
                }
                if let Some(to) = arrow(&ev.keystroke.key, at, all.len()) {
                    cx.stop_propagation();
                    this.choose_reviewer(all[to], window, cx);
                    this.reveal_reviewer(to);
                }
            },
        ))
    }

    fn choose_reviewer(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Sheet::Review { agent, row, .. }) = &mut self.bot_screens.tasks.sheet {
            *agent = id.into();
            window.focus(row, cx);
        }
        cx.notify();
    }

    fn reveal_reviewer(&self, ix: usize) {
        let Some(Sheet::Review { rows, body, .. }) = &self.bot_screens.tasks.sheet else { return };
        if let Some(row) = rows.bounds_for_item(ix) {
            let by = into_view((row.top(), row.bottom()), (body.bounds().top(), body.bounds().bottom()));
            body.set_offset(body.offset() + point(px(0.), by));
        }
    }

    fn removed(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        task_sheet("This task was removed.".into(), 440., div(), vec![self.cancel_sheet(window, cx)], window, cx)
    }

    /// Why the sheet can't go on while the task's computer is away, and what reconnects it.
    fn sheet_offline_note(&self, page: &WorkTask, cx: &mut Context<Self>) -> Stateful<Div> {
        let updated = (page.updated_at > 0).then(|| note(format!("Last updated {}", clock(page.updated_at))));
        let text = div().flex_1().min_w_0().child(note(self.host_said(&page.row.host)).text_color(TEXT_BODY)).children(updated);
        div()
            .id("sheet-offline")
            .track_focus(&self.bot_screens.sheet_focus.notice)
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(8.))
            .bg(FILL_2)
            .child(text)
            .child(self.host_retry_button("task-host-retry", &page.row.host, cx))
    }

    fn merge_sheet(&self, key: &TaskKey, t: &WorkCache, branch: &str, offline: Option<Stateful<Div>>, window: &Window, cx: &mut Context<Self>) -> Div {
        let (k, b) = (key.clone(), branch.to_string());
        // Never the button that merges in another guise: a second Return on it would merge.
        let again = stop(ui::large(ui::button("task-merge-retry", Variant::Secondary, None, "Retry")));
        let again = if offline.is_some() {
            off(again)
        } else {
            again.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                window.focus(&this.bot_screens.sheet_focus.cancel, cx);
                this.check_pr(&k, &b, cx);
            }))
        };
        let cancel = self.cancel_sheet(window, cx);
        let failed = t.failed.get(&Part::Pr(branch.into()));
        let checked = t.prs.get(branch);
        let Some((p, pr)) = checked.and_then(|p| Some((p, p.pr.as_ref()?))).filter(|(p, _)| p.problem.is_empty()) else {
            let why = match (failed, checked) {
                (Some(f), _) => format!("Couldn’t update the pull request. {}", f.message),
                (_, Some(p)) => problem_line(&p.problem).to_string(),
                _ => {
                    return task_sheet(
                        "Merge pull request".into(),
                        440.,
                        column().child(said("Checking pull request…")).children(offline),
                        vec![cancel, self.confirm_button(Variant::Primary, "Merge", false, window, cx)],
                        window,
                        cx,
                    );
                }
            };
            return task_sheet("Merge pull request".into(), 440., column().child(said(why)).children(offline), vec![cancel, again], window, cx);
        };
        let bot = self.bot_named(&key.bot).0;
        let review = t.page.as_ref().filter(|p| p.row.state == "review");
        let warnings = checklist(p, &bot).into_iter().filter(|(m, _)| *m != StepMark::Done).map(|(m, text)| {
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .child(div().h(px(19.)).flex().items_center().child(ui::step_mark(m, 14.)))
                .child(note(text).flex_1().min_w_0().text_color(TEXT))
        });
        let wrong = review.map(exceptions).unwrap_or_default();
        let ready = p.gate == "ready" && !p.revision.is_empty();
        let fits = offline.is_none() && !self.bot_screens.writes.down();
        let body = column()
            .child(said(format!("Squash {}#{} at {} into {}. This can’t be undone from Zoes.", pr.repo, pr.number, logic::short(&p.commit), pr.base)))
            .when(review.is_some(), |d| d.child(said("This also approves the task.")))
            .child(div().pt(px(4.)).flex().flex_col().gap(px(6.)).children(warnings).children(wrong))
            .when(!ready, |d| d.child(said("GitHub won’t merge this yet.").text_color(WAITING_TEXT)))
            .children(offline);
        let label = match (review, p.flags.is_empty()) {
            (Some(_), _) => "Merge and approve",
            (None, true) => "Merge pull request",
            _ => merge_label(p),
        };
        let go = if ready { self.confirm_button(Variant::Primary, label, fits && acts::pending(t).is_none(), window, cx) } else { again };
        task_sheet(format!("Merge PR #{}?", pr.number), 440., body, vec![cancel, go], window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Harness, Held, Part, Sheet, TaskKey, WorkCache, WorkCheck, WorkRun, WorkTask, WorkUnmerged, author, changes_state, into_view, leaves, moved_under,
        reviewer, reviewers, wrong,
    };
    use crate::bots::soul::settings::{Choice, Computer};
    use crate::modals::bot_fields::Choices;
    use gpui_kit::px;

    #[test]
    fn only_a_sheet_still_open_goes_stale_when_its_task_moves_on() {
        let task = |revision: &str| {
            let actions = vec!["approve".to_string(), "close".to_string()];
            WorkCache { page: Some(WorkTask { revision: revision.into(), actions, ..Default::default() }), ..Default::default() }
        };
        let of = Held::of(&TaskKey::new("mira", "bt_1"), &task("9f2c"));
        let approve = Sheet::Approve { of: of.clone(), round: 2, title: "Cart".into(), after: Vec::new(), waits: false };
        let close = Sheet::Close { of, title: "Cart".into(), leaves: String::new() };
        let said = |open, sheet: &Sheet, revision| moved_under(open, sheet, &task(revision)).map(|m| m.id);
        assert_eq!(said(true, &approve, "77ab").as_deref(), Some("approve-stale"));
        assert_eq!(said(true, &close, "77ab").as_deref(), Some("close-stale"));
        assert_eq!(said(true, &approve, "9f2c"), None);
        assert_eq!((said(false, &approve, "77ab"), said(false, &close, "77ab")), (None, None));
    }

    #[test]
    fn approving_says_when_the_changes_are_not_there_to_see() {
        let mut t = WorkCache::default();
        assert_eq!(changes_state(&t), Some("Changes are still loading."));
        t.failed.insert(Part::Changes, Default::default());
        assert_eq!(changes_state(&t), Some("Couldn’t load the changes."));
        t.failed.clear();
        t.changes = Some(Default::default());
        assert_eq!(changes_state(&t), None);
    }

    #[test]
    fn a_row_out_of_sight_moves_just_far_enough_to_be_whole() {
        let by = |top: f32| into_view((px(top), px(top + 30.)), (px(100.), px(200.)));
        assert_eq!([80., 100., 170., 190.].map(by), [px(20.), px(0.), px(0.), px(-20.)]);
    }

    #[test]
    fn a_check_that_passed_on_older_code_is_still_named() {
        let check = |status: &str, outdated| WorkCheck { status: status.into(), outdated, ..Default::default() };
        let said = [check("passed", false), check("passed", true), check("failed", true), check("unchecked", false)];
        assert_eq!(said.each_ref().map(wrong), [None, Some("Out of date"), Some("Failed"), Some("Not checked")]);
    }

    #[test]
    fn closing_says_where_unmerged_commits_stay() {
        let branch = |name: &str, unmerged| WorkUnmerged { branch: name.into(), unmerged };
        let on = |unmerged_branches, actions: &[&str]| WorkTask {
            unmerged_branches,
            actions: actions.iter().map(|a| a.to_string()).collect(),
            ..Default::default()
        };
        assert_eq!(leaves(&on(vec![branch("fix/cart", 1)], &[])), "1 unmerged commit will stay on fix/cart.");
        assert_eq!(leaves(&on(vec![branch("fix/cart", 3)], &["stop"])), "3 unmerged commits will stay on fix/cart. Active runs will stop.");
        let two = vec![branch("a", 2), branch("b", 1)];
        assert_eq!(leaves(&on(two, &["stop"])), "2 unmerged commits will stay on a.\n1 unmerged commit will stay on b.\nActive runs will stop.");
    }

    #[test]
    fn a_second_opinion_comes_from_another_agent_that_can_run_a_bot() {
        let agent = |id, runs_bots, installed| Harness { id, runs_bots, installed, ..Default::default() };
        let picks = |offered: &[Harness], did: &str| {
            let all = reviewers(offered);
            (reviewer(&all, "", did), all)
        };
        let both = [agent("claude", true, true), agent("codex", true, true)];
        assert_eq!(picks(&both, "claude"), ("codex", vec!["claude", "codex"]));
        assert_eq!(picks(&both, "codex"), ("claude", vec!["claude", "codex"]));
        assert_eq!(reviewer(&reviewers(&both), "claude", "claude"), "claude", "the owner's pick stays");
        let author_only = [agent("claude", true, true), agent("codex", true, false)];
        assert_eq!(picks(&author_only, "claude"), ("claude", vec!["claude"]));
        assert_eq!(picks(&[agent("claude", true, false)], "claude"), ("", vec![]));
        let no_bots = [agent("claude", true, true), agent("cursor", false, true)];
        assert_eq!(picks(&no_bots, "claude"), ("claude", vec!["claude"]));
    }

    #[test]
    fn a_task_on_a_linked_computer_is_reviewed_by_an_agent_installed_there() {
        let agent = |id, installed| Harness { id, runs_bots: true, installed, ..Default::default() };
        let choices = Choices {
            computers: vec![Choice { computer: Computer { id: "studio".into(), name: "Studio".into() }, state: Some("Online") }],
            harnesses: vec![agent("claude", true), agent("codex", false)],
            remote: [("studio".into(), vec![agent("claude", true), agent("codex", true)])].into(),
        };
        assert_eq!(reviewers(choices.available("")), ["claude"]);
        let there = reviewers(choices.available("studio"));
        assert_eq!((reviewer(&there, "", "claude"), there.len()), ("codex", 2));
    }

    #[test]
    fn the_author_is_who_last_wrote_the_branch_under_review() {
        let run = |kind: &str, agent: &str, branch: &str| WorkRun { kind: kind.into(), agent: agent.into(), branch: branch.into(), ..Default::default() };
        let runs = [run("worker", "claude", "fix/cart"), run("worker", "codex", "fix/cart-api"), run("review", "pi", "fix/cart")];
        assert_eq!([author(&runs, "fix/cart"), author(&runs, "fix/cart-api"), author(&runs, "gone"), author(&[], "x")], ["claude", "codex", "codex", ""]);
    }
}
