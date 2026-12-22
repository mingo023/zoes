//! Threads in Activity: each goal with what it waits on, its criteria and its threads, and the threads of none. Where
//! the bot has tasks, only what no task shows: hand-offs from before there were any, and goals left open by one closed.

use super::logic::Group;
use super::{ENTRY, entry, line, part, record};
use crate::bot_chat::pixels::worker_mark;
use crate::bots::tasks::{off, small};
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
use theme::*;
use ui::{StepMark, Variant, step_mark};

#[derive(Debug, PartialEq)]
enum Row<'a> {
    Goal(&'a Goal),
    Note(&'static str, &'a str),
    Check(&'a Criterion),
    Thread(&'a Delegation),
}

/// The rows of `threads`, newest first.
fn rows<'a>(threads: &[&'a Delegation]) -> Vec<Row<'a>> {
    let mut out = Vec::new();
    for entry in by_goal(threads).into_iter().rev() {
        match entry {
            Entry::Task(d) => out.push(Row::Thread(d)),
            Entry::Goal { goal, tasks } => {
                let notes = [("Needs you", &goal.needs_you), ("Held up by", &goal.blocker), ("Next", &goal.next)];
                out.push(Row::Goal(goal));
                out.extend(notes.into_iter().filter(|(_, text)| !text.is_empty()).map(|(label, text)| Row::Note(label, text)));
                out.extend(goal.criteria.iter().map(Row::Check));
                out.extend(tasks.into_iter().rev().map(Row::Thread));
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

fn state_line(goal: &Goal) -> String {
    let state = match goal.state.as_str() {
        "done" => "Done",
        "closed" => "Closed",
        _ => "Open",
    };
    let mut parts = vec![state.to_owned()];
    parts.extend(goal.progress());
    if goal.retries > 0 {
        parts.push(format!("{} of {} retries", goal.attempts, goal.retries));
    }
    parts.join(" · ")
}

/// The bot a goal was handed to, by name, when another bot than the one shown answers for it.
fn handed_to(goal: &Goal, shown: &str, name_of: impl Fn(&str) -> Option<String>) -> Option<String> {
    (!goal.owner.is_empty() && goal.owner != shown).then(|| name_of(&goal.owner).unwrap_or_else(|| goal.owner.clone()))
}

fn full(text: &str) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = SharedString::from(text.to_string());
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

impl Desktop {
    fn threads_without_task(&self, bot: &BotInfo) -> Vec<&Delegation> {
        let mut threads = self.thread_list(bot);
        if self.has_tasks(bot) {
            let closed = |task: &str| self.agents.work.row(&TaskKey::new(&bot.id, task)).is_some_and(|r| r.state == "closed");
            threads.retain(|d| without_task(d, closed));
        }
        threads
    }

    pub(super) fn manage_threads(&mut self, bot: &BotInfo, cx: &mut Context<Self>) -> Option<Div> {
        if self.has_tasks(bot) {
            let tasks: Vec<_> = self.thread_list(bot).into_iter().filter_map(goal_task).map(|t| TaskKey::new(&bot.id, t)).collect();
            for key in &tasks {
                self.agents.work.card(&self.outbox.local, key);
            }
        }
        let count = rows(&self.threads_without_task(bot)).len();
        let tasks = self.has_tasks(bot);
        if tasks && count == 0 {
            return None;
        }
        let new = small("manage-new-thread", Variant::Secondary, Some("plus"), "New thread");
        let open = cx.listener(|this, _: &ClickEvent, window, cx| this.open(Overlay::NewThread, window, cx));
        let new = if self.bot_reachable(bot) { self.bot_screens.writes.press("", new, open) } else { off(new) };
        let head = div().flex().items_center().justify_between().pr(px(10.)).pt(px(6.)).child(part("Threads")).children((!tasks).then_some(new));
        if count == 0 {
            return Some(div().child(head).child(line("No threads yet")));
        }
        let shown = bot.clone();
        let list = cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
            let threads = this.threads_without_task(&shown);
            let rows = rows(&threads);
            let keys = &this.bot_screens.manage.threads.keys;
            range.filter_map(|i| rows.get(i).map(|row| keys.row(i, this.thread_row(&shown, i, row, cx)))).collect::<Vec<_>>()
        });
        let m = &self.bot_screens.manage;
        Some(div().child(head).child(m.threads.view("bot-threads", count, ENTRY, &m.wheel, list)))
    }

    fn thread_row(&self, bot: &BotInfo, i: usize, row: &Row, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = ("manage-thread", i);
        match row {
            Row::Goal(goal) => self.goal_row(i, bot, goal, cx),
            Row::Note(label, text) => entry(id, div(), label.to_string(), text.to_string()).tooltip(full(text)),
            Row::Check(c) => {
                let detail = c.detail();
                let all = if detail.is_empty() { c.text.clone() } else { format!("{}\n{detail}", c.text) };
                entry(id, step_mark(mark(c.standing()), 14.), c.text.clone(), detail).tooltip(full(&all))
            }
            Row::Thread(d) => {
                let steps = d.steps.last().map_or("", |s| s.text.as_str());
                let activity = self.agents.get(&d.child_id).map_or("", |a| a.activity.as_str());
                let latest = [d.question.as_str(), d.summary.as_str(), steps, activity].into_iter().find(|s| !s.trim().is_empty()).unwrap_or("Thread created");
                let task = d.task_id.clone();
                let log = small("manage-thread-log", Variant::Ghost, None, "Log").on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_worker_log(&task, window, cx);
                }));
                entry(record(Group::Activity, "thread-", &d.task_id), worker_mark(d, "manage", cx), d.title.clone(), latest.to_string())
                    .cursor_pointer()
                    .hover(|s| s.bg(FILL_2))
                    .on_click(self.open_thread_action(bot, d, cx))
                    .child(self.bot_screens.manage.threads.keys.inner(i, log))
            }
        }
    }

    fn goal_row(&self, i: usize, bot: &BotInfo, goal: &Goal, cx: &mut Context<Self>) -> Stateful<Div> {
        let owner = handed_to(goal, &bot.id, |id| self.agents.bots.bot(id).map(|b| b.name.clone()));
        let state = owner.map_or_else(|| state_line(goal), |name| format!("{} · Handed to {name}", state_line(goal)));
        // After a hand-off another bot answers for the goal, and pocketd closes it under that bot.
        let bot_id = if goal.owner.is_empty() { bot.id.clone() } else { goal.owner.clone() };
        let (key, goal_id) = (format!("goal-{}", goal.id), goal.id.clone());
        let writes = &self.bot_screens.writes;
        let close = goal.open().then(|| {
            let label = if writes.failed(&key) { "Retry" } else { writes.label(&key, "Close goal", "Closing…") };
            let close = small("goal-close", Variant::Secondary, None, label);
            let close = if !self.bot_reachable(bot) {
                off(close)
            } else {
                let write = Write::new(key.clone(), "close this goal", move |out| out.bot_goal_close(&bot_id, &goal_id));
                writes.press(&key, close, cx.listener(move |this, _: &ClickEvent, _, cx| this.write_bot(write.clone(), cx)))
            };
            self.bot_screens.manage.threads.keys.inner(i, close)
        });
        let state = writes.refusal(&key).unwrap_or(state);
        entry(record(Group::Activity, "goal-", &goal.id), icon("list-checks", 16., TEXT_2), goal.text.clone(), state)
            .when(i > 0, |d| d.border_t_1().border_color(SEPARATOR))
            .tooltip(full(&goal.text))
            .children(close)
    }
}

#[cfg(test)]
mod tests {
    use super::{Row, handed_to, rows, state_line, without_task};
    use agents::delegations::Delegation;
    use agents::goals::{Criterion, Goal};

    #[test]
    fn a_goal_lists_what_it_waits_on_its_criteria_and_its_threads_newest_first() {
        let goal = Goal { id: "g".into(), needs_you: "Pick one".into(), criteria: vec![Criterion::default()], ..Default::default() };
        let thread =
            |id: &str, at, goal: Option<&Goal>| Delegation { task_id: id.into(), created_at: at, goal: goal.cloned().map(Into::into), ..Default::default() };
        let (old, first, second) = (thread("old", 1, None), thread("first", 2, Some(&goal)), thread("second", 3, Some(&goal)));
        let want =
            [Row::Goal(&goal), Row::Note("Needs you", "Pick one"), Row::Check(&goal.criteria[0]), Row::Thread(&second), Row::Thread(&first), Row::Thread(&old)];
        assert_eq!(rows(&[&old, &first, &second]), want);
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
        let g = Goal { state: "open".into(), retries: 1, attempts: 1, criteria: vec![met, Criterion::default()], ..Default::default() };
        assert_eq!(state_line(&g), "Open · 1 of 2 met · 1 of 1 retries");
        assert_eq!(state_line(&Goal { state: "closed".into(), ..Default::default() }), "Closed");
    }

    #[test]
    fn a_goal_handed_to_another_bot_names_it_and_one_of_the_shown_bot_names_nobody() {
        let goal = Goal { owner: "bot_qa".into(), ..Default::default() };
        let name = |id: &str| (id == "bot_qa").then(|| "QA".to_owned());
        assert_eq!(handed_to(&goal, "bot_pm", name).as_deref(), Some("QA"));
        assert_eq!(handed_to(&goal, "bot_qa", name), None);
        assert_eq!(handed_to(&Goal { owner: "bot_gone".into(), ..Default::default() }, "bot_pm", name).as_deref(), Some("bot_gone"));
    }
}
