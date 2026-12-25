use crate::status::Status;
use agents::Summary;
use agents::automations::Schedule;
use agents::bot_chat::{From, Message};
use agents::bots::{MemoryLine, Thread};
use std::collections::HashSet;

/// How a thread is going, most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Phase {
    Needs,
    Failed,
    Working,
    /// Its computer can't be reached, so nothing it says is current.
    Away,
    Idle,
    Done,
}

impl Phase {
    /// The mark `done` is outranked by work or a question after it.
    fn of(thread: &Thread, session: Option<&Summary>, online: bool) -> Phase {
        match session.and_then(Status::of) {
            _ if !online && !thread.done => Phase::Away,
            _ if !online => Phase::Done,
            Some(Status::NeedsYou) => Phase::Needs,
            Some(Status::Working) => Phase::Working,
            _ if thread.done => Phase::Done,
            Some(Status::Failed) => Phase::Failed,
            None if !thread.error.is_empty() => Phase::Failed,
            None if thread.agent_id.is_empty() => Phase::Working,
            _ => Phase::Idle,
        }
    }

    pub(crate) fn wants_you(self) -> bool {
        matches!(self, Phase::Needs | Phase::Failed)
    }

    pub(crate) fn section(self) -> Section {
        match self {
            Phase::Needs | Phase::Failed => Section::Needs,
            Phase::Working => Section::Working,
            Phase::Away | Phase::Idle => Section::Idle,
            Phase::Done => Section::Done,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Section {
    Needs,
    Working,
    Idle,
    Done,
}

impl Section {
    pub(crate) const ALL: [Section; 4] = [Section::Needs, Section::Working, Section::Idle, Section::Done];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Section::Needs => "Needs you",
            Section::Working => "Working",
            Section::Idle => "Idle",
            Section::Done => "Done",
        }
    }
}

/// A row of the panel's list of threads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ThreadRow {
    Head(Section, usize),
    /// By its place among the bot's threads.
    Thread(usize),
}

/// The threads in `phases` under their sections, without those of the `folded` ones.
pub(crate) fn thread_rows(phases: &[Phase], folded: &HashSet<Section>) -> Vec<ThreadRow> {
    let mut rows = Vec::new();
    for section in Section::ALL {
        let held: Vec<usize> = (0..phases.len()).filter(|i| phases[*i].section() == section).collect();
        if held.is_empty() {
            continue;
        }
        rows.push(ThreadRow::Head(section, held.len()));
        if !folded.contains(&section) {
            rows.extend(held.into_iter().map(ThreadRow::Thread));
        }
    }
    rows
}

/// A thread as it is now, with the session that runs it once that has started.
#[derive(Clone, Copy)]
pub(crate) struct ThreadNow<'a> {
    pub(crate) thread: &'a Thread,
    pub(crate) session: Option<&'a Summary>,
    pub(crate) phase: Phase,
}

impl<'a> ThreadNow<'a> {
    pub(crate) fn new(thread: &'a Thread, session: Option<&'a Summary>, online: bool) -> Self {
        Self { thread, session, phase: Phase::of(thread, session, online) }
    }

    pub(crate) fn title(&self) -> String {
        let named = Some(self.thread.title.clone()).filter(|t| !t.trim().is_empty());
        let named = named.or_else(|| self.session.map(crate::status::title).filter(|t| !t.trim().is_empty()));
        named.unwrap_or_else(|| i18n::t("New thread").into())
    }

    /// When it last moved, in unix ms.
    pub(crate) fn moved_at(&self) -> i64 {
        self.session.map_or(self.thread.created_at, |a| a.updated_at)
    }

    /// Whether it ended a turn the user hasn't looked at.
    pub(crate) fn unread(&self) -> bool {
        self.phase == Phase::Idle && self.session.is_some_and(|a| a.status == "done")
    }

    /// Why it failed.
    pub(crate) fn error(&self) -> &'a str {
        self.session.map_or(self.thread.error.as_str(), |a| a.error.as_str())
    }
}

/// How long an agent has worked `since`, in unix ms; `None` in the first minute.
pub(crate) fn run_time(since: i64, now: i64) -> Option<String> {
    match (now - since) / 60_000 {
        ..1 => None,
        m if m < 60 => Some(i18n::tf("{}m", &[&m.to_string()])),
        m if m < 24 * 60 => Some(i18n::tf("{}h", &[&(m / 60).to_string()])),
        m => Some(i18n::tf("{}d", &[&(m / (24 * 60)).to_string()])),
    }
}

/// The session of a bot that `id` is, or that works through the sessions that delegated `id`.
pub(crate) fn bot_session<'a>(list: &'a [Summary], id: &str) -> Option<&'a Summary> {
    let find = |id: &str| list.iter().find(|a| a.id == id);
    let mut at = find(id)?;
    for _ in 0..list.len() {
        if !at.bot_id.is_empty() {
            return Some(at);
        }
        at = find(&at.parent)?;
    }
    None
}

/// What a bot's row says under its name.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    Offline,
    Paused,
    /// Its one thread that needs the user asks this.
    Asks(String),
    Need(usize),
    Replying,
    Running(usize),
    You(String),
    Said(String),
}

/// A line of markdown without its marks, for a place that draws none.
fn plain(line: &str) -> String {
    line.trim_start_matches(['#', '>', ' ']).trim_start_matches("- ").replace("**", "").replace('`', "")
}

/// `status` is the main chat's and `last` what was said in it last, `phases` its threads' and `ask` what the first waiting one asks.
pub(crate) fn line(online: bool, paused: bool, status: Option<Status>, last: Option<&Message>, phases: &[Phase], ask: Option<String>) -> Line {
    let need = phases.iter().filter(|p| p.wants_you()).count();
    let running = phases.iter().filter(|p| **p == Phase::Working).count();
    match (online, paused, need, ask) {
        (false, ..) => Line::Offline,
        (_, true, ..) => Line::Paused,
        (_, _, 0 | 1, Some(ask)) => Line::Asks(ask),
        (_, _, 1.., _) => Line::Need(need),
        _ if status == Some(Status::Working) => Line::Replying,
        _ if running > 0 => Line::Running(running),
        _ => match last {
            Some(m) if m.from == From::User => Line::You(crate::util::first_line(&m.text)),
            Some(m) => Line::Said(plain(&crate::util::first_line(&m.text))),
            None => Line::Said(String::new()),
        },
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Tab {
    Chat,
    /// By the thread's id.
    Thread(String),
    Prs,
    Changes,
}

/// A bot's row of tabs. The chat is always its first, and can't be closed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tabs {
    open: Vec<Tab>,
    at: usize,
}

impl Default for Tabs {
    fn default() -> Self {
        Self { open: vec![Tab::Chat], at: 0 }
    }
}

impl Tabs {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Tab> {
        self.open.iter()
    }

    pub(crate) fn at(&self) -> &Tab {
        &self.open[self.at]
    }

    pub(crate) fn index(&self) -> usize {
        self.at
    }

    /// Goes to `tab`, opened last if it wasn't.
    pub(crate) fn open(&mut self, tab: Tab) {
        self.at = self.open.iter().position(|t| *t == tab).unwrap_or_else(|| {
            self.open.push(tab);
            self.open.len() - 1
        });
    }

    pub(crate) fn close(&mut self, tab: &Tab) {
        self.retain(|t| t != tab);
    }

    /// Closes the tabs `keep` refuses; one closed on screen leaves the tab before it there.
    pub(crate) fn retain(&mut self, keep: impl Fn(&Tab) -> bool) {
        let gone = |t: &Tab| *t != Tab::Chat && !keep(t);
        let before = self.open[..=self.at].iter().filter(|t| gone(t)).count();
        self.open.retain(|t| !gone(t));
        self.at = self.at.saturating_sub(before).min(self.open.len() - 1);
    }

    pub(crate) fn step(&mut self, by: isize) {
        self.at = (self.at as isize + by).rem_euclid(self.open.len() as isize) as usize;
    }
}

/// Where a remembered line came from.
#[derive(Debug, PartialEq)]
pub(crate) enum Origin {
    You,
    Thread(String),
    Bot,
    /// Written into the file by hand.
    File,
}

pub(crate) fn origin(line: &MemoryLine, thread: Option<String>) -> Origin {
    match (line.by.as_str(), thread) {
        ("user", _) => Origin::You,
        ("bot", Some(title)) => Origin::Thread(title),
        ("bot", None) => Origin::Bot,
        _ => Origin::File,
    }
}

/// When a bot's automation runs, as its dialog offers it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum When {
    Hourly,
    Days(&'static [u8]),
    /// A saved one the dialog has no row for, kept until another is picked.
    Kept(Schedule),
}

pub(crate) const WHENS: [When; 11] = [
    When::Hourly,
    When::Days(&[0, 1, 2, 3, 4, 5, 6]),
    When::Days(&[1, 2, 3, 4, 5]),
    When::Days(&[0, 6]),
    When::Days(&[1]),
    When::Days(&[2]),
    When::Days(&[3]),
    When::Days(&[4]),
    When::Days(&[5]),
    When::Days(&[6]),
    When::Days(&[0]),
];

impl When {
    /// The choice `schedule` was saved from, and its time of day.
    pub(crate) fn of(schedule: &Schedule) -> (When, String) {
        match schedule {
            Schedule::Interval { every_min: 60 } => (When::Hourly, crate::automations::logic::DEFAULT_TIME.into()),
            Schedule::Days { days, time } => {
                let mut sorted = days.clone();
                sorted.sort_unstable();
                let known = WHENS.into_iter().find(|w| matches!(w, When::Days(d) if *d == sorted.as_slice()));
                (known.unwrap_or_else(|| When::Kept(schedule.clone())), time.clone())
            }
            _ => (When::Kept(schedule.clone()), crate::automations::logic::DEFAULT_TIME.into()),
        }
    }

    pub(crate) fn schedule(&self, time: &str) -> Schedule {
        match self {
            When::Hourly => Schedule::Interval { every_min: 60 },
            When::Days(days) => Schedule::Days { days: days.to_vec(), time: time.trim().into() },
            When::Kept(Schedule::Days { days, .. }) => Schedule::Days { days: days.clone(), time: time.trim().into() },
            When::Kept(schedule) => schedule.clone(),
        }
    }

    pub(crate) fn takes_time(&self) -> bool {
        matches!(self, When::Days(_) | When::Kept(Schedule::Days { .. }))
    }

    /// "Weekdays", "Every hour".
    pub(crate) fn label(&self) -> String {
        let label = crate::automations::logic::when_label(&self.schedule(""));
        label.strip_suffix(" at ").map(str::to_string).unwrap_or(label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str, bot: &str, status: &str) -> Summary {
        Summary { id: id.into(), bot_id: bot.into(), status: status.into(), attached: true, ..Default::default() }
    }

    #[test]
    fn a_thread_nobody_named_yet_still_has_a_name() {
        let (blank, session) = (Thread { title: " ".into(), ..Default::default() }, Summary { title: "Fix it".into(), ..agent("a", "b", "idle") });
        assert_eq!(ThreadNow::new(&blank, None, true).title(), "New thread");
        assert_eq!(ThreadNow::new(&blank, Some(&session), true).title(), "Fix it");
    }

    #[test]
    fn a_session_a_thread_delegated_to_belongs_to_its_bot() {
        let child = |id: &str, parent: &str| Summary { parent: parent.into(), relationship: "subagent".into(), ..agent(id, "", "idle") };
        let list = [agent("a1", "b1", "idle"), child("c1", "a1"), child("c2", "c1"), child("x1", "x2"), child("x2", "x1")];
        let of = |id: &str| bot_session(&list, id).map(|a| a.id.as_str());
        assert_eq!([of("a1"), of("c2"), of("x1")], [Some("a1"), Some("a1"), None]);
    }

    #[test]
    fn a_thread_marked_done_is_done_until_it_works_or_asks_again() {
        let thread = |done| Thread { agent_id: "a".into(), done, ..Default::default() };
        let of = |status: &str, done| Phase::of(&thread(done), Some(&agent("a", "b", status)), true);
        assert_eq!([of("idle", true), of("done", true), of("working", true), of("needsYou", true)], [Phase::Done, Phase::Done, Phase::Working, Phase::Needs]);
        assert_eq!([of("idle", false), of("done", false)], [Phase::Idle, Phase::Idle]);
        assert_eq!(Phase::of(&thread(false), Some(&Summary { failed: true, ..agent("a", "b", "done") }), true), Phase::Failed);
        assert_eq!(Phase::of(&thread(false), Some(&agent("a", "b", "working")), false), Phase::Away);
        assert_eq!(Phase::of(&thread(false), Some(&Summary { attached: false, ..agent("a", "b", "idle") }), true), Phase::Idle);
    }

    #[test]
    fn a_thread_without_a_session_is_starting_unless_it_never_will_or_has_closed() {
        let of = |t: Thread| Phase::of(&t, None, true);
        assert_eq!(of(Thread::default()), Phase::Working);
        assert_eq!(of(Thread { error: "no git here".into(), ..Default::default() }), Phase::Failed);
        assert_eq!(of(Thread { agent_id: "gone".into(), ..Default::default() }), Phase::Idle);
    }

    #[test]
    fn threads_are_listed_by_what_they_need_and_a_folded_section_keeps_its_count() {
        let phases = [Phase::Done, Phase::Working, Phase::Failed, Phase::Done, Phase::Working];
        let rows = thread_rows(&phases, &HashSet::from([Section::Done]));
        let (head, row) = (ThreadRow::Head, ThreadRow::Thread);
        assert_eq!(rows, [head(Section::Needs, 1), row(2), head(Section::Working, 2), row(1), row(4), head(Section::Done, 2)]);
        assert!(thread_rows(&[], &HashSet::new()).is_empty());
    }

    #[test]
    fn a_row_says_what_blocks_the_bot_before_what_runs_before_what_was_said() {
        let idle = Some(Status::Idle);
        let said = |from, text: &str| Message { from, text: text.into(), ..Default::default() };
        let last = said(From::Bot, "\nFixed it.\nMore");
        let all = [Phase::Needs, Phase::Failed, Phase::Working];
        let row = |online, paused, phases: &[Phase], ask: Option<&str>| line(online, paused, idle, Some(&last), phases, ask.map(str::to_string));
        assert_eq!(row(false, true, &all, None), Line::Offline);
        assert_eq!(row(true, true, &all, None), Line::Paused);
        assert_eq!(row(true, false, &[Phase::Needs, Phase::Working], Some("Which one?")), Line::Asks("Which one?".into()));
        assert_eq!(row(true, false, &all, Some("Which one?")), Line::Need(2));
        assert_eq!(line(true, false, Some(Status::Working), Some(&last), &[Phase::Working], None), Line::Replying);
        assert_eq!(row(true, false, &[Phase::Working], None), Line::Running(1));
        assert_eq!(row(true, false, &[], None), Line::Said("Fixed it.".into()));
        assert_eq!(line(true, false, idle, Some(&said(From::Bot, "## **Yes**, `main` #2")), &[], None), Line::Said("Yes, main #2".into()));
        assert_eq!(line(true, false, idle, Some(&said(From::User, "Look")), &[], None), Line::You("Look".into()));
        assert_eq!(line(true, false, None, None, &[], None), Line::Said(String::new()));
    }

    #[test]
    fn the_chat_stays_first_and_a_closed_tab_leaves_the_one_before_it() {
        let mut t = Tabs::default();
        let thread = |id: &str| Tab::Thread(id.into());
        t.open(thread("a"));
        t.open(Tab::Prs);
        t.open(thread("a"));
        assert_eq!((t.iter().count(), t.at()), (3, &thread("a")));
        t.close(&Tab::Chat);
        assert!(t.iter().any(|t| *t == Tab::Chat));
        t.close(&thread("a"));
        assert_eq!(t.at(), &Tab::Chat);
        t.step(-1);
        assert_eq!(t.at(), &Tab::Prs);
        t.step(1);
        assert_eq!(t.at(), &Tab::Chat);
    }

    #[test]
    fn a_run_is_timed_from_its_first_minute_in_its_largest_unit() {
        let after = |minutes: i64| run_time(1, 1 + minutes * 60_000);
        assert_eq!([0, 1, 59, 90, 24 * 60].map(after), [None, Some("1m".into()), Some("59m".into()), Some("1h".into()), Some("1d".into())]);
    }

    #[test]
    fn a_tab_closed_before_the_one_on_screen_leaves_that_one_there() {
        let mut t = Tabs::default();
        t.open(Tab::Thread("a".into()));
        t.open(Tab::Changes);
        t.retain(|t| *t != Tab::Thread("a".into()));
        assert_eq!(t.at(), &Tab::Changes);
    }

    #[test]
    fn a_saved_schedule_opens_on_its_row_and_an_unlisted_one_is_kept() {
        let days = |days: &[u8], time: &str| Schedule::Days { days: days.to_vec(), time: time.into() };
        let (when, time) = When::of(&days(&[5, 4, 3, 2, 1], "08:30"));
        assert_eq!((when.label().as_str(), when.schedule(&time)), ("Weekdays", days(&[1, 2, 3, 4, 5], "08:30")));
        let (kept, _) = When::of(&Schedule::Interval { every_min: 90 });
        assert_eq!((kept.schedule("10:00"), kept.takes_time()), (Schedule::Interval { every_min: 90 }, false));
        let (kept, time) = When::of(&days(&[1, 3], "07:00"));
        assert!(kept.takes_time() && matches!(kept, When::Kept(_)));
        assert_eq!(kept.schedule(&time), days(&[1, 3], "07:00"));
        assert_eq!(When::Hourly.label(), "Every hour");
    }
}
