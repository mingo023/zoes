//! What the Activity view shows, over plain data: which entries a filter keeps, how they group by day, and how each
//! reads: its state word, its meta line, its time and its one button.

use agents::bots::ActivityEntry;
use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Timelike};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Filter {
    #[default]
    Everything,
    Tickets,
    Runs,
    Handoffs,
    Memory,
    Attention,
}

impl Filter {
    pub(crate) const ALL: [Filter; 6] = [Filter::Everything, Filter::Tickets, Filter::Runs, Filter::Handoffs, Filter::Memory, Filter::Attention];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Filter::Everything => "Everything",
            Filter::Tickets => "Tickets",
            Filter::Runs => "Runs",
            Filter::Handoffs => "Handoffs",
            Filter::Memory => "Memory changes",
            Filter::Attention => "Only what failed or needs me",
        }
    }

    pub(crate) fn takes(self, e: &ActivityEntry) -> bool {
        match self {
            Filter::Everything => true,
            Filter::Tickets => e.kind == "ticket",
            Filter::Runs => e.kind == "run",
            Filter::Handoffs => e.kind == "handoff",
            Filter::Memory => e.kind == "memory",
            Filter::Attention => matches!(word(e).1, Tone::Failed | Tone::Needs) || e.state == "noanswer",
        }
    }
}

/// How many entries each filter in `Filter::ALL` keeps.
pub(crate) fn counts(entries: &[ActivityEntry]) -> [usize; 6] {
    Filter::ALL.map(|f| entries.iter().filter(|e| f.takes(e)).count())
}

/// The colour of a state word and of its mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Working,
    Needs,
    Failed,
    Done,
    Review,
    Merged,
    Quiet,
}

/// The state word of an entry and its tone: a ticket by where the Board has it, a run by how it ended.
pub(crate) fn word(e: &ActivityEntry) -> (&'static str, Tone) {
    match (e.kind.as_str(), e.state.as_str()) {
        ("ticket", "todo") => ("To do", Tone::Quiet),
        ("ticket", "queued") => ("Queued", Tone::Quiet),
        ("ticket", "closed") if e.closed_why == "merged" => ("Merged", Tone::Merged),
        ("ticket", "closed") => ("Closed", Tone::Quiet),
        ("ticket", _) => match e.status.as_str() {
            "starting" | "working" => ("Working", Tone::Working),
            "needsYou" | "stopped" => ("Needs you", Tone::Needs),
            "failed" => ("Failed", Tone::Failed),
            "done" => ("Done", Tone::Done),
            _ => ("In review", Tone::Review),
        },
        ("run", "working") => ("Working", Tone::Working),
        ("run", "done") => ("Done", Tone::Done),
        ("run", "quiet") => ("Quiet", Tone::Quiet),
        ("run", "failed") => ("Failed", Tone::Failed),
        ("handoff", "answered") => ("Answered", Tone::Done),
        ("handoff", "noanswer") => ("No answer", Tone::Quiet),
        ("handoff", _) => ("Sent", Tone::Quiet),
        _ => ("Memory", Tone::Quiet),
    }
}

/// What the Board and git know of a ticket, which the entry itself doesn't carry.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Facts {
    pub(crate) project: String,
    pub(crate) pr: Option<u32>,
    pub(crate) diff: Option<(usize, usize)>,
}

/// The meta line under a title: the state word, in its colour, then the rest.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Meta {
    pub(crate) word: &'static str,
    pub(crate) tone: Tone,
    pub(crate) rest: String,
    pub(crate) diff: Option<(usize, usize)>,
}

pub(crate) fn meta(e: &ActivityEntry, facts: &Facts) -> Meta {
    let (word, tone) = word(e);
    let mut parts = Vec::new();
    let mut diff = None;
    match e.kind.as_str() {
        "ticket" => {
            parts.push("Ticket".to_string());
            parts.extend(Some(facts.project.clone()).filter(|p| !p.is_empty()));
            if e.state == "closed" && e.closed_why == "closed" {
                parts.push("closed by you".into());
            } else if let Some(pr) = facts.pr {
                parts.push(format!("PR #{pr}"));
                diff = facts.diff;
            }
        }
        "run" => {
            parts.push("Run".into());
            parts.push(trigger(&e.trigger).into());
            parts.extend(took(e));
        }
        "handoff" => {
            parts.push("Handoff".into());
            parts.push(if e.state == "sent" { "no answer yet".into() } else { e.detail.clone() });
        }
        _ => parts.push(e.detail.clone()),
    }
    parts.retain(|p| !p.is_empty());
    let rest = parts.iter().map(|p| format!(" · {p}")).collect();
    Meta { word, tone, rest, diff }
}

pub(crate) fn trigger(t: &str) -> &'static str {
    match t {
        "webhook" => "webhook",
        "manual" => "run now",
        "ticket" => "ticket wake",
        _ => "schedule",
    }
}

/// "48s", "1m 52s", "1h 5m"; none for a run still going or one that ended in under a second.
pub(crate) fn took(e: &ActivityEntry) -> Option<String> {
    let secs = (e.ended_at - e.at) / 1000;
    if e.ended_at <= 0 || secs < 1 {
        return None;
    }
    Some(match secs {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m {}s", s / 60, s % 60),
        s => format!("{}h {}m", s / 3600, s % 3600 / 60),
    })
}

/// The row's one small button: Undo on a memory change that can be, Run again on a failed run of a wake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Button {
    Undo,
    RunAgain,
}

impl Button {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Button::Undo => "Undo",
            Button::RunAgain => "Run again",
        }
    }
}

pub(crate) fn button(e: &ActivityEntry) -> Option<Button> {
    match e.kind.as_str() {
        "memory" if !e.undo.is_empty() => Some(Button::Undo),
        "run" if e.state == "failed" && !e.automation_id.is_empty() => Some(Button::RunAgain),
        _ => None,
    }
}

/// What pressing the row does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Open {
    Ticket(String),
    Run(String),
}

pub(crate) fn open(e: &ActivityEntry) -> Option<Open> {
    match e.kind.as_str() {
        "ticket" if !e.ticket_id.is_empty() => Some(Open::Ticket(e.ticket_id.clone())),
        "run" => Some(Open::Run(e.id.clone())),
        _ => None,
    }
}

/// A row of the flat list: a day's heading, or an entry by its index in the entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Day(String),
    Entry(usize),
}

/// The entries `filter` keeps, newest first, under a heading for each day (or week) they fall in.
pub(crate) fn items<Tz: TimeZone>(entries: &[ActivityEntry], filter: Filter, now: i64, tz: &Tz) -> Vec<Item> {
    let mut out = Vec::new();
    let mut last = String::new();
    for (i, e) in entries.iter().enumerate().filter(|(_, e)| filter.takes(e)) {
        let label = day_label(e.at, now, tz);
        if label != last {
            out.push(Item::Day(label.clone()));
            last = label;
        }
        out.push(Item::Entry(i));
    }
    out
}

fn day<Tz: TimeZone>(ms: i64, tz: &Tz) -> NaiveDate {
    DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(tz).date_naive()
}

fn monday(d: NaiveDate) -> NaiveDate {
    d - chrono::Duration::days(i64::from(d.weekday().num_days_from_monday()))
}

/// "Today", "Yesterday", a day this week by its date ("Nov 30"), "Last week", or an older day by its date.
pub(crate) fn day_label<Tz: TimeZone>(at: i64, now: i64, tz: &Tz) -> String {
    let (d, today) = (day(at, tz), day(now, tz));
    let date = if d.year() == today.year() { d.format("%b %-d") } else { d.format("%b %-d, %Y") };
    match (today - d).num_days() {
        i64::MIN..=0 => "Today".into(),
        1 => "Yesterday".into(),
        _ if d >= monday(today) => date.to_string(),
        _ if d >= monday(today) - chrono::Duration::days(7) => "Last week".into(),
        _ => date.to_string(),
    }
}

/// "9:31" for a day this week, a date ("Nov 27") for an earlier one.
pub(crate) fn when<Tz: TimeZone>(at: i64, now: i64, tz: &Tz) -> String {
    if day(at, tz) >= monday(day(now, tz)) {
        return clock(at, tz);
    }
    day(at, tz).format("%b %-d").to_string()
}

/// "9:31", with no leading zero on the hour.
pub(crate) fn clock<Tz: TimeZone>(ms: i64, tz: &Tz) -> String {
    let at = DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(tz);
    format!("{}:{:02}", at.hour(), at.minute())
}

/// "Run · Dec 1, 9:00".
pub(crate) fn run_title<Tz: TimeZone>(at: i64, tz: &Tz) -> String {
    format!("Run · {}, {}", day(at, tz).format("%b %-d"), clock(at, tz))
}

/// The run detail's line: "Done · schedule · took 1m 52s · Claude Code on This Mac".
pub(crate) fn run_line(e: &ActivityEntry, agent: Option<&str>) -> String {
    let mut parts = vec![word(e).0.to_string(), trigger(&e.trigger).to_string()];
    parts.extend(took(e).map(|t| format!("took {t}")));
    parts.extend(agent.map(str::to_string));
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn tz() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    /// 2026-12-02 is a Wednesday.
    fn at(month: u32, d: u32, h: u32, m: u32) -> i64 {
        tz().with_ymd_and_hms(2026, month, d, h, m, 0).unwrap().timestamp_millis()
    }

    fn entry(kind: &str, state: &str) -> ActivityEntry {
        ActivityEntry { id: format!("{kind}:1"), kind: kind.into(), state: state.into(), ..Default::default() }
    }

    fn ticket(state: &str, status: &str, closed_why: &str) -> ActivityEntry {
        ActivityEntry { ticket_id: "t1".into(), number: 42, status: status.into(), closed_why: closed_why.into(), ..entry("ticket", state) }
    }

    #[test]
    fn a_ticket_reads_by_where_the_board_has_it() {
        let words = |e: ActivityEntry| word(&e).0;
        assert_eq!(words(ticket("todo", "", "")), "To do");
        assert_eq!(words(ticket("queued", "", "")), "Queued");
        assert_eq!(words(ticket("live", "working", "")), "Working");
        assert_eq!(words(ticket("live", "needsYou", "")), "Needs you");
        assert_eq!(words(ticket("live", "failed", "")), "Failed");
        assert_eq!(words(ticket("live", "idle", "")), "In review");
        assert_eq!(words(ticket("closed", "", "merged")), "Merged");
        assert_eq!(words(ticket("closed", "", "closed")), "Closed");
    }

    #[test]
    fn a_ticket_meta_names_its_project_pr_and_diff_and_an_owner_close() {
        let facts = Facts { project: "zoes".into(), pr: Some(418), diff: Some((18, 6)) };
        let m = meta(&ticket("live", "idle", ""), &facts);
        assert_eq!((m.word, m.rest.as_str(), m.diff), ("In review", " · Ticket · zoes · PR #418", Some((18, 6))));
        let m = meta(&ticket("closed", "", "closed"), &Facts { project: "pocketd".into(), ..Default::default() });
        assert_eq!((m.word, m.rest.as_str(), m.diff), ("Closed", " · Ticket · pocketd · closed by you", None));
        assert_eq!(meta(&ticket("queued", "", ""), &Facts::default()).rest, " · Ticket");
    }

    #[test]
    fn a_run_meta_says_what_woke_it_and_how_long_it_took() {
        let run = ActivityEntry { trigger: "schedule".into(), at: at(12, 1, 9, 0), ended_at: at(12, 1, 9, 1) + 52_000, ..entry("run", "done") };
        assert_eq!(meta(&run, &Facts::default()).rest, " · Run · schedule · 1m 52s");
        let going = ActivityEntry { trigger: "manual".into(), at: 5, ..entry("run", "working") };
        assert_eq!(meta(&going, &Facts::default()).rest, " · Run · run now");
        assert_eq!(trigger("ticket"), "ticket wake");
    }

    #[test]
    fn a_handoff_says_no_answer_yet_until_it_has_one() {
        assert_eq!(meta(&entry("handoff", "sent"), &Facts::default()).rest, " · Handoff · no answer yet");
        let answered = ActivityEntry { detail: "only devDependencies changed".into(), ..entry("handoff", "answered") };
        let m = meta(&answered, &Facts::default());
        assert_eq!((m.word, m.rest.as_str()), ("Answered", " · Handoff · only devDependencies changed"));
        assert_eq!(word(&entry("handoff", "noanswer")).0, "No answer");
    }

    #[test]
    fn a_memory_change_says_where_it_came_from() {
        let e = ActivityEntry { detail: "from #42 merged".into(), ..entry("memory", "added") };
        assert_eq!((meta(&e, &Facts::default()).word, meta(&e, &Facts::default()).rest), ("Memory", " · from #42 merged".to_string()));
    }

    #[test]
    fn a_run_takes_time_only_once_it_ended() {
        let run = |secs: i64, ended: bool| ActivityEntry { at: 1000, ended_at: if ended { 1000 + secs * 1000 } else { 0 }, ..entry("run", "done") };
        assert_eq!(took(&run(48, true)), Some("48s".into()));
        assert_eq!(took(&run(112, true)), Some("1m 52s".into()));
        assert_eq!(took(&run(3900, true)), Some("1h 5m".into()));
        assert_eq!((took(&run(0, true)), took(&run(30, false))), (None, None));
    }

    #[test]
    fn only_an_undoable_memory_change_or_a_failed_run_of_a_wake_has_a_button() {
        let undoable = ActivityEntry { undo: "mch_1".into(), ..entry("memory", "added") };
        assert_eq!(button(&undoable), Some(Button::Undo));
        assert_eq!(button(&entry("memory", "added")), None);
        let failed = ActivityEntry { automation_id: "auto1".into(), ..entry("run", "failed") };
        assert_eq!(button(&failed), Some(Button::RunAgain));
        assert_eq!(button(&entry("run", "failed")), None, "a ticket wake can't be run again");
        assert_eq!(button(&ActivityEntry { automation_id: "auto1".into(), ..entry("run", "done") }), None);
    }

    #[test]
    fn a_ticket_row_opens_its_ticket_and_a_run_row_its_detail() {
        assert_eq!(open(&ticket("todo", "", "")), Some(Open::Ticket("t1".into())));
        assert_eq!(open(&entry("run", "done")), Some(Open::Run("run:1".into())));
        assert_eq!(open(&entry("memory", "added")), None);
        assert_eq!(open(&entry("handoff", "sent")), None);
    }

    #[test]
    fn a_filter_keeps_its_kind_and_attention_keeps_what_failed_or_needs_the_owner() {
        let entries = [
            ticket("live", "needsYou", ""),
            ticket("live", "idle", ""),
            entry("run", "failed"),
            entry("run", "done"),
            entry("handoff", "noanswer"),
            entry("handoff", "answered"),
            entry("memory", "added"),
        ];
        assert_eq!(counts(&entries), [7, 2, 2, 2, 1, 3]);
    }

    #[test]
    fn days_group_as_today_yesterday_dated_this_week_then_last_week() {
        let now = at(12, 2, 11, 6);
        let label = |m, d| day_label(at(m, d, 9, 0), now, &tz());
        assert_eq!(label(12, 2), "Today");
        assert_eq!(label(12, 1), "Yesterday");
        assert_eq!(label(11, 30), "Nov 30");
        assert_eq!(label(11, 27), "Last week");
        assert_eq!(label(11, 23), "Last week");
        assert_eq!(label(11, 22), "Nov 22");
        assert_eq!(day_label(tz().with_ymd_and_hms(2025, 12, 30, 9, 0, 0).unwrap().timestamp_millis(), now, &tz()), "Dec 30, 2025");
    }

    #[test]
    fn a_time_shows_as_a_clock_this_week_and_a_date_before() {
        let now = at(12, 2, 11, 6);
        assert_eq!(when(at(12, 2, 9, 31), now, &tz()), "9:31");
        assert_eq!(when(at(12, 1, 9, 0), now, &tz()), "9:00");
        assert_eq!(when(at(11, 27, 9, 0), now, &tz()), "Nov 27");
    }

    #[test]
    fn the_list_puts_a_heading_before_each_day_and_leaves_out_what_the_filter_drops() {
        let now = at(12, 2, 11, 6);
        let mut entries = vec![entry("run", "done"), entry("memory", "added"), entry("run", "failed"), entry("run", "done")];
        for (e, when) in entries.iter_mut().zip([at(12, 2, 11, 5), at(12, 2, 9, 0), at(12, 1, 9, 0), at(11, 26, 9, 0)]) {
            e.at = when;
        }
        let day = |s: &str| Item::Day(s.into());
        assert_eq!(
            items(&entries, Filter::Everything, now, &tz()),
            [day("Today"), Item::Entry(0), Item::Entry(1), day("Yesterday"), Item::Entry(2), day("Last week"), Item::Entry(3)]
        );
        assert_eq!(items(&entries, Filter::Attention, now, &tz()), [day("Yesterday"), Item::Entry(2)]);
        assert_eq!(items(&entries, Filter::Handoffs, now, &tz()), []);
    }

    #[test]
    fn a_run_detail_is_titled_by_its_start_and_lines_up_its_facts() {
        let run = ActivityEntry { trigger: "schedule".into(), at: at(12, 1, 9, 0), ended_at: at(12, 1, 9, 1) + 52_000, ..entry("run", "done") };
        assert_eq!(run_title(run.at, &tz()), "Run · Dec 1, 9:00");
        assert_eq!(run_line(&run, Some("Claude Code on This Mac")), "Done · schedule · took 1m 52s · Claude Code on This Mac");
        assert_eq!(run_line(&run, None), "Done · schedule · took 1m 52s");
    }
}
