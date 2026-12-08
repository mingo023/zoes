//! The bot list over plain data: the row each bot makes, the folders the rows group into, what a tab and a search keep,
//! who counts as unread, and how a row names the role and the time.

use crate::bots::activity::logic as day;
use crate::bots::status::{self, Tone};
use agents::bots::BotInfo;
use agents::{Permission, Summary};
use chrono::{DateTime, TimeZone};
use std::collections::HashSet;
use ui::{Face, Light};

/// What shows on the corner of a row's face, most pressing first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Badge {
    Waiting,
    Failed,
    Working,
    Unread,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Row {
    pub id: String,
    pub name: String,
    pub role: String,
    /// The bot's project path; empty for none.
    pub project: String,
    pub face: Face,
    pub light: Light,
    pub paused: bool,
    pub unread: bool,
    pub badge: Option<Badge>,
    pub preview: String,
    pub time: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    All,
    New,
}

/// The rows of one project, as indexes into the rows listed. A bot of no project sits in the folder with no key and no
/// header.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Folder {
    pub key: String,
    pub name: String,
    pub open: bool,
    pub rows: Vec<usize>,
    pub unread: usize,
}

impl Folder {
    pub(crate) fn headed(&self) -> bool {
        !self.key.is_empty()
    }
}

/// A bot's home chat finished and not yet seen, or the bot waits on the owner.
pub(crate) fn unread(home: Option<&Summary>, waiting: bool) -> bool {
    waiting || home.is_some_and(|h| h.status == "done")
}

/// The chat Mark as read speaks for: the home chat, while it holds a finish not yet seen. A bot waiting on you is
/// unread too, but seeing its chat doesn't answer the ask.
pub(crate) fn seen_target(home: Option<&Summary>) -> Option<&str> {
    home.filter(|h| h.status == "done").map(|h| h.id.as_str())
}

pub(crate) fn badge(tone: Tone, unread: bool) -> Option<Badge> {
    match tone {
        Tone::Waiting => Some(Badge::Waiting),
        Tone::Failed => Some(Badge::Failed),
        Tone::Working => Some(Badge::Working),
        Tone::Quiet | Tone::Paused => unread.then_some(Badge::Unread),
    }
}

/// "software-house" as "Software house".
pub(crate) fn humanise(template: &str) -> String {
    let words = template.split(['-', '_', ' ']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let mut chars = words.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

pub(crate) fn folder_key(project: &str) -> &str {
    project.trim_end_matches(['/', '\\'])
}

/// The last component of a project path.
pub(crate) fn folder_name(key: &str) -> &str {
    key.rsplit(['/', '\\']).next().unwrap_or(key)
}

/// The first line of what the bot last said, else `fallback`.
pub(crate) fn preview(said: &str, fallback: &str) -> String {
    said.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(fallback).to_string()
}

/// "9:31" for a time today, else "Dec 3"; nothing for a chat that never moved.
pub(crate) fn clock<Tz: TimeZone>(at: i64, now: i64, tz: &Tz) -> String {
    if at <= 0 {
        return String::new();
    }
    let date = |ms: i64| DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(tz).date_naive();
    if date(at) == date(now) { day::clock(at, tz) } else { date(at).format("%b %-d").to_string() }
}

/// The row `bot` makes at `now`, from its home chat in `list` and the asks in `pending`.
pub(crate) fn row<Tz: TimeZone>(bot: &BotInfo, list: &[Summary], pending: &[Permission], now: i64, tz: &Tz) -> Row {
    let line = status::line(bot, list, pending, now);
    let home = status::home_chat(bot, list);
    let is_unread = unread(home, line.waiting());
    Row {
        id: bot.id.clone(),
        name: bot.name.clone(),
        role: humanise(&bot.template),
        project: bot.project.clone(),
        face: Face::decode(&bot.avatar),
        light: line.light,
        paused: bot.paused,
        unread: is_unread,
        badge: badge(line.tone, is_unread),
        preview: preview(home.map_or("", |h| h.recap.said.as_str()), &format!("{}{}", line.word, line.rest)),
        time: home.map(|h| clock(h.updated_at, now, tz)).unwrap_or_default(),
    }
}

fn matches(row: &Row, tab: Tab, query: &str) -> bool {
    let kept = |text: &str| text.to_lowercase().contains(query);
    (tab == Tab::All || row.unread) && (query.is_empty() || kept(&row.name) || kept(&row.role))
}

/// The folders `tab` and `query` leave, by name with the bots of no project last. A folder shuts only while nothing is
/// searched, so a match is never hidden in one.
pub(crate) fn folders(rows: &[Row], tab: Tab, query: &str, collapsed: &HashSet<String>) -> Vec<Folder> {
    let query = query.trim().to_lowercase();
    let mut out: Vec<Folder> = Vec::new();
    for (i, row) in rows.iter().enumerate().filter(|(_, r)| matches(r, tab, &query)) {
        let key = folder_key(&row.project);
        let at = match out.iter().position(|f| f.key == key) {
            Some(at) => at,
            None => {
                let open = key.is_empty() || !query.is_empty() || !collapsed.contains(key);
                out.push(Folder { key: key.to_string(), name: folder_name(key).to_string(), open, rows: Vec::new(), unread: 0 });
                out.len() - 1
            }
        };
        out[at].rows.push(i);
        out[at].unread += usize::from(row.unread);
    }
    out.sort_by_key(|f| (!f.headed(), f.name.to_lowercase(), f.key.clone()));
    out
}

pub(crate) fn unread_count(rows: &[Row]) -> usize {
    rows.iter().filter(|r| r.unread).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use agents::Recap;
    use chrono::FixedOffset;

    const MIN: i64 = 60_000;
    const HOUR: i64 = 60 * MIN;
    const DAY: i64 = 24 * HOUR;

    fn utc() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    fn entry(name: &str, project: &str) -> Row {
        Row { id: format!("bot_{name}"), name: name.into(), project: project.into(), ..Default::default() }
    }

    fn unread_entry(name: &str, project: &str) -> Row {
        Row { unread: true, ..entry(name, project) }
    }

    fn names(rows: &[Row], f: &Folder) -> Vec<String> {
        f.rows.iter().map(|&i| rows[i].name.clone()).collect()
    }

    fn bot() -> BotInfo {
        BotInfo { id: "bot_ci".into(), name: "CI Watch".into(), terminal_id: "t-home".into(), template: "software-house".into(), ..Default::default() }
    }

    fn home(status: &str, updated: i64) -> Summary {
        Summary { id: "home".into(), terminal_id: "t-home".into(), status: status.into(), attached: true, updated_at: updated, ..Default::default() }
    }

    #[test]
    fn bots_group_by_project_sorted_by_folder_name_with_the_projectless_last_and_headerless() {
        let rows = [entry("a", ""), entry("b", "/code/zeta"), entry("c", "/code/Alpha"), entry("d", "/code/zeta/")];
        let out = folders(&rows, Tab::All, "", &HashSet::new());
        let shown: Vec<(&str, Vec<String>)> = out.iter().map(|f| (f.name.as_str(), names(&rows, f))).collect();
        assert_eq!(shown, [("Alpha", vec!["c".to_string()]), ("zeta", vec!["b".into(), "d".into()]), ("", vec!["a".into()])]);
        assert!(out[0].headed() && out[1].headed() && !out[2].headed());
    }

    #[test]
    fn a_folder_name_is_the_last_component_of_its_path() {
        assert_eq!(folder_name("/Users/me/code/app-ios"), "app-ios");
        assert_eq!(folder_name(r"C:\code\app"), "app");
        assert_eq!(folder_name("app"), "app");
    }

    #[test]
    fn a_collapsed_folder_stays_listed_but_shut() {
        let rows = [entry("a", "/p/one"), entry("b", "/p/two")];
        let out = folders(&rows, Tab::All, "", &HashSet::from(["/p/one".to_string()]));
        assert_eq!(out.iter().map(|f| f.open).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn a_search_opens_every_folder_so_no_match_hides_in_a_shut_one() {
        let rows = [entry("Planner", "/p/one")];
        let out = folders(&rows, Tab::All, "plan", &HashSet::from(["/p/one".to_string()]));
        assert!(out[0].open);
    }

    #[test]
    fn a_search_keeps_bots_whose_name_or_role_holds_it_ignoring_case_and_drops_empty_folders() {
        let rows = [entry("Planner", "/p/one"), Row { role: "Software house".into(), ..entry("Dev", "/p/two") }, entry("QA", "/p/three")];
        let by = |q: &str| folders(&rows, Tab::All, q, &HashSet::new()).iter().flat_map(|f| names(&rows, f)).collect::<Vec<_>>();
        assert_eq!(by("PLAN"), ["Planner"]);
        assert_eq!(by("  house "), ["Dev"]);
        assert_eq!(by("zzz"), Vec::<String>::new());
        assert_eq!(by("").len(), 3);
    }

    #[test]
    fn the_unread_tab_lists_only_unread_bots_and_the_count_matches() {
        let rows = [entry("a", "/p/one"), unread_entry("b", "/p/one"), unread_entry("c", ""), entry("d", "/p/two")];
        let out = folders(&rows, Tab::New, "", &HashSet::new());
        assert_eq!(out.iter().flat_map(|f| names(&rows, f)).collect::<Vec<_>>(), ["b", "c"]);
        assert_eq!(out[0].unread, 1);
        assert_eq!(unread_count(&rows), 2);
    }

    #[test]
    fn a_bot_is_unread_when_its_home_chat_is_done_or_it_waits_on_you() {
        assert!(unread(Some(&home("done", 0)), false));
        assert!(unread(Some(&home("idle", 0)), true));
        assert!(unread(None, true));
        assert!(!unread(Some(&home("idle", 0)), false));
        assert!(!unread(Some(&home("working", 0)), false));
        assert!(!unread(None, false));
    }

    #[test]
    fn mark_as_read_speaks_for_a_home_chat_that_finished_and_for_no_other() {
        assert_eq!(seen_target(Some(&home("done", 0))), Some("home"));
        assert_eq!(seen_target(Some(&home("needsYou", 0))), None);
        assert_eq!(seen_target(None), None);
    }

    #[test]
    fn a_badge_names_the_most_pressing_state_and_a_quiet_bot_shows_a_dot_only_when_unread() {
        assert_eq!(badge(Tone::Waiting, true), Some(Badge::Waiting));
        assert_eq!(badge(Tone::Failed, true), Some(Badge::Failed));
        assert_eq!(badge(Tone::Working, true), Some(Badge::Working));
        assert_eq!(badge(Tone::Quiet, true), Some(Badge::Unread));
        assert_eq!(badge(Tone::Quiet, false), None);
        assert_eq!(badge(Tone::Paused, false), None);
    }

    #[test]
    fn a_template_reads_as_a_role() {
        assert_eq!(humanise("software-house"), "Software house");
        assert_eq!(humanise("ci_watcher"), "Ci watcher");
        assert_eq!(humanise("Dep reviewer"), "Dep reviewer");
        assert_eq!(humanise("-"), "");
        assert_eq!(humanise(""), "");
    }

    #[test]
    fn a_time_today_reads_as_the_clock_and_an_earlier_day_as_its_date() {
        let now = 20_000 * DAY + 15 * HOUR;
        assert_eq!(clock(now - 6 * HOUR - 29 * MIN, now, &utc()), "8:31");
        assert_eq!(clock(now - 15 * HOUR - 1, now, &utc()), "Oct 3");
        assert_eq!(clock(0, now, &utc()), "");
    }

    #[test]
    fn the_day_turns_over_at_midnight_in_the_readers_zone() {
        let now = 20_000 * DAY + 30 * MIN;
        let west = FixedOffset::west_opt(3600).unwrap();
        assert_eq!(clock(now - HOUR, now, &utc()), "Oct 3");
        assert_eq!(clock(now - HOUR, now, &west), "22:30");
    }

    #[test]
    fn a_preview_is_the_first_line_said_else_the_status_line() {
        assert_eq!(preview("\n  Merged the fix.\nNext, CI.", "Idle"), "Merged the fix.");
        assert_eq!(preview("  \n ", "Finished 5m ago"), "Finished 5m ago");
        assert_eq!(preview("", "Idle"), "Idle");
    }

    #[test]
    fn a_row_carries_the_role_the_time_the_preview_and_the_unread_badge_of_its_home_chat() {
        let now = 20_000 * DAY + 12 * HOUR;
        let chat = Summary { recap: Recap { said: "All green.\nSecond line".into(), ..Default::default() }, ..home("done", now - 5 * MIN) };
        let r = row(&bot(), &[chat], &[], now, &utc());
        assert_eq!((r.role.as_str(), r.time.as_str(), r.preview.as_str()), ("Software house", "11:55", "All green."));
        assert_eq!((r.unread, r.badge), (true, Some(Badge::Unread)));
    }

    #[test]
    fn a_bot_waiting_on_you_is_unread_with_the_waiting_badge_and_says_so_when_it_has_said_nothing() {
        let r = row(&bot(), &[home("needsYou", 5)], &[], 5, &utc());
        assert_eq!((r.unread, r.badge, r.preview.as_str()), (true, Some(Badge::Waiting), "Waiting on you"));
    }

    #[test]
    fn a_bot_with_no_home_chat_has_no_time_and_no_unread() {
        let r = row(&BotInfo { terminal_id: String::new(), ..bot() }, &[], &[], 5, &utc());
        assert_eq!((r.time.as_str(), r.unread, r.badge, r.preview.as_str()), ("", false, None, "Idle"));
    }
}
