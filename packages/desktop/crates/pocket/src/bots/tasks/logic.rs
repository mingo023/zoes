//! What the Tasks page says and in which order, over plain rows: each state's word and mark, a row's lines, the list's
//! lines, and the task that comes next.

use agents::Usage;
use agents::bots::work::{Scope, TaskKey, WorkCounts, WorkFilter, WorkRound, WorkRow, WorkRun, WorkTask, WorkTotals};
use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::time::{Duration, Instant};
use theme::{GOAL_TEXT, SUCCESS_TEXT, TEXT_2, Token, WAITING_TEXT, WORKING};

/// A state this app doesn't know reads as pocketd sent it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub icon: &'static str,
    pub color: Token,
}

pub(crate) const STATES: [&str; 6] = ["needs", "review", "working", "planned", "approved", "closed"];

pub(crate) fn look(state: &str) -> Look {
    let (icon, color) = match state {
        "needs" => ("task-needs", WAITING_TEXT),
        "review" => ("task-all", GOAL_TEXT),
        "working" => ("task-working", WORKING),
        "approved" => ("task-done", SUCCESS_TEXT),
        "closed" => ("task-stopped", TEXT_2),
        _ => ("task-todo", TEXT_2),
    };
    Look { icon, color }
}

pub(crate) fn word(state: &str) -> &str {
    match state {
        "needs" => "Needs you",
        "review" => "To review",
        "working" => "Working",
        "planned" => "Planned",
        "approved" => "Approved",
        "closed" => "Closed",
        other => other,
    }
}

pub(crate) fn count(counts: &WorkCounts, state: &str) -> u32 {
    match state {
        "needs" => counts.needs,
        "review" => counts.review,
        "working" => counts.working,
        "planned" => counts.planned,
        "approved" => counts.approved,
        "closed" => counts.closed,
        _ => 0,
    }
}

pub(crate) fn waits(row: &WorkRow) -> bool {
    matches!(row.state.as_str(), "needs" | "review")
}

fn join(said: &str, more: &str) -> String {
    match (said.is_empty(), more.is_empty()) {
        (_, true) => said.into(),
        (true, _) => more.into(),
        _ => format!("{said} · {more}"),
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum On {
    Page,
    Gutter,
    Other,
}

/// From the diff's gutter, where a new note leaves the focus, it takes only Send back's.
pub(super) fn hears(key: &str, modified: bool, on: On) -> bool {
    !modified && (on == On::Page || on == On::Gutter && key == "s")
}

/// One held down acts once; only the steps through the list repeat.
pub(super) fn acts_once(key: &str) -> bool {
    matches!(key, "a" | "s" | "c" | "/" | "enter")
}

pub(crate) fn waiting_for(row: &WorkRow, bot: &str) -> String {
    match (row.reason.as_str(), row.queue) {
        ("start", _) => "Starts when you say so".into(),
        (_, Some(q)) => format!("{} in {bot}’s queue", q.position),
        ("paused", _) => format!("{bot} is paused"),
        _ => join(&row.reason, &row.reason_text),
    }
}

pub(super) fn planned(row: &WorkRow, bot: &str, paused: bool) -> (String, String) {
    if !paused {
        let said = if row.reason == "start" { format!("{bot} suggested this task.") } else { format!("Starts when {bot} has a free slot.") };
        return (waiting_for(row, bot), said);
    }
    let sent_back = row.round > 1 && row.queue.is_none_or(|q| q.position == 1);
    let next = if sent_back { "This task will start first when you wake it." } else { "Active runs can finish." };
    match row.queue {
        Some(q) => (format!("{} in {bot}’s queue", q.position), format!("{bot} is paused. {next}")),
        None => (format!("{bot} is paused"), next.into()),
    }
}

pub(crate) fn failure(said: &str, why: &str) -> (String, Option<String>) {
    match why.trim() {
        "" => (said.into(), None),
        whole if whole.starts_with("Couldn’t ") || whole.starts_with("Couldn't ") => (whole.into(), None),
        why => (said.into(), Some(why.into())),
    }
}

pub(crate) fn reason(row: &WorkRow) -> String {
    let text = row.reason_text.as_str();
    match row.reason.as_str() {
        "failed" => join("Failed", text),
        "start_failed" => join("Couldn’t start twice", text),
        "not_handed_in" => "Stopped without handing in".into(),
        "stopped" => "You stopped it".into(),
        "branch_gone" => "Can’t continue · Missing branch".into(),
        "branch_elsewhere" => "Can’t continue · Branch in use".into(),
        "reopened" => "Reopened".into(),
        "owner" => "Closed by you".into(),
        "nothing" => join("Nothing to review", text),
        "before" => join("From before tasks", text),
        "replaced" => "Replaced by the next run".into(),
        other => join(other, text),
    }
}

fn code(text: &str) -> String {
    if text.contains('`') { format!("`` {text} ``") } else { format!("`{text}`") }
}

/// A blocked branch's `reason_text` is only its folder, or its name when it is gone.
pub(crate) fn reason_said(row: &WorkRow) -> String {
    let (text, branch) = (row.reason_text.as_str(), row.reason_branch.as_str());
    match row.reason.as_str() {
        "stopped" | "reopened" | "not_handed_in" => String::new(),
        "branch_gone" => format!("Branch {} is gone.", code(if branch.is_empty() { text } else { branch })),
        "branch_elsewhere" if branch.is_empty() => format!("The branch is checked out in {}.", code(text)),
        "branch_elsewhere" => format!("Branch {} is checked out in {}.", code(branch), code(text)),
        _ => text.into(),
    }
}

pub(crate) fn preview(row: &WorkRow, bot: &str) -> String {
    let said = match row.state.as_str() {
        "planned" => waiting_for(row, bot),
        "needs" if matches!(row.reason.as_str(), "question" | "permission") => row.preview.clone(),
        "review" | "approved" => String::new(),
        "closed" if row.reason == "owner" => String::new(),
        "needs" | "closed" => reason(row),
        "working" => match row.reason.as_str() {
            "handing_in" => "Handing in".into(),
            "reminded" => format!("{bot} hasn’t handed in yet"),
            "paused" => format!("{bot} is paused"),
            _ => row.preview.clone(),
        },
        _ => row.preview.clone(),
    };
    plain(&said)
}

pub(crate) fn tall(row: &WorkRow) -> bool {
    row.copy || !preview(row, "").is_empty()
}

fn plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").replace("**", "").replace('`', "")
}

pub(crate) fn requester(row: &WorkRow, bot: &str) -> String {
    match row.origin.as_str() {
        "owner" => "You".into(),
        "schedule" => join("Schedule", &row.origin_name),
        "webhook" => join("Webhook", &row.origin_name),
        "suggestion" => format!("Suggested by {bot}"),
        "bot" if row.origin_name.is_empty() => bot.into(),
        "bot" => row.origin_name.clone(),
        other => join(other, &row.origin_name),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    Heading(String),
    Row(usize),
}

pub(crate) fn lines(rows: &[WorkRow]) -> Vec<Line> {
    let mut out = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        if i == 0 || rows[i - 1].state != r.state {
            out.push(Line::Heading(r.state.clone()));
        }
        out.push(Line::Row(i));
    }
    out
}

/// A row is also named by its height, so a change of it measures the row again.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum LineId {
    Heading(String),
    Row(TaskKey, bool),
}

const HEADING: f32 = 32.;
const SHORT: f32 = 54.;
const TALL: f32 = 72.;

impl LineId {
    pub(crate) fn height(&self) -> f32 {
        match self {
            LineId::Heading(_) => HEADING,
            LineId::Row(_, tall) => row_height(*tall),
        }
    }

    pub(crate) fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (LineId::Row(a, _), LineId::Row(b, _)) => a == b,
            _ => self == other,
        }
    }
}

pub(crate) fn row_height(tall: bool) -> f32 {
    if tall { TALL } else { SHORT }
}

/// `top` is a line and how much of it is above the view.
pub(crate) fn place(lines: &[LineId], top: (usize, f32), ix: usize) -> f32 {
    let sum = |r: Range<usize>| lines.get(r).unwrap_or_default().iter().map(LineId::height).sum::<f32>();
    if ix >= top.0 { sum(top.0..ix) - top.1 } else { -sum(ix..top.0) - top.1 }
}

/// The list knows only the heights it has drawn, so it can't tell for a line that just came.
pub(crate) fn shown_from(lines: &[LineId], top: (usize, f32), view: f32, ix: usize) -> Option<(usize, f32)> {
    let head = if ix > 0 && matches!(lines[ix - 1], LineId::Heading(_)) { ix - 1 } else { ix };
    if view <= 0. || place(lines, top, head) < 0. {
        return Some((head, 0.));
    }
    let below = place(lines, top, ix) + lines[ix].height() - view;
    if below <= 0. {
        return None;
    }
    let (mut from, mut offset) = (top.0, top.1 + below);
    while offset >= lines[from].height() {
        offset -= lines[from].height();
        from += 1;
    }
    Some((from, offset))
}

pub(crate) fn within(lines: &[LineId], top: (usize, f32), y: f32, h: f32) -> Range<usize> {
    let mut at = place(lines, top, 0);
    let (mut from, mut to) = (lines.len(), lines.len());
    for (i, line) in lines.iter().enumerate() {
        if at >= y + h {
            to = i;
            break;
        }
        at += line.height();
        if at > y {
            from = from.min(i);
        }
    }
    from.min(to)..to
}

pub(crate) fn line_ids(lines: &[Line], rows: &[WorkRow]) -> Vec<LineId> {
    let id = |l: &Line| match l {
        Line::Heading(state) => LineId::Heading(state.clone()),
        Line::Row(i) => LineId::Row(rows[*i].key(), tall(&rows[*i])),
    };
    lines.iter().map(id).collect()
}

pub(crate) fn splice<T: PartialEq>(old: &[T], new: &[T]) -> Option<(Range<usize>, usize)> {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (gone, came) = (head..old.len() - tail, new.len() - tail - head);
    (!gone.is_empty() || came > 0).then_some((gone, came))
}

pub(crate) fn kept<T>(old: &[T], new: &[T], top: usize, same: impl Fn(&T, &T) -> bool) -> Option<(usize, bool)> {
    old[top..].iter().enumerate().find_map(|(n, was)| Some((new.iter().position(|is| same(was, is))?, n == 0)))
}

pub(crate) fn changed_state(before: &[WorkRow], now: &[WorkRow], key: &TaskKey) -> bool {
    let state = |rows: &[WorkRow]| rows.iter().find(|r| r.key() == *key).map(|r| r.state.clone());
    state(before) != state(now)
}

/// The projects of `rows` with their names, by name.
pub(crate) fn projects<'a>(rows: impl Iterator<Item = &'a WorkRow>) -> Vec<(String, String)> {
    let named: BTreeMap<&str, &str> = rows.filter(|r| !r.project.is_empty()).map(|r| (r.project.as_str(), r.project_name.as_str())).collect();
    let mut out: Vec<(String, String)> = named.into_iter().map(|(id, name)| (id.to_string(), name.to_string())).collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

const MOVES: usize = 3;

pub(crate) fn moved(before: &[WorkRow], now: &[WorkRow]) -> (Vec<TaskKey>, Option<usize>) {
    fn place(r: &WorkRow) -> (&str, &str, &str) {
        (&r.bot_id, &r.task_id, &r.state)
    }
    let (was, is): (HashSet<_>, HashSet<_>) = (before.iter().map(place).collect(), now.iter().map(place).collect());
    let came: Vec<TaskKey> = now.iter().filter(|r| !was.contains(&place(r))).map(WorkRow::key).take(MOVES + 1).collect();
    let left: Vec<usize> = (0..before.len()).filter(|i| !is.contains(&place(&before[*i]))).take(2).collect();
    if came.len() > MOVES {
        return (Vec::new(), None);
    }
    (came, if let [one] = left[..] { Some(one) } else { None })
}

/// Where on a task the owner lands back from a run's session.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Returned<'a> {
    Run(&'a str),
    Runs,
    Title,
}

pub(super) fn returned<'a>(runs: &[WorkRun], run: &'a str) -> Returned<'a> {
    match runs {
        [] => Returned::Title,
        _ if runs.iter().any(|r| r.id == run) => Returned::Run(run),
        _ => Returned::Runs,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Way {
    Queue,
    Bot,
}

#[derive(Clone, Copy)]
pub(crate) struct Came {
    pub from_bot: bool,
    pub direct: bool,
    pub narrow: bool,
    pub reading: bool,
}

pub(crate) fn way_back(came: Came) -> Option<Way> {
    let to_bot = came.from_bot.then_some(Way::Bot);
    if came.narrow && came.reading && !(came.from_bot && came.direct) { Some(Way::Queue) } else { to_bot }
}

pub(crate) const NARROW: f32 = 700.;

pub(crate) fn list_width(width: f32) -> f32 {
    match width {
        w if w <= 880. => 270.,
        w if w <= 1030. => 290.,
        w => (w * 0.29).clamp(300., 376.),
    }
}

pub(crate) fn inset(width: f32) -> f32 {
    match width {
        w if w <= 880. => 14.,
        w if w <= 1030. => 18.,
        _ => 24.,
    }
}

pub(crate) fn title_size(width: f32) -> f32 {
    (width * 0.02).clamp(22., 26.)
}

pub(crate) fn round_picks(row: &WorkRow, rounds: &[WorkRound]) -> Vec<(u32, String, String)> {
    let mut picks: Vec<_> = rounds.iter().map(|r| (r.round, r.by.clone(), super::page::clock(r.at))).collect();
    picks.sort_by_key(|p| std::cmp::Reverse(p.0));
    if picks.first().is_none_or(|p| p.0 < row.round) {
        picks.insert(0, (row.round, String::new(), word(&row.state).to_string()));
    }
    picks
}

pub(crate) fn first_waiting(rows: &[WorkRow]) -> Option<TaskKey> {
    rows.iter().find(|r| waits(r) && !r.copy).map(WorkRow::key)
}

/// Whether `now` is `before` with the search emptied and nothing else changed.
pub(crate) fn emptied(before: &WorkFilter, now: &WorkFilter) -> bool {
    now.query.is_empty() && !before.query.is_empty() && *now == WorkFilter { query: String::new(), ..before.clone() }
}

/// What to open once a changed filter's rows are in, `Some(None)` for nothing; `None` leaves the page as it is.
pub(crate) fn after_filter(rows: &[WorkRow], open: Option<&TaskKey>, emptied: bool) -> Option<Option<TaskKey>> {
    let stays = emptied || rows.iter().any(|r| Some(&r.key()) == open);
    (!stays).then(|| first_waiting(rows).or_else(|| rows.first().map(WorkRow::key)))
}

/// Whether the page has no task to show and no filter to blame, so it says so in one place. The rows a changed filter
/// asked for are still to come, and its search keeps the focus meanwhile.
pub(crate) fn bare(shows: bool, filter: &WorkFilter, refiltered: bool) -> bool {
    !shows && !refiltered && *filter == WorkFilter::default()
}

pub(crate) fn queue_after(rows: &[WorkRow], open: &TaskKey) -> Vec<TaskKey> {
    let at = rows.iter().position(|r| r.key() == *open).map_or(0, |i| i + 1);
    rows[at..].iter().chain(&rows[..at]).filter(|r| waits(r) && !r.copy && r.key() != *open).map(WorkRow::key).collect()
}

pub(crate) fn advance(saved: &[TaskKey], rows: &[WorkRow], done: &TaskKey) -> Option<TaskKey> {
    let open = |k: &TaskKey| k != done && rows.iter().any(|r| r.key() == *k && waits(r) && !r.copy);
    saved.iter().find(|k| open(k)).cloned().or_else(|| rows.iter().map(WorkRow::key).find(open))
}

/// Whether the page goes on once an answer left the task `done` in `state`. One back to review still waits on the
/// owner, so the page leaves it only for another.
pub(crate) fn goes_on(state: &str, saved: &[TaskKey], rows: &[WorkRow], done: &TaskKey) -> bool {
    state == "working" || state == "review" && advance(saved, rows, done).is_some()
}

/// Whether the changes, `of` a round and scope, go to what came since the owner sent the task back: at the first sight of
/// a page past round 1, and at each new round. In a round already `seen` the owner's own choice stands.
pub(crate) fn opens_on_round(seen: Option<u32>, round: u32, of: (u32, Scope)) -> bool {
    of == (0, Scope::All) && round > 1 && seen.is_none_or(|s| s < round)
}

/// How long the list may take to say where a task just decided went.
const FOLLOWS: Duration = Duration::from_secs(2);

/// The row the list marks as open: the page's, or the one just `decided` while the rows still have it waiting.
pub(crate) fn marked<'a>(decided: Option<&'a (TaskKey, Instant)>, picked: Option<&'a TaskKey>, rows: &[WorkRow], now: Instant) -> Option<&'a TaskKey> {
    let stands = |k: &TaskKey| rows.iter().any(|r| r.key() == *k && waits(r));
    decided.filter(|(k, at)| now.duration_since(*at) < FOLLOWS && stands(k)).map(|(k, _)| k).or(picked)
}

/// How long a task's page may stay empty before it says why: most come within a frame or two, and a line would flash.
pub(crate) const SLOW: Duration = Duration::from_millis(160);

/// What an empty page says once its task has been on the way for `since`.
pub(crate) fn loading(since: Duration) -> Option<&'static str> {
    (since >= SLOW).then_some("Loading task…")
}

pub(crate) fn beside(rows: &[WorkRow], open: Option<&TaskKey>, forward: bool) -> Option<TaskKey> {
    let at = open.and_then(|k| rows.iter().position(|r| r.key() == *k));
    let to = match at {
        Some(i) if forward => i + 1,
        Some(i) => i.checked_sub(1)?,
        None => 0,
    };
    rows.get(to).map(WorkRow::key)
}

pub(crate) fn still_there(lines: &[LineId], top: (usize, f32), key: &TaskKey, y: f32, h: f32) -> bool {
    let at = lines.iter().position(|l| matches!(l, LineId::Row(k, _) if k == key));
    at.is_some_and(|at| within(lines, top, y, h).contains(&at))
}

/// "" is behind the last. None where it can't move, or its neighbour isn't known here.
pub(crate) fn step_before<'a>(row: &WorkRow, known: impl Iterator<Item = &'a WorkRow>, up: bool) -> Option<String> {
    let q = row.queue?;
    let at = if up { q.position.checked_sub(1)? } else { q.position + 2 };
    if at == 0 || (!up && q.position >= q.of) {
        return None;
    }
    if at > q.of {
        return Some(String::new());
    }
    let mut mates = known.filter(|r| r.bot_id == row.bot_id && r.state == "planned");
    mates.find(|r| r.queue.is_some_and(|q| q.position == at)).map(|r| r.task_id.clone())
}

pub(crate) fn worked(ms: u64) -> String {
    match ms / 1000 {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m", s / 60),
        s => format!("{}h {}m", s / 3600, s % 3600 / 60),
    }
}

fn tokens(usage: &Usage) -> String {
    format!("{} tokens", crate::terminal_view::context::thousands(usage.input_tokens + usage.output_tokens))
}

/// "5m · 9,000 tokens", without a time nobody counted. pocketd's time already holds the turn still running.
pub(crate) fn run_facts(run: &WorkRun, said_above: bool) -> String {
    let time = if run.worked_ms > 0 { worked(run.worked_ms) } else { String::new() };
    let used = match &run.usage {
        None if said_above => String::new(),
        None => "Tokens not reported".into(),
        Some(u) => tokens(u),
    };
    join(&time, &used)
}

/// Whether the total beside Runs already says that the task's one run reported no tokens.
pub(crate) fn said_above(page: &WorkTask) -> bool {
    matches!(&page.runs[..], [run] if run.usage.is_none() && page.totals.usage.is_none())
}

/// "1h 3m worked · 123,700 tokens · 2 of 3 runs reported".
pub(crate) fn totals(t: &WorkTotals) -> String {
    let used = match &t.usage {
        None => "Tokens not reported".into(),
        Some(u) if t.reported < t.runs => format!("{} · {} of {} runs reported", tokens(u), t.reported, t.runs),
        Some(u) => tokens(u),
    };
    join(&if t.worked_ms > 0 { format!("{} worked", worked(t.worked_ms)) } else { String::new() }, &used)
}

pub(crate) fn size(bytes: u64) -> String {
    match bytes {
        b if b < 1024 => format!("{b} B"),
        b if b < 1024 * 1024 => format!("{:.0} KB", b as f64 / 1024.),
        b => format!("{:.1} MB", b as f64 / (1024. * 1024.)),
    }
}

pub(crate) fn middle(text: &str, most: usize) -> String {
    let n = text.chars().count();
    if n <= most {
        return text.into();
    }
    let tail = (most - 1) * 2 / 3;
    let head = most - 1 - tail;
    text.chars().take(head).chain(['…']).chain(text.chars().skip(n - tail)).collect()
}

pub(crate) fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use agents::bots::work::WorkQueue;

    #[test]
    fn the_owner_lands_on_the_run_they_left_or_on_what_is_nearest_once_it_is_gone() {
        let runs = ["r1", "r2"].map(|id| WorkRun { id: id.into(), ..Default::default() });
        assert_eq!([returned(&runs, "r2"), returned(&runs, "r9"), returned(&[], "r2")], [Returned::Run("r2"), Returned::Runs, Returned::Title]);
    }

    #[test]
    fn emptying_the_search_opens_no_task_and_keeps_the_field() {
        let of = |query: &str, bots: &[&str]| WorkFilter { query: query.into(), bots: bots.iter().map(|b| b.to_string()).collect(), ..Default::default() };
        assert!(emptied(&of("zzz", &[]), &of("", &[])) && emptied(&of("zzz", &["b"]), &of("", &["b"])));
        assert!(!emptied(&of("zzz", &[]), &of("zz", &[])) && !emptied(&of("zzz", &["b"]), &of("", &[])) && !emptied(&of("", &["b"]), &of("", &[])));
        let rows = ["cart", "email"].map(|id| WorkRow { bot_id: "b".into(), task_id: id.into(), state: "review".into(), ..Default::default() });
        let cart = TaskKey::new("b", "cart");
        assert_eq!(after_filter(&rows, None, true), None, "the search was emptied");
        assert_eq!(after_filter(&rows, None, false), Some(Some(cart.clone())));
        assert_eq!(after_filter(&rows[1..], Some(&cart), false), Some(Some(TaskKey::new("b", "email"))));
        assert_eq!(after_filter(&rows, Some(&cart), false), None);
        assert_eq!(after_filter(&[], Some(&cart), false), Some(None));
        assert!(!bare(false, &of("", &[]), true), "its rows are still to come");
        assert!(bare(false, &of("", &[]), false) && !bare(true, &of("", &[]), false) && !bare(false, &of("zzz", &[]), false));
    }

    #[test]
    fn a_lone_run_leaves_the_missing_tokens_to_the_total() {
        let run = WorkRun { worked_ms: 310_000, ..Default::default() };
        let page = |runs: usize| WorkTask { runs: vec![run.clone(); runs], ..Default::default() };
        assert_eq!([0, 1, 2].map(|n| said_above(&page(n))), [false, true, false]);
        assert_eq!(run_facts(&run, true), "5m");
        let used = WorkRun { usage: Some(Default::default()), ..run.clone() };
        assert!(!said_above(&WorkTask { runs: vec![used], ..Default::default() }));
    }

    #[test]
    fn a_page_past_round_1_opens_on_what_changed_since_and_keeps_the_owners_choice_in_a_round() {
        let all = (0, Scope::All);
        assert!(opens_on_round(None, 2, all), "opened before the list was read");
        assert!(opens_on_round(Some(1), 2, all));
        assert!(!opens_on_round(Some(2), 2, all), "the owner chose Everything");
        assert!(!opens_on_round(None, 1, all));
        assert!(!opens_on_round(None, 3, (0, Scope::Round)) && !opens_on_round(None, 3, (2, Scope::All)));
    }

    #[test]
    fn a_task_just_decided_keeps_its_mark_until_its_row_moves() {
        let row = |task: &str, state: &str| WorkRow { bot_id: "b".into(), task_id: task.into(), state: state.into(), ..Default::default() };
        let (now, next) = (Instant::now(), TaskKey::new("b", "email"));
        let decided = (TaskKey::new("b", "cart"), now);
        let mark = |rows: &[WorkRow], at| marked(Some(&decided), Some(&next), rows, at).cloned();
        let before = [row("cart", "review"), row("email", "review")];
        assert_eq!(mark(&before, now).as_ref(), Some(&decided.0));
        assert_eq!(mark(&[row("email", "review"), row("cart", "approved")], now).as_ref(), Some(&next));
        assert_eq!(mark(&before[1..], now).as_ref(), Some(&next));
        assert_eq!(mark(&before, now + FOLLOWS).as_ref(), Some(&next), "the list never heard");
        assert_eq!(marked(None, Some(&next), &before, now), Some(&next));
    }

    #[test]
    fn a_page_about_to_come_says_nothing_and_a_slow_one_says_it_loads() {
        assert_eq!((loading(Duration::ZERO), loading(SLOW / 2)), (None, None));
        assert_eq!(loading(SLOW), Some("Loading task…"));
    }

    #[test]
    fn a_round_with_no_hand_in_yet_leads_with_how_the_task_stands() {
        let rounds = [1, 2].map(|round| WorkRound { round, by: "Mira".into(), at: 1_766_442_100_000, ..Default::default() });
        let row = |round| WorkRow { round, state: "working".into(), ..Default::default() };
        let picks = round_picks(&row(3), &rounds);
        assert_eq!(picks.iter().map(|p| p.0).collect::<Vec<_>>(), [3, 2, 1]);
        assert_eq!((picks[0].1.as_str(), picks[0].2.as_str(), picks[1].1.as_str()), ("", "Working", "Mira"));
        assert_eq!(round_picks(&row(2), &rounds).len(), 2);
    }

    #[test]
    fn a_failure_is_said_once() {
        assert_eq!(failure("Couldn’t load this task.", "The database is busy."), ("Couldn’t load this task.".into(), Some("The database is busy.".into())));
        let whole = "Couldn’t load this: the database is busy.";
        assert_eq!(failure("Couldn’t load this task.", whole), (whole.into(), None));
    }

    fn row(task: &str, state: &str) -> WorkRow {
        WorkRow { bot_id: "b".into(), task_id: task.into(), state: state.into(), ..Default::default() }
    }

    fn key(task: &str) -> TaskKey {
        TaskKey::new("b", task)
    }

    #[test]
    fn each_state_heads_its_rows_once() {
        let rows = [row("1", "needs"), row("2", "needs"), row("3", "closed")];
        assert_eq!(lines(&rows), [Line::Heading("needs".into()), Line::Row(0), Line::Row(1), Line::Heading("closed".into()), Line::Row(2)]);
    }

    #[test]
    fn a_state_this_app_does_not_know_reads_as_sent() {
        assert_eq!((word("snoozed"), look("snoozed").icon), ("snoozed", "task-todo"));
    }

    #[test]
    fn only_the_lines_that_changed_are_spliced() {
        assert_eq!(splice(&[1, 2, 3, 4], &[1, 9, 4]), Some((1..3, 1)));
        assert_eq!(splice(&[1, 2], &[1, 2]), None);
        assert_eq!(splice(&[1, 2], &[0, 1, 2]), Some((0..0, 1)));
        assert_eq!(splice(&[1, 1], &[1]), Some((1..2, 0)));
    }

    #[test]
    fn approving_goes_on_down_the_list_before_a_new_arrival_above() {
        let before = [row("a", "review"), row("b", "review"), row("c", "review")];
        let saved = queue_after(&before, &key("a"));
        assert_eq!(saved, [key("b"), key("c")]);
        let now = [row("d", "review"), row("c", "review"), row("a", "approved")];
        assert_eq!(advance(&saved, &now, &key("a")), Some(key("c")));
        let left = [row("d", "review"), row("c", "approved")];
        assert_eq!(advance(&queue_after(&now, &key("c")), &left, &key("c")), Some(key("d")));
    }

    #[test]
    fn the_queue_wraps_once_and_skips_what_an_offline_computer_last_said() {
        let rows = [row("a", "needs"), row("b", "review"), WorkRow { copy: true, ..row("c", "review") }, row("d", "working")];
        assert_eq!(queue_after(&rows, &key("b")), [key("a")]);
        assert_eq!(advance(&[key("c")], &rows[2..], &key("b")), None);
    }

    #[test]
    fn an_answer_that_leaves_its_task_to_review_stays_on_it_when_nothing_else_waits() {
        let row = |task: &str, state: &str| WorkRow { bot_id: "b".into(), task_id: task.into(), state: state.into(), ..Default::default() };
        let done = TaskKey::new("b", "a");
        assert!(!goes_on("review", &[], &[row("a", "review"), row("w", "working")], &done));
        assert!(goes_on("review", &[], &[row("a", "review"), row("c", "needs")], &done), "another one waits");
        assert!(goes_on("working", &[], &[row("a", "working")], &done));
        assert!(!goes_on("needs", &[], &[row("a", "needs"), row("c", "needs")], &done));
    }

    #[test]
    fn a_project_is_listed_once_by_name_whatever_the_order_of_its_tasks() {
        let of = |id: &str, name: &str| WorkRow { project: id.into(), project_name: name.into(), ..Default::default() };
        let rows = [of("p1", "Store"), of("p2", "Docs"), of("", ""), of("p1", "Store")];
        assert_eq!(projects(rows.iter()), [("p2", "Docs"), ("p1", "Store")].map(|(id, name)| (id.to_string(), name.to_string())));
    }

    #[test]
    fn only_a_few_rows_changing_groups_move() {
        let before = [row("a", "review"), row("b", "review")];
        assert_eq!(moved(&before, &[row("b", "review"), row("a", "approved")]), (vec![key("a")], Some(0)));
        assert_eq!(moved(&before, &[row("c", "needs"), row("a", "review"), row("b", "review")]), (vec![key("c")], None));
        let many: Vec<WorkRow> = (0..5).map(|i| row(&i.to_string(), "closed")).collect();
        assert_eq!(moved(&before, &many), (Vec::new(), None));
    }

    #[test]
    fn stepping_stops_at_either_end() {
        let rows = [row("a", "needs"), row("b", "review")];
        assert_eq!(beside(&rows, Some(&key("a")), true), Some(key("b")));
        assert_eq!(beside(&rows, Some(&key("a")), false), None);
        assert_eq!(beside(&rows, Some(&key("b")), true), None);
        assert_eq!(beside(&rows, None, true), Some(key("a")));
    }

    #[test]
    fn a_planned_task_moves_one_place_and_stops_at_the_ends() {
        let at = |task: &str, position| WorkRow { queue: Some(WorkQueue { position, of: 3 }), ..row(task, "planned") };
        let rows = [at("c", 3), at("a", 1), at("b", 2)];
        let step = |i: usize, up| step_before(&rows[i], rows.iter(), up);
        assert_eq!((step(0, true), step(0, false)), (Some("b".into()), None));
        assert_eq!((step(1, true), step(1, false)), (None, Some("c".into())));
        assert_eq!(step(2, false), Some(String::new()));
        assert_eq!(step_before(&rows[1], rows[1..2].iter(), false), None);
    }

    #[test]
    fn send_backs_key_works_from_the_line_a_note_was_put_on() {
        assert!(hears("s", false, On::Gutter));
        assert!(!hears("s", true, On::Gutter), "modified");
        assert!(acts_once("s"), "held");
        assert!(!hears("s", false, On::Other), "a letter while a note is typed");
        for key in ["a", "c", "j", "k", "down", "up", "enter", "/"] {
            assert!(!hears(key, false, On::Gutter), "{key}");
            assert!(hears(key, false, On::Page), "{key}");
        }
    }

    #[test]
    fn no_task_key_acts_while_the_search_or_another_field_has_the_focus() {
        for key in ["a", "s", "c", "j", "k", "down", "up", "enter", "/"] {
            assert!(!hears(key, false, On::Other), "{key}");
        }
    }

    #[test]
    fn a_paused_bots_task_keeps_its_place() {
        let task = |round, place: Option<u32>| WorkRow {
            reason: "paused".into(),
            round,
            queue: place.map(|position| WorkQueue { position, of: 2 }),
            ..row("a", "planned")
        };
        let said = |t: &WorkRow| planned(t, "Sage", true);
        let is = |head: &str, body: &str| (head.to_string(), body.to_string());
        assert_eq!(said(&task(1, Some(2))), is("2 in Sage’s queue", "Sage is paused. Active runs can finish."));
        assert_eq!(said(&task(1, None)), is("Sage is paused", "Active runs can finish."));
        assert_eq!(said(&task(2, Some(1))), is("1 in Sage’s queue", "Sage is paused. This task will start first when you wake it."));
        assert_eq!(said(&task(2, Some(2))), is("2 in Sage’s queue", "Sage is paused. Active runs can finish."));
        assert_eq!(preview(&task(1, Some(2)), "Sage"), "2 in Sage’s queue");
        assert_eq!(preview(&task(1, None), "Sage"), "Sage is paused");
    }

    #[test]
    fn a_row_that_covers_some_of_its_old_place_is_still_there() {
        let row = |id: &str, tall| LineId::Row(TaskKey::new("b", id), tall);
        // Its row, 72 high, is from 54 to 126 below the top of the list.
        let lines = [row("a", false), row("sent", true), row("c", false)];
        let was = |y, h| still_there(&lines, (0, 0.), &TaskKey::new("b", "sent"), y, h);
        assert!(was(54., 72.) && was(54., 54.) && was(1., 54.) && was(125., 54.));
        assert!(!was(0., 54.) && !was(126., 54.), "touching");
        assert!(!was(180., 54.), "apart");
        assert!(still_there(&lines, (0, 40.), &TaskKey::new("b", "sent"), 14., 54.), "scrolled");
        assert!(!still_there(&lines, (0, 0.), &TaskKey::new("b", "gone"), 54., 54.));
    }

    #[test]
    fn a_row_says_why_it_waits() {
        let planned = WorkRow { reason: "queued".into(), queue: Some(WorkQueue { position: 2, of: 3 }), ..row("a", "planned") };
        assert_eq!(preview(&planned, "Atlas"), "2 in Atlas’s queue");
        let failed = WorkRow { reason: "failed".into(), reason_text: "exit 1".into(), ..row("a", "needs") };
        assert_eq!(preview(&failed, "Atlas"), "Failed · exit 1");
        let unknown = WorkRow { reason: "asleep".into(), ..row("a", "needs") };
        assert_eq!(preview(&unknown, "Atlas"), "asleep");
        let asked = WorkRow { reason: "question".into(), preview: "Use **`cart`**\nnow?".into(), ..row("a", "needs") };
        assert_eq!(preview(&asked, "Atlas"), "Use cart now?");
        let paused = WorkRow { reason: "paused".into(), preview: "Read the cart".into(), ..row("a", "working") };
        assert_eq!(preview(&paused, "Atlas"), "Atlas is paused");
    }

    #[test]
    fn a_row_is_tall_only_when_its_third_line_can_change_what_to_open() {
        let said = |state: &str, reason: &str| WorkRow { reason: reason.into(), preview: "Moved the totals".into(), ..row("a", state) };
        let tall = |r: WorkRow| tall(&r);
        assert_eq!([said("review", ""), said("approved", ""), said("closed", "owner")].map(tall), [false; 3]);
        assert_eq!(
            [said("needs", "question"), said("needs", "failed"), said("working", ""), said("planned", "start"), said("closed", "nothing")].map(tall),
            [true; 5]
        );
        assert!(!tall(row("a", "working")) && tall(WorkRow { copy: true, ..said("review", "") }));
    }

    #[test]
    fn what_takes_the_place_of_a_row_that_left_is_found_across_heights_and_headings() {
        let ids = |rows: &[WorkRow]| line_ids(&lines(rows), rows);
        let was = ids(&[row("a", "review"), row("b", "review"), row("c", "approved")]);
        assert_eq!((place(&was, (0, 0.), 2), place(&was, (2, 10.), 2), place(&was, (2, 10.), 0)), (86., -10., -96.));
        let now = ids(&[row("a", "review"), row("c", "approved")]);
        assert_eq!(within(&now, (0, 0.), 86., 54.), 2..4);
        assert_eq!(within(&now, (0, 0.), 500., 54.), 4..4);
    }

    #[test]
    fn the_view_does_not_follow_a_task_to_its_new_state() {
        let ids = |rows: &[WorkRow]| line_ids(&lines(rows), rows);
        let was = [row("a", "review"), row("b", "review"), row("c", "approved")];
        let now = [row("b", "review"), row("a", "approved"), row("c", "approved")];
        let stays = |was_id: &LineId, is: &LineId| was_id.same(is) && !matches!(was_id, LineId::Row(k, _) if changed_state(&was, &now, k));
        assert_eq!(kept(&ids(&was), &ids(&now), 1, stays), Some((1, false)));
    }

    #[test]
    fn a_row_brought_into_view_moves_the_list_no_further_than_it_must() {
        let rows = [row("a", "needs"), row("b", "needs"), row("c", "review"), row("d", "review")];
        let ids = line_ids(&lines(&rows), &rows);
        let tops: Vec<f32> = (0..ids.len()).map(|i| place(&ids, (0, 0.), i)).collect();
        let end = |i: usize| tops[i] + ids[i].height();
        assert_eq!(shown_from(&ids, (0, 0.), end(4), 4), None);
        assert_eq!(shown_from(&ids, (0, 0.), end(4) - 10., 4), Some((0, 10.)));
        assert_eq!(shown_from(&ids, (4, 0.), 100., 4), Some((3, 0.)));
        assert_eq!(shown_from(&ids, (0, 0.), 0., 4), Some((3, 0.)));
        assert_eq!(shown_from(&ids, (5, 0.), 300., 2), Some((2, 0.)));
    }

    #[test]
    fn the_way_back_is_the_way_the_owner_came() {
        let back = |from_bot, direct, narrow, reading| way_back(Came { from_bot, direct, narrow, reading });
        assert_eq!(back(true, true, true, true), Some(Way::Bot));
        assert_eq!(back(true, true, false, true), Some(Way::Bot));
        assert_eq!(back(true, false, true, true), Some(Way::Queue));
        assert_eq!(back(true, false, true, false), Some(Way::Bot));
        assert_eq!(back(true, false, false, true), Some(Way::Bot));
        assert_eq!(back(false, false, true, true), Some(Way::Queue));
        assert_eq!(back(false, true, true, true), Some(Way::Queue));
        assert_eq!(back(false, false, true, false), None);
        assert_eq!(back(false, false, false, true), None);
    }

    #[test]
    fn a_blocked_task_names_its_branch_and_folder() {
        let blocked = |reason: &str, text: &str, branch: &str| {
            reason_said(&WorkRow { reason: reason.into(), reason_text: text.into(), reason_branch: branch.into(), ..row("a", "needs") })
        };
        assert_eq!(blocked("branch_elsewhere", "/work/store", "fix/tax"), "Branch `fix/tax` is checked out in `/work/store`.");
        assert_eq!(blocked("branch_gone", "fix/tax", "fix/tax"), "Branch `fix/tax` is gone.");
        assert_eq!(blocked("branch_gone", "fix/tax", ""), "Branch `fix/tax` is gone.");
        assert_eq!(blocked("failed", "exit 1", ""), "exit 1");
    }

    #[test]
    fn a_row_that_grows_is_measured_again_and_the_one_at_the_top_stays_there() {
        let ids = |rows: &[WorkRow]| line_ids(&lines(rows), rows);
        let step = |task: &str| WorkRow { preview: "Running the tests".into(), ..row(task, "working") };
        let before = ids(&[row("a", "working"), row("b", "working"), row("c", "working"), row("d", "working")]);
        let now = ids(&[step("a"), row("b", "working"), step("c"), row("d", "working")]);
        assert_eq!(splice(&before, &now), Some((1..4, 3)));
        assert_eq!(kept(&before, &now, 2, LineId::same), Some((2, true)));
        let without = ids(&[step("a"), step("c"), row("d", "working")]);
        assert_eq!(kept(&before, &without, 2, LineId::same), Some((2, false)));
        assert_eq!(kept(&before, &[], 2, LineId::same), None);
    }

    #[test]
    fn a_total_says_which_runs_reported_and_never_counts_a_missing_one_as_zero() {
        let usage = Usage { input_tokens: 1_200, output_tokens: 300, cache_read_tokens: 9_000 };
        let t = WorkTotals { worked_ms: 3_780_000, usage: Some(usage), reported: 2, runs: 3 };
        assert_eq!(totals(&t), "1h 3m worked · 1,500 tokens · 2 of 3 runs reported");
        assert_eq!(totals(&WorkTotals { runs: 1, ..Default::default() }), "Tokens not reported");
        assert_eq!(run_facts(&WorkRun { worked_ms: 310_000, ..Default::default() }, false), "5m · Tokens not reported");
        assert_eq!(run_facts(&WorkRun { started_at: 1, ..Default::default() }, false), "Tokens not reported");
    }

    #[test]
    fn a_long_path_keeps_its_file_name() {
        assert!(middle("packages/desktop/crates/pocket/src/bots.rs", 20).ends_with("src/bots.rs"));
        assert_eq!(middle("src/a.rs", 20), "src/a.rs");
    }

    #[test]
    fn the_list_and_inset_follow_the_page_width() {
        assert_eq!([640., 880., 1000., 1100., 1600.].map(list_width), [270., 270., 290., 319., 376.]);
        assert_eq!([880., 1030., 1200.].map(inset), [14., 18., 24.]);
    }
}
