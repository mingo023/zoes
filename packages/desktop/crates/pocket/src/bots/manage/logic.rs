//! What Manage shows over plain data: its groups, the value each one reads at a glance, and the numbers it takes.

use agents::automations::Automation;
use agents::bots::{Fact, Skill};
use gpui_kit::{Pixels, px};
use std::time::Instant;

/// What opens on the page, one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Purpose,
    Automations,
    Memory,
    Skills,
    Access,
    Tasks,
    Activity,
}

impl Group {
    /// The rows under the bot's own controls: each with its icon and name.
    pub(super) const ROWS: [(Group, &'static str, &'static str); 6] = [
        (Group::Automations, "bolt", "Automations"),
        (Group::Memory, "file", "Memory"),
        (Group::Skills, "layers", "Skills and connectors"),
        (Group::Access, "shield", "Agent and access"),
        (Group::Tasks, "list-checks", "Task settings"),
        (Group::Activity, "activity", "Activity"),
    ];

    /// What a change to the group is, in "Couldn’t save {it}."
    pub(super) fn what(self) -> &'static str {
        match self {
            Group::Purpose => "the instructions",
            Group::Automations => "the automation",
            Group::Memory => "the memory",
            Group::Skills => "the skills",
            Group::Access => "the agent and access",
            Group::Tasks => "the task settings",
            Group::Activity => "this setting",
        }
    }
}

/// The linked computer Manage waits on for its agents: asked once each time it is reached.
#[derive(Default)]
pub(super) struct Asked {
    host: Option<String>,
    sent: bool,
    pub(super) since: Option<Instant>,
}

impl Asked {
    /// Waits on `host`, or on nothing once it said or dropped; true when a wait starts.
    pub(super) fn wait_on(&mut self, host: Option<&str>, now: Instant) -> bool {
        if host == self.host.as_deref() {
            return false;
        }
        *self = Self { host: host.map(String::from), sent: false, since: host.map(|_| now) };
        host.is_some()
    }

    /// Asks unless it did; `ask` is false while the computer's channel isn't open yet.
    pub(super) fn send(&mut self, ask: impl FnOnce(&str) -> bool) {
        if let Some(host) = self.host.as_deref().filter(|_| !self.sent) {
            self.sent = ask(host);
        }
    }
}

/// What the page knows of the agents on a bot's computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Known {
    Listed,
    Loading,
    Failed,
    Away,
}

impl Known {
    pub(super) fn of(linked: bool, reachable: bool, said: bool, late: bool) -> Self {
        match (linked, reachable, said, late) {
            (false, ..) | (_, true, true, _) => Known::Listed,
            (_, false, ..) => Known::Away,
            (.., true) => Known::Failed,
            _ => Known::Loading,
        }
    }
}

pub(super) fn automations(wakes: &[&Automation], rules: usize) -> String {
    match (wakes, rules) {
        ([], 0) => "No automations yet".into(),
        ([one], 0) => format!("{} · {}", crate::bots::wakes::logic::title(&one.schedule), if one.enabled { "On" } else { "Off" }),
        _ => crate::util::plural(wakes.len() + rules, "automation", "automations"),
    }
}

/// Memory at a glance: what waits on the owner first, then how much is kept.
pub(super) fn memory(facts: Option<&[Fact]>, suggested: usize) -> String {
    let Some(facts) = facts else { return String::new() };
    let live = facts.iter().filter(|f| f.state != "archived").count();
    match (suggested, live) {
        (0, 0) => "No memories yet".into(),
        (0, n) => crate::util::plural(n, "memory", "memories"),
        (n, _) => format!("{n} suggested"),
    }
}

pub(super) fn skills(skills: &[Skill], proposed: usize, connectors: usize) -> String {
    let count = proposed + skills.iter().filter(|s| !s.approved).count();
    if count > 0 {
        return format!("{count} to approve");
    }
    let parts = [(skills.len(), "skill", "skills"), (connectors, "connector", "connectors")];
    let parts: Vec<String> = parts.iter().filter(|p| p.0 > 0).map(|(n, one, many)| crate::util::plural(*n, one, many)).collect();
    if parts.is_empty() { "Installed tools".into() } else { parts.join(" · ") }
}

pub(super) fn activity(suggested: usize, threads: bool) -> &'static str {
    match suggested {
        1 => "1 suggestion",
        2.. => "Suggestions",
        0 if threads => "Threads and library",
        0 => "Chat library",
    }
}

/// How many tasks at once `text` asks for, when it is a number pocketd takes.
pub(super) fn at_once(text: &str) -> Option<u32> {
    text.trim().parse().ok().filter(|n| (1..=20).contains(n))
}

/// `list` with what was typed at its end; none when it is blank or already there.
pub(super) fn with_new(list: &[String], typed: &str) -> Option<Vec<String>> {
    let typed = typed.trim();
    (!typed.is_empty() && !list.iter().any(|l| l == typed)).then(|| list.iter().cloned().chain([typed.to_string()]).collect())
}

/// What deleting a bot takes with it, from pocketd's count of its tasks.
pub(crate) fn delete_text(bot: &str, tasks: usize, active: usize) -> String {
    let owns = match tasks {
        0 => format!("This deletes {bot}’s chats, memory, skills and automations."),
        1 => format!("This deletes 1 task and its files, plus {bot}’s chats, memory, skills and automations."),
        n => format!("This deletes {n} tasks and their files, plus {bot}’s chats, memory, skills and automations."),
    };
    let working = match active {
        0 => String::new(),
        1 => " 1 task is still working. Its runs will stop first.".into(),
        n => format!(" {n} tasks are still working. Their runs will stop first."),
    };
    format!("{owns}{working} Branches with commits and worktrees with unsaved changes stay. You can’t undo this.")
}

/// A group's heading and the first value under it.
const FIRST_VALUE: Pixels = px(120.);

/// How far to scroll so a group `height` tall, now at `top`, shows its first value above `bottom`.
pub(super) fn peek(top: Pixels, height: Pixels, bottom: Pixels) -> Pixels {
    (top + height.min(FIRST_VALUE) - bottom).max(px(0.))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_lone_automation_reads_as_when_it_fires_and_whether_it_is_on() {
        let wake = |enabled: bool| -> Automation {
            let schedule = json!({ "kind": "interval", "everyMin": 60 });
            serde_json::from_value(json!({ "id": "a", "name": "", "prompt": "", "provider": "", "folder": "", "schedule": schedule, "enabled": enabled }))
                .unwrap()
        };
        let (on, off) = (wake(true), wake(false));
        assert_eq!(automations(&[], 0), "No automations yet");
        assert_eq!(automations(&[&on], 0), "Every hour · On");
        assert_eq!(automations(&[&off], 0), "Every hour · Off");
        assert_eq!(automations(&[&on, &off], 1), "3 automations");
    }

    #[test]
    fn a_linked_computer_is_asked_for_its_agents_once_and_again_after_it_drops() {
        let (mut asked, now) = (Asked::default(), Instant::now());
        let mut sent = Vec::new();
        let mut draw = |asked: &mut Asked, host, open| {
            let began = asked.wait_on(host, now);
            asked.send(|h| {
                sent.push((h.to_string(), open));
                open
            });
            began
        };
        assert!(draw(&mut asked, Some("mini"), false));
        assert!(!draw(&mut asked, Some("mini"), true), "its channel opened");
        assert!(!draw(&mut asked, Some("mini"), true), "a redraw before the answer");
        assert!(draw(&mut asked, Some("studio"), true), "the bot moved");
        assert!(!draw(&mut asked, None, true), "it dropped");
        assert_eq!(asked.since, None);
        assert!(draw(&mut asked, Some("studio"), true), "it is back");
        let of = |h: &str, open| (h.to_string(), open);
        assert_eq!(sent, [of("mini", false), of("mini", true), of("studio", true), of("studio", true)]);
    }

    #[test]
    fn agents_load_until_the_computer_says_and_fail_when_it_never_does() {
        assert_eq!(Known::of(false, true, false, false), Known::Listed, "this computer's come with its own list");
        assert_eq!(Known::of(true, true, false, false), Known::Loading);
        assert_eq!(Known::of(true, true, false, true), Known::Failed);
        assert_eq!(Known::of(true, true, true, true), Known::Listed, "a late answer still counts");
        assert_eq!(Known::of(true, false, true, false), Known::Away, "what it said before it dropped may be stale");
        assert_eq!(Known::of(true, false, false, true), Known::Away);
    }

    #[test]
    fn an_opened_group_scrolls_only_as_far_as_its_first_value() {
        assert_eq!(peek(px(100.), px(400.), px(700.)), px(0.), "already in view");
        assert_eq!(peek(px(650.), px(400.), px(700.)), px(70.));
        assert_eq!(peek(px(650.), px(80.), px(700.)), px(30.), "a short group shows whole");
    }

    #[test]
    fn memory_says_what_waits_before_what_is_kept() {
        let fact = |state: &str| Fact { state: state.into(), ..Default::default() };
        let facts = [fact("kept"), fact("new"), fact("archived")];
        assert_eq!(memory(None, 0), "", "nothing while it loads");
        assert_eq!(memory(Some(&[]), 0), "No memories yet");
        assert_eq!(memory(Some(&facts), 0), "2 memories");
        assert_eq!(memory(Some(&facts), 1), "1 suggested");
    }

    #[test]
    fn skills_waiting_for_approval_come_before_what_is_installed() {
        let skill = |approved| Skill { approved, ..Default::default() };
        assert_eq!(skills(&[], 0, 0), "Installed tools");
        assert_eq!(skills(&[skill(true), skill(true)], 0, 1), "2 skills · 1 connector");
        assert_eq!(skills(&[skill(true), skill(false)], 1, 1), "2 to approve");
    }

    #[test]
    fn activity_says_what_it_suggests_before_where_it_leads() {
        assert_eq!((activity(1, true), activity(3, false)), ("1 suggestion", "Suggestions"));
        assert_eq!((activity(0, true), activity(0, false)), ("Threads and library", "Chat library"));
    }

    #[test]
    fn tasks_at_once_takes_whole_numbers_from_1_to_20() {
        assert_eq!((at_once("1"), at_once(" 20 ")), (Some(1), Some(20)));
        for bad in ["", "0", "21", "2.5", "-1", "two"] {
            assert_eq!(at_once(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_entry_already_listed_or_blank_is_not_added_again() {
        let list = vec!["git status".to_string()];
        assert_eq!(with_new(&list, " npm test "), Some(vec!["git status".into(), "npm test".into()]));
        assert_eq!((with_new(&list, "git status"), with_new(&list, "  ")), (None, None));
    }

    #[test]
    fn deleting_a_bot_names_its_tasks_and_the_ones_still_working() {
        assert_eq!(
            delete_text("Mira", 1, 1),
            "This deletes 1 task and its files, plus Mira’s chats, memory, skills and automations. 1 task is still working. Its runs will stop first. Branches with commits and worktrees with unsaved changes stay. You can’t undo this."
        );
        assert!(delete_text("Mira", 4, 2).starts_with("This deletes 4 tasks and their files, plus Mira’s chats"));
        assert!(delete_text("Mira", 4, 2).contains(" 2 tasks are still working. Their runs will stop first. "));
        assert!(!delete_text("Mira", 4, 0).contains("working"));
    }
}
