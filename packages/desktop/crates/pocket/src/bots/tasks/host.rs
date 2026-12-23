//! A task's computer while it can't be reached: what the page says of it, and the one Retry that reconnects it.

use super::page::{clock, note, off, small};
use crate::desktop::Desktop;
use agents::bots::work::{Part, TaskKey, WorkHost, WorkRow, WorkTask};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use std::time::Duration;
use theme::*;
use ui::Variant;

/// How long an attempt may take before the page says it failed.
const PATIENCE: Duration = Duration::from_secs(10);

/// The computers the owner asked to reconnect, by host, and how that goes.
#[derive(Default)]
pub(super) struct Retries {
    asked: HashMap<String, Retry>,
    n: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Retry {
    /// The attempt's number, and whether pocketd was seen trying.
    Asked(usize, bool),
    Failed,
}

impl Retries {
    fn ask(&mut self, host: &str) -> usize {
        self.n += 1;
        self.asked.insert(host.into(), Retry::Asked(self.n, false));
        self.n
    }

    /// Follows pocketd's word on each computer: back, still trying, or given up.
    pub(super) fn settle(&mut self, hosts: &HashMap<String, WorkHost>) {
        self.asked.retain(|host, r| {
            let state = hosts.get(host).map_or("", |h| h.state.as_str());
            match (state, *r) {
                ("connecting", Retry::Asked(n, _)) => *r = Retry::Asked(n, true),
                ("offline", Retry::Asked(_, true)) => *r = Retry::Failed,
                _ => {}
            }
            state != "online"
        });
    }

    /// Attempt `n` took too long.
    fn expire(&mut self, host: &str, n: usize) {
        if let Some(r) = self.asked.get_mut(host).filter(|r| matches!(r, Retry::Asked(m, _) if *m == n)) {
            *r = Retry::Failed;
        }
    }
}

/// Why no task can be made on the computer `name`, last heard to be in `state`; none when one can.
fn unready(state: Option<&str>, name: &str) -> Option<String> {
    match state {
        Some("online") => None,
        Some("outdated") => Some(format!("Update Zoes on {name} to create tasks.")),
        Some("connecting") => Some(format!("Reconnecting to {name}…")),
        Some(_) => Some(format!("{name} is offline. Reconnect to make changes.")),
        None => Some(format!("Checking {name}…")),
    }
}

impl Desktop {
    /// Why no task can be made on `host` now.
    pub(super) fn host_unready(&self, host: &str) -> Option<String> {
        if self.bot_screens.writes.down() {
            return unready(Some("offline"), &self.task_machine(""));
        }
        let state = match self.agents.work.heard.get(host).map(|h| h.state.as_str()) {
            _ if host.is_empty() => Some("online"),
            Some("offline") if self.host_connecting(host) => Some("connecting"),
            Some("offline") => return Some(self.host_said(host)),
            state => state,
        };
        unready(state, &self.task_machine(host))
    }

    /// Whether reconnecting is what `host` needs.
    pub(super) fn host_offline(&self, host: &str) -> bool {
        !self.bot_screens.writes.down() && !self.host_connecting(host) && self.agents.work.heard.get(host).is_some_and(|h| h.state == "offline")
    }

    fn host_connecting(&self, host: &str) -> bool {
        matches!(self.bot_screens.tasks.retries.asked.get(host), Some(Retry::Asked(..)))
            || self.agents.work.heard.get(host).is_some_and(|h| h.state == "connecting")
    }

    /// Why nothing can be done on `host`.
    pub(super) fn host_said(&self, host: &str) -> String {
        let name = self.task_machine(host);
        match self.bot_screens.tasks.retries.asked.get(host) {
            Some(Retry::Failed) => format!("Couldn’t reconnect to {name}."),
            _ => format!("{name} is offline. Reconnect to make changes."),
        }
    }

    /// Reconnects the computer, and does nothing else.
    pub(super) fn host_retry_button(&self, id: &'static str, host: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let trying = self.host_connecting(host);
        let b = small(id, Variant::Secondary, None, if trying { "Reconnecting…" } else { "Retry" }).flex_none();
        if trying {
            return off(b);
        }
        let host = host.to_string();
        b.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.retry_host(&host);
            let (n, host) = (this.bot_screens.tasks.retries.ask(&host), host.clone());
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PATIENCE).await;
                this.update(cx, |d, cx| {
                    d.bot_screens.tasks.retries.expire(&host, n);
                    cx.notify();
                })
                .ok();
            })
            .detach();
            cx.notify();
        }))
    }

    /// Says over the page that it is what its offline computer last said, and when.
    pub(super) fn copy_note(&self, page: &WorkTask, cx: &mut Context<Self>) -> Div {
        let host = &page.row.host;
        let time = div().id("task-copy-time").flex_none().whitespace_nowrap().child(format!("Last updated {}", clock(page.updated_at)));
        let saved = note("Saved on this computer.").flex().flex_wrap().gap(px(4.)).when(page.updated_at > 0, |d| d.child(time));
        let strip = div()
            .id("task-offline")
            .my(px(4.))
            .px(px(12.))
            .py(px(8.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .bg(FILL_2)
            .child(div().flex_1().min_w(px(180.)).child(note(self.host_said(host)).text_color(TEXT_BODY)).child(saved))
            .child(self.host_retry_button("task-host-retry", host, cx));
        div().child(strip)
    }

    /// What stands in for a "file" or "diff" that only the task's offline computer has.
    pub(super) fn needs_online(&self, page: &WorkTask, what: &'static str) -> Stateful<Div> {
        let id = if what == "diff" { "task-copy-missing-diff" } else { "task-copy-missing-file" };
        note(format!("{} needs to be online to show this {what}.", self.task_machine(&page.row.host))).id(id)
    }

    /// When the offline computer of `row` was last heard from.
    pub(crate) fn row_updated(&self, row: &WorkRow) -> Option<String> {
        let at = self.agents.work.heard.get(&row.host)?.updated_at;
        (row.copy && at > 0).then(|| format!("Last updated {}", clock(at)))
    }

    /// Reads the open task afresh once its computer is back.
    pub(super) fn heed_reconnected(&mut self, key: &TaskKey, cx: &mut Context<Self>) {
        let Some(t) = self.agents.work.tasks.get_mut(key) else { return };
        let Some(page) = &t.page else { return };
        let (copy, host) = (page.copy, page.row.host.clone());
        if !std::mem::replace(&mut self.bot_screens.tasks.reader.was_copy, copy) || copy {
            return;
        }
        t.failed.clear();
        for part in [Part::Changes, Part::Activity, Part::Comments] {
            self.agents.work.read(&self.outbox.local, key, part);
        }
        self.recheck_merge(cx);
        self.show_receipt("reconnected", format!("{} reconnected", self.task_machine(&host)), false, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{Retries, Retry, WorkHost, unready};
    use std::collections::HashMap;

    #[test]
    fn a_retry_ends_with_the_computer_back_or_given_up() {
        let host = |state: &str| HashMap::from([("studio".to_string(), WorkHost { state: state.into(), ..Default::default() })]);
        let mut r = Retries::default();
        r.ask("studio");
        r.settle(&host("offline"));
        assert_eq!(r.asked["studio"], Retry::Asked(1, false));
        r.settle(&host("connecting"));
        r.settle(&host("offline"));
        assert_eq!(r.asked["studio"], Retry::Failed);
        let n = r.ask("studio");
        r.expire("studio", 1);
        assert_eq!(r.asked["studio"], Retry::Asked(n, false));
        r.settle(&host("online"));
        assert!(r.asked.is_empty());
    }

    #[test]
    fn a_task_is_only_made_on_a_computer_known_to_be_ready() {
        let said = |state| unready(state, "Studio");
        assert_eq!(said(Some("online")), None);
        assert_eq!(said(None).as_deref(), Some("Checking Studio…"));
        assert_eq!(said(Some("outdated")).as_deref(), Some("Update Zoes on Studio to create tasks."));
        assert_eq!(said(Some("offline")).as_deref(), Some("Studio is offline. Reconnect to make changes."));
    }
}
