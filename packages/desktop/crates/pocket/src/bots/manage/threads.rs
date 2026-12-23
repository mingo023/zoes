//! Threads: each goal with what it waits on, its criteria and its workers, and the conversations of none. Where the bot
//! has tasks, only what no task shows: hand-offs from before there were any, and goals left open by one closed.

use super::logic::{Asked, Group};
use super::pages::Page;
use super::{STACKED, failed_line, line, record};
use crate::bot_chat::pixels::worker_mark;
use crate::bots::tasks::{cancel, off, small, task_sheet};
use crate::bots::waited_too_long;
use crate::bots::writes::Write;
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use agents::bots::BotInfo;
use agents::bots::work::TaskKey;
use agents::delegations::Delegation;
use agents::goals::{Criterion, Entry, Goal, Standing, by_goal};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use std::time::Instant;
use theme::*;
use ui::{StepMark, Variant, step_mark};

/// What the page knows of the threads it shows.
#[derive(Default)]
pub(super) struct Reads {
    /// The home chats whose threads came.
    heard: HashSet<String>,
    asked: Asked,
    /// The goal that changed under the owner's Close.
    moved: Option<String>,
}

impl Reads {
    pub(super) fn came(&mut self, chat: &str) {
        self.heard.insert(chat.to_string());
    }
}

#[derive(Debug, PartialEq)]
enum Row<'a> {
    Goal(&'a Goal),
    /// What an open goal waits on.
    Facts(&'a Goal),
    /// Close goal, where the page is too narrow to have it beside the title.
    Close(&'a Goal),
    Head(&'a Goal, &'static str),
    Check(&'a Goal, usize),
    /// A conversation, of the goal over it or of none.
    Thread(&'a Delegation, bool),
}

/// Which row it is, whatever it now says.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum RowId {
    Goal(String),
    Facts(String),
    Close(String),
    Head(String, &'static str),
    Check(String, usize),
    Thread(String),
}

impl Row<'_> {
    fn id(&self) -> RowId {
        match self {
            Row::Goal(g) => RowId::Goal(g.id.clone()),
            Row::Facts(g) => RowId::Facts(g.id.clone()),
            Row::Close(g) => RowId::Close(g.id.clone()),
            Row::Head(g, what) => RowId::Head(g.id.clone(), what),
            Row::Check(g, i) => RowId::Check(g.id.clone(), *i),
            Row::Thread(d, _) => RowId::Thread(d.task_id.clone()),
        }
    }

    /// Whether the owner can do something on it.
    fn stops(&self, stacked: bool) -> bool {
        match self {
            Row::Goal(g) => g.open() && !stacked,
            Row::Close(_) | Row::Thread(..) => true,
            Row::Facts(_) | Row::Head(..) | Row::Check(..) => false,
        }
    }

    /// Whether a line parts it from `before`: each goal stands apart, and conversations of none stand together.
    fn parted(&self, before: Option<&Row>) -> bool {
        match (self, before) {
            (_, None) => false,
            (Row::Goal(_), _) => true,
            (Row::Thread(_, false), Some(before)) => !matches!(before, Row::Thread(_, false)),
            _ => false,
        }
    }
}

/// The rows of `threads`, newest first.
fn rows<'a>(threads: &[&'a Delegation], stacked: bool) -> Vec<Row<'a>> {
    let mut out = Vec::new();
    for entry in by_goal(threads).into_iter().rev() {
        match entry {
            Entry::Task(d) => out.push(Row::Thread(d, false)),
            Entry::Goal { goal, tasks } => {
                out.push(Row::Goal(goal));
                if goal.open() && [&goal.needs_you, &goal.blocker, &goal.next].iter().any(|s| !s.is_empty()) {
                    out.push(Row::Facts(goal));
                }
                out.extend((goal.open() && stacked).then_some(Row::Close(goal)));
                out.extend((!goal.criteria.is_empty()).then_some(Row::Head(goal, "Criteria")));
                out.extend((0..goal.criteria.len()).map(|i| Row::Check(goal, i)));
                out.push(Row::Head(goal, "Workers"));
                out.extend(tasks.into_iter().rev().map(|d| Row::Thread(d, true)));
            }
        }
    }
    out
}

/// The task of `d` while its goal is open: only that task's state says whether the goal is still reachable there.
fn goal_task(d: &Delegation) -> Option<&str> {
    (!d.bot_task.is_empty() && d.goal.as_ref().is_some_and(|g| g.open())).then_some(d.bot_task.as_str())
}

/// Whether a bot with tasks shows thread `d` here. An old goal stays open when its task is imported as closed.
fn without_task(d: &Delegation, closed: impl Fn(&str) -> bool) -> bool {
    d.bot_task.is_empty() || goal_task(d).is_some_and(closed)
}

fn mark(s: Standing) -> StepMark {
    match s {
        Standing::Met => StepMark::Done,
        Standing::Failed => StepMark::Failed,
        Standing::Unverified | Standing::Claimed | Standing::Stale => StepMark::Look,
        Standing::Unchecked => StepMark::Next,
    }
}

fn standing_word(s: Standing) -> &'static str {
    match s {
        Standing::Met => "Passed",
        Standing::Failed => "Failed",
        Standing::Stale => "Out of date",
        Standing::Claimed => "A worker reported this. Not checked.",
        Standing::Unverified | Standing::Unchecked => "Not checked",
    }
}

/// Where a criterion stands and what says so: what was run and seen, or why it couldn't be, at which commit, and how it
/// stood before.
fn evidence(c: &Criterion) -> String {
    let standing = c.standing();
    let word = standing_word(standing);
    let told = match standing {
        Standing::Unchecked => vec![],
        Standing::Unverified => vec![&c.reason, &c.next],
        _ => vec![&c.how, &c.evidence],
    };
    let mut parts: Vec<String> = told.into_iter().filter(|s| !s.trim().is_empty()).cloned().collect();
    if c.claim && matches!(standing, Standing::Met | Standing::Failed) {
        parts.insert(0, "A worker says so".into());
    }
    if !c.revision.is_empty() {
        parts.push(format!("at {}", c.revision.get(..7).unwrap_or(&c.revision)));
    }
    if !c.previous.is_empty() && c.previous != c.status {
        parts.push(format!("was {}", c.previous));
    }
    let gap = if parts.is_empty() || word.ends_with('.') { " " } else { " · " };
    format!("{word}{gap}{}", parts.join(" · ")).trim_end().to_string()
}

/// How a goal stands, in parts that wrap between each other.
fn state_parts(goal: &Goal) -> Vec<String> {
    let state = match goal.state.as_str() {
        "done" => "Done",
        "closed" => "Closed",
        _ => "Open",
    };
    let mut parts = vec![state.to_owned()];
    parts.extend(goal.progress());
    if goal.retries > 0 {
        parts.push(format!("Retries {}/{}", goal.attempts, goal.retries));
    }
    parts
}

/// The bot a goal was handed to, by name, when another bot than the one shown answers for it.
fn handed_to(goal: &Goal, shown: &str, name_of: impl Fn(&str) -> Option<String>) -> Option<String> {
    (!goal.owner.is_empty() && goal.owner != shown).then(|| name_of(&goal.owner).unwrap_or_else(|| goal.owner.clone()))
}

/// Whether the goal is no longer the one the owner was asked about.
fn changed(asked: &Goal, now: Option<&Goal>) -> bool {
    now.is_none_or(|g| !g.open() || g.owner != asked.owner)
}

/// Whether a thread's conversation can't be read any more, its computer being there to say so.
fn unreadable(d: &Delegation, listed: bool, reachable: bool) -> bool {
    reachable && !listed && !d.child_id.is_empty() && d.phase().settled()
}

fn goal_key(goal: &str) -> String {
    format!("goal-{goal}")
}

fn full(text: &str) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = SharedString::from(text.to_string());
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// A line of one weight, 12 on 17.
fn small_text(text: impl Into<SharedString>) -> Div {
    div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(text.into())
}

fn text(said: impl Into<SharedString>) -> Div {
    div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT).child(said.into())
}

/// What stands under a goal's title, in line with it.
fn under(d: Div) -> Div {
    d.pl(px(34.)).pr(px(10.))
}

impl Desktop {
    pub(super) fn threads_without_task(&self, bot: &BotInfo) -> Vec<&Delegation> {
        let mut threads = self.thread_list(bot);
        if self.has_tasks(bot) {
            let closed = |task: &str| self.agents.work.row(&TaskKey::new(&bot.id, task)).is_some_and(|r| r.state == "closed");
            threads.retain(|d| without_task(d, closed));
        }
        threads
    }

    /// Reads the tasks whose state says whether their open goal shows here.
    pub(super) fn read_goal_tasks(&mut self, bot: &BotInfo) {
        if self.has_tasks(bot) {
            let tasks: Vec<_> = self.thread_list(bot).into_iter().filter_map(goal_task).map(|t| TaskKey::new(&bot.id, t)).collect();
            for key in &tasks {
                self.agents.work.card(&self.outbox.local, key);
            }
        }
    }

    /// Asks for the bot's threads, unless they came.
    fn read_threads(&mut self, bot: &BotInfo, cx: &mut Context<Self>) {
        let chat = self.live_chat(bot).filter(|_| self.bot_here(bot));
        let reads = &mut self.bot_screens.manage.reads;
        if reads.asked.wait_on(chat.as_deref().filter(|c| !reads.heard.contains(*c)), Instant::now()) {
            cx.spawn(async |this, cx| {
                cx.background_executor().timer(crate::bots::LIST_WAIT).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        reads.asked.send(|chat| {
            self.outbox.delegations(chat);
            true
        });
    }

    /// What the page says in place of any thread.
    fn no_threads(&self, cx: &mut Context<Self>) -> Div {
        let asked = &self.bot_screens.manage.reads.asked;
        if waited_too_long(asked.since, Instant::now()) {
            let again = cx.listener(|this, _: &ClickEvent, _, cx| {
                this.bot_screens.manage.reads.asked = Default::default();
                cx.notify();
            });
            return failed_line("Couldn’t load threads.", small("threads-retry", Variant::Secondary, None, "Retry").on_click(again));
        }
        line(if asked.since.is_some() { "Loading threads…" } else { "No threads yet" })
    }

    pub(super) fn threads_page(&mut self, bot: &BotInfo, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.settle_new_thread(window, cx);
        if !self.threads_offered(bot) {
            self.leave_page(window, cx);
        }
        self.read_threads(bot, cx);
        let new = small("manage-new-thread", Variant::Secondary, Some("plus"), "New thread");
        let open = cx.listener(|this, _: &ClickEvent, window, cx| this.open(Overlay::NewThread, window, cx));
        let new = if self.bot_here(bot) { new.on_click(open) } else { off(new) };
        let new = (!self.has_tasks(bot)).then_some(new);
        let away = self.manage_offline().or_else(|| self.machine_note(bot));
        let stacked = self.home_width() < STACKED;
        let threads = self.threads_without_task(bot);
        let rows_now = rows(&threads, stacked);
        let ids: Vec<RowId> = rows_now.iter().map(Row::id).collect();
        let stops = rows_now.iter().enumerate().filter(|(_, r)| r.stops(stacked)).map(|(i, _)| i).collect();
        let none = ids.is_empty();
        self.bot_screens.manage.threads.lay(ids);
        if none {
            let said = self.no_threads(cx);
            return self.page_frame(Page::Threads, new, away, self.manage_column().child(said), cx);
        }
        let shown = bot.clone();
        let draw = cx.processor(move |this: &mut Self, i: usize, _, cx| {
            let threads = this.threads_without_task(&shown);
            let rows = rows(&threads, stacked);
            let Some(row) = rows.get(i) else { return Empty.into_any_element() };
            let parted = row.parted(i.checked_sub(1).and_then(|i| rows.get(i)));
            let rule = parted.then(|| div().my(px(12.)).h(px(1.)).bg(SEPARATOR));
            let row = this.thread_row(&shown, i, row, stacked, cx);
            this.in_column(div().children(rule).child(row)).into_any_element()
        });
        let list = self.bot_screens.manage.threads.view(stops, draw);
        self.page_frame(Page::Threads, new, away, list, cx)
    }

    fn thread_row(&self, bot: &BotInfo, i: usize, row: &Row, stacked: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        match row {
            Row::Goal(goal) => self.goal_row(i, bot, goal, stacked, cx),
            Row::Facts(goal) => {
                under(div()).pt(px(8.)).flex().flex_col().gap(px(4.)).id(record(Group::Activity, "goal-facts-", &goal.id)).children(facts(goal))
            }
            Row::Close(goal) => {
                let id = record(Group::Activity, "goal-act-", &goal.id);
                under(div()).pt(px(8.)).flex().id(id).child(self.close_goal_button(i, bot, goal, cx))
            }
            Row::Head(goal, what) => {
                let head = under(small_text(*what)).font_weight(FontWeight::MEDIUM).pt(px(12.)).pb(px(4.));
                head.id(record(Group::Activity, &format!("goal-{}-", what.to_lowercase()), &goal.id))
            }
            Row::Check(goal, n) => {
                let c = &goal.criteria[*n];
                let mark = div().h(px(19.)).flex().flex_none().items_center().child(step_mark(mark(c.standing()), 14.));
                let said = div().flex_1().min_w_0().child(text(c.text.clone())).child(small_text(evidence(c)));
                let id = record(Group::Activity, &format!("check-{n}-"), &goal.id);
                under(div()).when(*n > 0, |d| d.pt(px(8.))).flex().items_start().gap(px(8.)).id(id).child(mark).child(said)
            }
            Row::Thread(d, within) => div().id(("manage-thread", i)).when(*within, |d| d.pl(px(24.))).child(self.conversation_row(bot, i, d, cx)),
        }
    }

    fn conversation_row(&self, bot: &BotInfo, i: usize, d: &Delegation, cx: &mut Context<Self>) -> Stateful<Div> {
        let steps = d.steps.last().map_or("", |s| s.text.as_str());
        let child = self.agents.get(&d.child_id);
        let gone = unreadable(d, child.is_some(), self.bot_here(bot));
        let activity = child.map_or("", |a| a.activity.as_str());
        let latest = [d.question.as_str(), d.summary.as_str(), steps, activity].into_iter().find(|s| !s.trim().is_empty()).unwrap_or("Thread created");
        let latest = if gone { "This conversation is no longer available." } else { latest };
        // A question is read whole; the rest is a glance.
        let whole = gone || !d.question.trim().is_empty();
        let (task, opened, owner) = (d.task_id.clone(), d.task_id.clone(), bot.id.clone());
        let keys = &self.bot_screens.manage.threads.keys;
        let log = small("manage-thread-log", Variant::Ghost, None, "Log").flex_none().on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            cx.stop_propagation();
            this.open_worker_log(&task, window, cx);
        }));
        let said = div().flex_1().min_w_0().child(text(d.title.clone()).truncate()).child(small_text(latest.to_string()).when(!whole, |d| d.truncate()));
        let mark = div().w(px(16.)).h(px(19.)).flex_none().flex().items_center().justify_center().child(worker_mark(d, "manage", cx));
        let row = div()
            .id(record(Group::Activity, "thread-", &d.task_id))
            .min_h(px(48.))
            .px(px(10.))
            .py(px(6.))
            .flex()
            .items_start()
            .gap(px(8.))
            .rounded(px(8.))
            .tooltip(full(&d.title))
            .child(mark)
            .child(said)
            .child(div().h(px(36.)).flex_none().flex().items_center().child(keys.inner(i, log)));
        let row = keys.row(i, row);
        if gone {
            return row;
        }
        row.cursor_pointer().hover(|s| s.bg(FILL_2)).on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.bot_screens.manage.threads.keys.go(i);
            this.open_bot_thread(&owner, &opened, window, cx);
            this.came_from_page(&owner);
        }))
    }

    /// The bot that answers for `goal`: after a hand-off another than the one shown, and pocketd closes it under that one.
    fn goal_owner<'a>(&'a self, goal: &Goal, shown: &'a BotInfo) -> &'a BotInfo {
        self.agents.bots.bot(&goal.owner).unwrap_or(shown)
    }

    fn goal_row(&self, i: usize, bot: &BotInfo, goal: &Goal, stacked: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut parts = state_parts(goal);
        parts.extend(handed_to(goal, &bot.id, |id| self.agents.bots.bot(id).map(|b| b.name.clone())).map(|name| format!("Handed to {name}")));
        let last = parts.len() - 1;
        let parts = parts.into_iter().enumerate().map(|(n, p)| small_text(if n < last { format!("{p} ·") } else { p }));
        let owner = self.goal_owner(goal, bot);
        let away = (goal.open() && self.bot_here(bot) && !self.bot_reachable(owner)).then(|| self.offline_line(&owner.host));
        let refused = self.bot_screens.writes.refusal(&goal_key(&goal.id)).filter(|_| goal.open()).map(|why| text(why).text_color(FAILED_TEXT));
        let moved = (self.bot_screens.manage.reads.moved.as_ref() == Some(&goal.id))
            .then(|| text("This goal changed. Review it again.").id("goal-changed").text_color(WAITING_TEXT));
        let title = div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(goal.text.clone());
        let said = div()
            .flex_1()
            .min_w_0()
            .child(title)
            .child(div().flex().flex_wrap().gap_x(px(4.)).children(parts))
            .children(away)
            .children(refused)
            .children(moved);
        let close = (goal.open() && !stacked).then(|| self.close_goal_button(i, bot, goal, cx));
        div()
            .id(record(Group::Activity, "goal-", &goal.id))
            .px(px(10.))
            .flex()
            .items_start()
            .gap(px(8.))
            .child(div().h(px(20.)).flex().flex_none().items_center().child(icon("list-checks", 16., TEXT_2)))
            .child(said)
            .children(close)
    }

    fn close_goal_button(&self, i: usize, bot: &BotInfo, goal: &Goal, cx: &mut Context<Self>) -> Stateful<Div> {
        let (writes, key) = (&self.bot_screens.writes, goal_key(&goal.id));
        let label = if writes.failed(&key) { "Retry" } else { writes.label(&key, "Close goal", "Closing…") };
        let button = small("goal-close", Variant::Secondary, None, label).flex_none();
        let (shown, asked) = (bot.id.clone(), goal.id.clone());
        let ask = cx.listener(move |this, _: &ClickEvent, window, cx| this.ask_close_goal(&shown, &asked, window, cx));
        let button = if self.bot_here(self.goal_owner(goal, bot)) { writes.press(&key, button, ask) } else { off(button) };
        let keys = &self.bot_screens.manage.threads.keys;
        keys.row(i, keys.inner(i, button))
    }

    /// Goal `id` of `bot` as its newest thread has it.
    fn goal_now(&self, bot: &str, id: &str) -> Option<Goal> {
        let threads = self.thread_list(self.agents.bots.bot(bot)?);
        by_goal(&threads).into_iter().find_map(|e| match e {
            Entry::Goal { goal, .. } if goal.id == id => Some(goal.clone()),
            _ => None,
        })
    }

    fn ask_close_goal(&mut self, bot: &str, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(goal) = self.goal_now(bot, id).filter(Goal::open) else { return cx.notify() };
        self.bot_screens.writes.forget(&goal_key(id));
        self.bot_screens.manage.reads.moved = None;
        self.open_goal_sheet(bot.into(), goal, window, cx);
    }

    pub(in crate::bots) fn close_goal_sheet(&self, bot: &str, goal: &Goal, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(shown) = self.agents.bots.bot(bot) else { return div() };
        let owner = self.goal_owner(goal, shown);
        let here = self.bot_here(owner);
        let away = (!here).then(|| self.offline_line(if self.bot_screens.writes.down() { "" } else { &owner.host }));
        let line = |said: String| div().text_size(px(14.)).line_height(px(21.)).text_color(TEXT_BODY).child(said);
        let body = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(line(goal.text.clone()).font_weight(FontWeight::MEDIUM).text_color(TEXT))
            .child(line("This closes the goal even if some criteria are unmet. Worker conversations stay available.".into()))
            .children(away);
        let focus = &self.bot_screens.sheet_focus;
        let go = focus.confirm(ui::large(ui::button("goal-close-go", Variant::Primary, None, "Close goal")), here, window);
        let go = go.when(here, |b| b.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_goal(window, cx))));
        task_sheet("Close goal?".into(), 440., body, vec![focus.cancel(cancel(cx), window), go], window, cx)
    }

    /// Closes the goal the sheet asks about, unless it moved on since.
    fn close_goal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((bot, goal)) = self.asked_goal() else { return };
        let owner = if goal.owner.is_empty() { bot.clone() } else { goal.owner.clone() };
        self.close_overlay(window, cx);
        if changed(&goal, self.goal_now(&bot, &goal.id).as_ref()) {
            self.bot_screens.manage.reads.moved = Some(goal.id);
            return cx.notify();
        }
        let key = goal_key(&goal.id);
        self.write_bot(Write::new(key, "close this goal", move |out| out.bot_goal_close(&owner, &goal.id)), cx);
    }
}

/// What an open goal waits on: the owner first, then what holds it up and what comes next.
fn facts(goal: &Goal) -> Vec<Div> {
    let needs = (!goal.needs_you.is_empty())
        .then(|| div().child(small_text("Needs you").font_weight(FontWeight::MEDIUM).text_color(WAITING_TEXT)).child(text(goal.needs_you.clone())));
    let rest = [("Held up by", &goal.blocker), ("Next", &goal.next)].into_iter().filter(|(_, said)| !said.is_empty()).map(|(label, said)| {
        let label = small_text(label).flex_none().font_weight(FontWeight::MEDIUM);
        // Too narrow beside its label, the value goes under it.
        div().flex().flex_wrap().gap_x(px(8.)).child(label).child(small_text(said.clone()).flex_1().min_w(px(160.)))
    });
    needs.into_iter().chain(rest).collect()
}

#[cfg(test)]
mod tests {
    use super::{Row, changed, evidence, handed_to, rows, state_parts, unreadable, without_task};
    use agents::delegations::Delegation;
    use agents::goals::{Criterion, Goal};

    fn thread(id: &str, at: i64, goal: Option<&Goal>) -> Delegation {
        Delegation { task_id: id.into(), created_at: at, goal: goal.cloned().map(Into::into), ..Default::default() }
    }

    fn goal(state: &str) -> Goal {
        Goal { id: "g".into(), state: state.into(), needs_you: "Pick one".into(), criteria: vec![Criterion::default()], ..Default::default() }
    }

    #[test]
    fn a_goal_lists_what_it_waits_on_its_criteria_and_its_workers_newest_first() {
        let g = goal("open");
        let (old, first, second) = (thread("old", 1, None), thread("first", 2, Some(&g)), thread("second", 3, Some(&g)));
        let end = [
            Row::Head(&g, "Criteria"),
            Row::Check(&g, 0),
            Row::Head(&g, "Workers"),
            Row::Thread(&second, true),
            Row::Thread(&first, true),
            Row::Thread(&old, false),
        ];
        let (wide, narrow) = (rows(&[&old, &first, &second], false), rows(&[&old, &first, &second], true));
        assert_eq!(wide[..2], [Row::Goal(&g), Row::Facts(&g)]);
        assert_eq!(wide[2..], end);
        assert_eq!(narrow[..3], [Row::Goal(&g), Row::Facts(&g), Row::Close(&g)], "Close goal comes before the criteria");
        assert_eq!(narrow[3..], end);
    }

    #[test]
    fn a_closed_goal_asks_for_nothing_and_offers_no_close() {
        let g = goal("closed");
        let worker = thread("w", 1, Some(&g));
        for stacked in [false, true] {
            let rows = rows(&[&worker], stacked);
            assert!(!rows.iter().any(|r| matches!(r, Row::Facts(_) | Row::Close(_))));
            assert_eq!(rows.iter().filter(|r| r.stops(stacked)).count(), 1, "its worker alone");
        }
    }

    #[test]
    fn a_line_parts_the_goals_but_not_the_conversations_of_none() {
        let g = goal("open");
        let threads = [thread("a", 1, None), thread("b", 2, None), thread("w", 3, Some(&g)), thread("c", 4, None)];
        let rows = rows(&threads.iter().collect::<Vec<_>>(), false);
        let parted: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].parted(i.checked_sub(1).map(|i| &rows[i]))).collect();
        assert_eq!(parted, [1, rows.len() - 2], "the goal after c, and b after the goal");
    }

    #[test]
    fn beside_tasks_only_threads_of_none_and_open_goals_of_closed_ones_show() {
        let thread = |task: &str, goal: Option<&str>| Delegation {
            bot_task: task.into(),
            goal: goal.map(|state| Goal { id: "g".into(), state: state.into(), ..Default::default() }.into()),
            ..Default::default()
        };
        let shows = |task, goal| without_task(&thread(task, goal), |t| t == "bt_closed");
        assert!(shows("", None) && shows("", Some("open")) && shows("", Some("closed")));
        assert!(shows("bt_closed", Some("open")));
        assert!(!shows("bt_closed", None), "its task says all there is");
        assert!(!shows("bt_closed", Some("closed")));
        assert!(!shows("bt_working", Some("open")), "its task's Close closes the goal");
    }

    #[test]
    fn a_goals_line_says_its_state_what_holds_and_the_retries_used() {
        let met = Criterion { status: "passed".into(), ..Default::default() };
        let g = Goal { state: "open".into(), retries: 2, attempts: 1, criteria: vec![met, Criterion::default()], ..Default::default() };
        assert_eq!(state_parts(&g), ["Open", "1 of 2 met", "Retries 1/2"]);
        assert_eq!(state_parts(&Goal { state: "closed".into(), ..Default::default() }), ["Closed"]);
    }

    #[test]
    fn a_criterion_says_where_it_stands_and_what_shows_it() {
        let c = |status: &str| Criterion {
            status: status.into(),
            verify: true,
            how: "npm test".into(),
            evidence: "12 passed".into(),
            revision: "abc1234def".into(),
            previous: "failed".into(),
            ..Default::default()
        };
        assert_eq!(evidence(&c("passed")), "Passed · npm test · 12 passed · at abc1234 · was failed");
        assert_eq!(evidence(&Criterion { stale: true, ..c("passed") }), "Out of date · npm test · 12 passed · at abc1234 · was failed");
        assert_eq!(evidence(&Criterion { claim: true, ..c("passed") }), "A worker reported this. Not checked. npm test · 12 passed · at abc1234 · was failed");
        let unable = Criterion { status: "unverified".into(), reason: "No Mac here".into(), ..Default::default() };
        assert_eq!(evidence(&unable), "Not checked · No Mac here");
        assert_eq!(evidence(&Criterion::default()), "Not checked");
    }

    #[test]
    fn a_goal_handed_to_another_bot_names_it_and_one_of_the_shown_bot_names_nobody() {
        let goal = Goal { owner: "bot_qa".into(), ..Default::default() };
        let name = |id: &str| (id == "bot_qa").then(|| "QA".to_owned());
        assert_eq!(handed_to(&goal, "bot_pm", name).as_deref(), Some("QA"));
        assert_eq!(handed_to(&goal, "bot_qa", name), None);
        assert_eq!(handed_to(&Goal { owner: "bot_gone".into(), ..Default::default() }, "bot_pm", name).as_deref(), Some("bot_gone"));
    }

    #[test]
    fn closing_stops_at_a_goal_that_went_closed_or_changed_hands() {
        let asked = Goal { owner: "bot_pm".into(), ..goal("open") };
        assert!(!changed(&asked, Some(&Goal { next: "Ship it".into(), ..asked.clone() })), "news of it is no reason to ask again");
        assert!(changed(&asked, None));
        assert!(changed(&asked, Some(&Goal { state: "closed".into(), ..asked.clone() })));
        assert!(changed(&asked, Some(&Goal { owner: "bot_qa".into(), ..asked.clone() })));
    }

    #[test]
    fn a_conversation_is_gone_only_when_its_computer_answers_without_it() {
        let done = Delegation { child_id: "c".into(), status: "completed".into(), ..Default::default() };
        assert!(unreadable(&done, false, true));
        assert!(!unreadable(&done, true, true) && !unreadable(&done, false, false));
        assert!(!unreadable(&Delegation { status: "working".into(), ..done }, false, true), "it may not be listed yet");
    }
}
