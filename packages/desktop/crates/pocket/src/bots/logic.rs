use crate::status::Status;
use agents::Summary;
use agents::automations::Schedule;
use agents::bots::{Bot, MemoryLine};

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
    /// `done` is the user's own mark, which work or a question after it outranks.
    pub(crate) fn of(a: &Summary, done: bool, online: bool) -> Phase {
        match Status::of(a) {
            _ if !online => {
                if done {
                    Phase::Done
                } else {
                    Phase::Away
                }
            }
            Some(Status::NeedsYou) => Phase::Needs,
            Some(Status::Working) => Phase::Working,
            _ if done => Phase::Done,
            Some(Status::Failed) => Phase::Failed,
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

/// `bot`'s threads, the one that moved last first.
pub(crate) fn threads<'a>(list: &'a [Summary], bot: &Bot) -> Vec<&'a Summary> {
    let mut threads: Vec<&Summary> = list.iter().filter(|a| a.bot_id == bot.id && a.id != bot.agent_id).collect();
    threads.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
    threads
}

/// The bot that session `id` works for, itself or through the sessions that delegated it.
pub(crate) fn bot_behind<'a>(list: &'a [Summary], id: &str) -> Option<&'a str> {
    let find = |id: &str| list.iter().find(|a| a.id == id);
    let mut at = find(id)?;
    for _ in 0..list.len() {
        if !at.bot_id.is_empty() {
            return Some(&at.bot_id);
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

/// `chat` is the main chat, `phases` its threads' and `asks` what the first waiting one asks.
pub(crate) fn line(online: bool, paused: bool, chat: Option<&Summary>, phases: &[Phase], ask: Option<String>) -> Line {
    let need = phases.iter().filter(|p| p.wants_you()).count();
    let running = phases.iter().filter(|p| **p == Phase::Working).count();
    let status = chat.and_then(Status::of);
    let recap = chat.map(|a| &a.recap);
    match (online, paused, need, ask) {
        (false, ..) => Line::Offline,
        (_, true, ..) => Line::Paused,
        (_, _, 0 | 1, Some(ask)) => Line::Asks(ask),
        (_, _, 1.., _) => Line::Need(need),
        _ if status == Some(Status::Working) => Line::Replying,
        _ if running > 0 => Line::Running(running),
        _ => match recap {
            Some(r) if !r.said.is_empty() => Line::Said(crate::util::first_line(&r.said)),
            Some(r) if !r.asked.is_empty() => Line::You(crate::util::first_line(&r.asked)),
            _ => Line::Said(String::new()),
        },
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Tab {
    Chat,
    /// By the thread's agent id.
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

    pub(crate) fn has(&self, tab: &Tab) -> bool {
        self.open.contains(tab)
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
    use agents::Recap;

    fn agent(id: &str, bot: &str, status: &str) -> Summary {
        Summary { id: id.into(), bot_id: bot.into(), status: status.into(), attached: true, ..Default::default() }
    }

    #[test]
    fn a_bots_threads_are_its_sessions_but_the_main_chat_the_latest_first() {
        let bot = Bot { id: "b1".into(), agent_id: "a1".into(), ..Default::default() };
        let at = |a: Summary, updated_at| Summary { updated_at, ..a };
        let list = [
            agent("a1", "b1", "idle"),
            at(agent("a2", "b1", "idle"), 5),
            agent("a3", "b2", "idle"),
            at(agent("a4", "b1", "working"), 9),
            agent("a5", "", "idle"),
        ];
        assert_eq!(threads(&list, &bot).iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["a4", "a2"]);
    }

    #[test]
    fn a_session_a_thread_delegated_to_belongs_to_its_bot() {
        let child = |id: &str, parent: &str| Summary { parent: parent.into(), relationship: "subagent".into(), ..agent(id, "", "idle") };
        let list = [agent("a1", "b1", "idle"), child("c1", "a1"), child("c2", "c1"), child("x1", "x2"), child("x2", "x1")];
        assert_eq!([bot_behind(&list, "a1"), bot_behind(&list, "c2"), bot_behind(&list, "x1")], [Some("b1"), Some("b1"), None]);
    }

    #[test]
    fn a_thread_marked_done_is_done_until_it_works_or_asks_again() {
        let of = |status: &str, done| Phase::of(&agent("a", "b", status), done, true);
        assert_eq!([of("idle", true), of("done", true), of("working", true), of("needsYou", true)], [Phase::Done, Phase::Done, Phase::Working, Phase::Needs]);
        assert_eq!([of("idle", false), of("done", false)], [Phase::Idle, Phase::Idle]);
        assert_eq!(Phase::of(&Summary { failed: true, ..agent("a", "b", "done") }, false, true), Phase::Failed);
        assert_eq!(Phase::of(&agent("a", "b", "working"), false, false), Phase::Away);
        assert_eq!(Phase::of(&Summary { attached: false, ..agent("a", "b", "idle") }, false, true), Phase::Idle);
    }

    #[test]
    fn a_row_says_what_blocks_the_bot_before_what_runs_before_what_was_said() {
        let chat =
            |status: &str| Summary { recap: Recap { asked: "Look".into(), said: "\nFixed it.\nMore".into(), ..Default::default() }, ..agent("a", "b", status) };
        let idle = chat("idle");
        let all = [Phase::Needs, Phase::Failed, Phase::Working];
        assert_eq!(line(false, true, Some(&idle), &all, None), Line::Offline);
        assert_eq!(line(true, true, Some(&idle), &all, None), Line::Paused);
        assert_eq!(line(true, false, Some(&idle), &[Phase::Needs, Phase::Working], Some("Which one?".into())), Line::Asks("Which one?".into()));
        assert_eq!(line(true, false, Some(&idle), &all, Some("Which one?".into())), Line::Need(2));
        assert_eq!(line(true, false, Some(&chat("working")), &[Phase::Working], None), Line::Replying);
        assert_eq!(line(true, false, Some(&idle), &[Phase::Working], None), Line::Running(1));
        assert_eq!(line(true, false, Some(&idle), &[], None), Line::Said("Fixed it.".into()));
        let new = Summary { recap: Recap { asked: "Look".into(), ..Default::default() }, ..agent("a", "b", "idle") };
        assert_eq!(line(true, false, Some(&new), &[], None), Line::You("Look".into()));
        assert_eq!(line(true, false, None, &[], None), Line::Said(String::new()));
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
        assert!(t.has(&Tab::Chat));
        t.close(&thread("a"));
        assert_eq!(t.at(), &Tab::Chat);
        t.step(-1);
        assert_eq!(t.at(), &Tab::Prs);
        t.step(1);
        assert_eq!(t.at(), &Tab::Chat);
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
