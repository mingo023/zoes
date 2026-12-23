//! Which tasks tell their owner outside the app: one that comes to need them or to be ready for review, once.

use super::logic::{waits, word};
use crate::desktop::Desktop;
use agents::bots::work::{TaskKey, WorkRow};
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const GROUPS: Duration = Duration::from_secs(30);
const TAG: &str = "bot-task:";

#[derive(Default)]
pub(crate) struct Notices {
    /// None before the first list, which says nothing new.
    states: Option<HashMap<TaskKey, String>>,
    told: Option<Instant>,
    held: Vec<TaskKey>,
    shown: HashSet<TaskKey>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Notice {
    pub(super) opens: TaskKey,
    pub(super) title: String,
    pub(super) body: String,
}

impl Notices {
    pub(super) fn see(&mut self, rows: &[WorkRow], quiet: impl Fn(&WorkRow) -> bool) -> bool {
        let Some(states) = &mut self.states else {
            self.states = Some(rows.iter().map(|r| (r.key(), r.state.clone())).collect());
            return false;
        };
        let mut came = false;
        for r in rows {
            let was = states.insert(r.key(), r.state.clone());
            if was.as_ref() != Some(&r.state) && waits(r) && !r.copy && !quiet(r) {
                self.held.retain(|k| *k != r.key());
                self.held.push(r.key());
                came = true;
            }
        }
        came
    }

    pub(super) fn wait(&self, now: Instant) -> Duration {
        self.told.map_or(Duration::ZERO, |at| GROUPS.saturating_sub(now.duration_since(at)))
    }

    pub(super) fn take(&mut self, now: Instant, row: impl Fn(&TaskKey) -> Option<WorkRow>, bot: impl Fn(&str) -> String) -> Option<Notice> {
        if !self.wait(now).is_zero() {
            return None;
        }
        let rows: Vec<WorkRow> = std::mem::take(&mut self.held).iter().filter_map(row).filter(waits).collect();
        let first = rows.first()?;
        self.told = Some(now);
        self.shown.insert(first.key());
        Some(match rows.as_slice() {
            [r] => Notice { opens: r.key(), title: format!("{} · {}", bot(&r.bot_id), word(&r.state)), body: r.title.clone() },
            _ => Notice {
                opens: first.key(),
                title: "Tasks that need you".into(),
                body: rows.iter().map(|r| format!("{} · {}", bot(&r.bot_id), r.title)).collect::<Vec<_>>().join("\n"),
            },
        })
    }
}

fn tag(key: &TaskKey) -> String {
    format!("{TAG}{}/{}", key.bot, key.task)
}

fn named(tag: &str) -> Option<TaskKey> {
    let (bot, task) = tag.strip_prefix(TAG)?.split_once('/')?;
    Some(TaskKey::new(bot, task))
}

impl Desktop {
    pub(super) fn tell_of_tasks(&mut self, cx: &mut Context<Self>) {
        let rows: Vec<WorkRow> = self.agents.work.tasks.values().filter_map(|t| t.row.clone()).collect();
        let seen = self.bot_screens.tasks.picked.clone().filter(|_| self.on_tasks() && cx.active_window().is_some());
        let mut notices = std::mem::take(&mut self.bot_screens.tasks.notices);
        let came = self.agents.work.list.listed && notices.see(&rows, |r| self.bot_muted(&r.bot_id) || seen.as_ref() == Some(&r.key()));
        let wait = notices.wait(Instant::now());
        self.bot_screens.tasks.notices = notices;
        if came {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                this.update(cx, |d, cx| d.send_notice(cx)).ok();
            })
            .detach();
        }
    }

    pub(crate) fn told_as_task(&self, agent: &str) -> bool {
        if !self.tasks_available() {
            return false;
        }
        if self.agents.delegations.all().any(|d| d.child_id == agent && !d.bot_task.is_empty()) {
            return true;
        }
        let bot = self.agents.get(agent).and_then(|a| a.bot.as_ref()).and_then(|b| self.agents.bots.bot(&b.bot_id));
        bot.is_some_and(|b| self.bot_muted(&b.id) || self.live_chat(b).as_deref() != Some(agent))
    }

    fn send_notice(&mut self, cx: &mut Context<Self>) {
        let mut notices = std::mem::take(&mut self.bot_screens.tasks.notices);
        let row = |k: &TaskKey| self.agents.work.row(k).filter(|r| !self.bot_muted(&r.bot_id)).cloned();
        let notice = notices.take(Instant::now(), row, |b| self.bot_named(b).0);
        self.bot_screens.tasks.notices = notices;
        if let Some(n) = notice.filter(|_| !self.capturing && self.tasks_available() && self.store.notifications.banners) {
            cx.show_system_notification(SystemNotification { tag: tag(&n.opens).into(), title: n.title.into(), body: n.body.into(), actions: Vec::new() });
        }
    }

    /// Takes down what was told, and takes the next list pocketd sends as the start.
    pub(crate) fn quiet_tasks(&mut self, cx: &mut App) {
        // One an earlier run of the app told is known only by its task still waiting.
        let waiting = self.agents.work.tasks.values().filter_map(|t| t.row.as_ref()).filter(|r| waits(r)).map(WorkRow::key);
        for key in waiting.chain(std::mem::take(&mut self.bot_screens.tasks.notices).shown) {
            cx.dismiss_system_notification(&tag(&key)).detach();
        }
        self.agents.work.list.listed = false;
    }

    /// Whether the alert `tag` names something of a bot's that Bots, being off, hides: pressing it does nothing.
    pub(crate) fn stale_notice(&self, tag: &str) -> bool {
        if named(tag).is_some() { !self.tasks_available() } else { self.agents.hides(tag) }
    }

    pub(crate) fn open_noticed_task(&mut self, tag: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(key) = named(tag) else { return false };
        self.open_task_at(key, window, cx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Notices, TaskKey, WorkRow, named, tag};

    fn row(task: &str, state: &str) -> WorkRow {
        WorkRow { bot_id: "mira".into(), task_id: task.into(), title: format!("Task {task}"), state: state.into(), ..Default::default() }
    }

    fn take(n: &mut Notices, rows: &[WorkRow], now: Instant) -> Option<(String, String)> {
        n.take(now, |k| rows.iter().find(|r| r.key() == *k).cloned(), |_| "Mira".into()).map(|n| (n.title, n.body))
    }

    #[test]
    fn a_task_tells_once_when_it_comes_to_wait_and_never_from_the_first_list() {
        let mut n = Notices::default();
        let now = Instant::now();
        assert!(!n.see(&[row("1", "review"), row("2", "working")], |_| false));
        let later = [row("1", "review"), row("2", "review"), row("3", "planned")];
        assert!(n.see(&later, |_| false));
        assert_eq!(take(&mut n, &later, now), Some(("Mira · To review".into(), "Task 2".into())));
        assert!(!n.see(&later, |_| false));
        assert!(!n.see(&[row("2", "approved"), row("3", "working")], |_| false));
    }

    #[test]
    fn a_quiet_task_says_nothing_then_or_later() {
        let mut n = Notices::default();
        n.see(&[row("1", "working")], |_| false);
        assert!(!n.see(&[row("1", "needs")], |_| true));
        assert!(!n.see(&[row("1", "needs")], |_| false));
    }

    #[test]
    fn what_comes_soon_after_goes_out_together_unless_it_was_settled_first() {
        let mut n = Notices::default();
        let now = Instant::now();
        n.see(&[], |_| false);
        let rows = [row("1", "review"), row("2", "needs"), row("3", "review"), row("4", "review")];
        n.see(&rows[..1], |_| false);
        assert!(take(&mut n, &rows, now).is_some());
        n.see(&rows, |_| false);
        assert_eq!(take(&mut n, &rows, now + Duration::from_secs(10)), None);
        let settled = [row("2", "needs"), row("3", "approved"), row("4", "review")];
        let (title, body) = take(&mut n, &settled, now + Duration::from_secs(30)).unwrap();
        assert_eq!((title.as_str(), body.as_str()), ("Tasks that need you", "Mira · Task 2\nMira · Task 4"));
    }

    #[test]
    fn an_alert_is_remembered_after_its_task_is_settled() {
        let mut n = Notices::default();
        n.see(&[], |_| false);
        n.see(&[row("1", "review")], |_| false);
        assert!(take(&mut n, &[row("1", "review")], Instant::now()).is_some());
        n.see(&[row("1", "approved")], |_| false);
        assert!(n.shown.contains(&TaskKey::new("mira", "1")));
    }

    #[test]
    fn a_pressed_notice_names_its_task() {
        let key = TaskKey::new("mira", "bt_1");
        assert_eq!(named(&tag(&key)), Some(key));
        assert_eq!(named("agent-7"), None);
    }
}
