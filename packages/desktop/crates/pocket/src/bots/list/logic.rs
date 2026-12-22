//! The roster over plain data: how each bot stands, the line under its name, and which bots and threads a search finds.

use crate::bots::status::{self, Tone};
use agents::bots::BotInfo;
use agents::bots::work::WorkRow;
use agents::{Permission, Summary};
use std::collections::{HashMap, HashSet};
use theme::{GOAL_TEXT, TEXT_2, Token, WAITING_TEXT, WORKING};
use ui::Mood;

/// How a bot stands, the most pressing first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Standing {
    Needs,
    Review,
    Working,
    Available,
    Paused,
    Offline,
}

impl Standing {
    pub(crate) fn of(bot: &BotInfo, list: &[Summary], pending: &[Permission]) -> Self {
        if !bot.host_error.is_empty() {
            return Self::Offline;
        }
        match bot.attention.as_str() {
            "needs" => return Self::Needs,
            "review" => return Self::Review,
            _ => {}
        }
        if bot.paused {
            return Self::Paused;
        }
        if !bot.needs.is_empty() {
            return Self::Needs;
        }
        match status::line(bot, list, pending, 0).tone {
            Tone::Waiting => Self::Needs,
            Tone::Working => Self::Working,
            _ if bot.running > 0 => Self::Working,
            _ => Self::Available,
        }
    }

    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Needs => "Needs you",
            Self::Review => "To review",
            Self::Working => "Working",
            Self::Available => "Available",
            Self::Paused => "Paused",
            Self::Offline => "Offline",
        }
    }

    pub(crate) fn color(self) -> Token {
        match self {
            Self::Needs => WAITING_TEXT,
            Self::Review => GOAL_TEXT,
            Self::Working => WORKING,
            _ => TEXT_2,
        }
    }

    /// Whether its word carries a dot: something is happening or waits.
    pub(crate) fn dotted(self) -> bool {
        self <= Self::Working
    }

    pub(crate) fn mood(self) -> Mood {
        match self {
            Self::Needs => Mood::Pointing,
            Self::Paused => Mood::Asleep,
            _ => Mood::Idle,
        }
    }

    fn state(self) -> Option<&'static str> {
        match self {
            Self::Needs => Some("needs"),
            Self::Review => Some("review"),
            Self::Working => Some("working"),
            _ => None,
        }
    }
}

/// Every bot's tasks that wait or run, by bot, the ones that changed last first.
pub(crate) fn by_bot<'a>(tasks: impl Iterator<Item = &'a WorkRow>) -> HashMap<&'a str, Vec<&'a WorkRow>> {
    let mut out: HashMap<&str, Vec<&WorkRow>> = HashMap::new();
    for t in tasks.filter(|t| matches!(t.state.as_str(), "needs" | "review" | "working")) {
        out.entry(&t.bot_id).or_default().push(t);
    }
    out.values_mut().for_each(|t| t.sort_by_key(|t| (std::cmp::Reverse(t.state_at), t.task_id.clone())));
    out
}

/// The line under a bot's name: the task it stands on, what it needs, what it is for, else its computer.
pub(crate) fn line(bot: &BotInfo, standing: Standing, tasks: &[&WorkRow], machine: &str) -> String {
    let task = standing.state().and_then(|s| tasks.iter().find(|t| t.state == s)).map(|t| t.title.as_str());
    let needs = (standing == Standing::Needs).then_some(bot.needs.as_str());
    let said = [task.unwrap_or_default(), needs.unwrap_or_default(), &bot.job].into_iter().find(|s| !s.trim().is_empty()).unwrap_or(machine);
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The names more than one bot has, which then show their computers.
pub(crate) fn shared_names(bots: &[BotInfo]) -> HashSet<String> {
    let mut seen = HashSet::new();
    bots.iter().filter(|b| !seen.insert(b.name.to_lowercase())).map(|b| b.name.to_lowercase()).collect()
}

pub(crate) fn finds(query: &str, texts: &[&str]) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty() || texts.iter().any(|t| t.to_lowercase().contains(&query))
}

/// The main bot: the one chosen if it still exists, else the oldest.
pub(crate) fn main_bot<'a>(bots: &'a [BotInfo], chosen: Option<&str>) -> Option<&'a BotInfo> {
    chosen.and_then(|id| bots.iter().find(|b| b.id == id)).or_else(|| bots.iter().min_by_key(|b| (b.created_at, b.id.clone())))
}

/// The bot whose Home chat runs in `terminal`: such a chat sits in the bot's own folder, in no project's worktree.
pub(crate) fn home_of<'a>(bots: &'a [BotInfo], terminal: &str) -> Option<&'a BotInfo> {
    bots.iter().find(|b| !terminal.is_empty() && b.terminal_id == terminal)
}

/// What a stop says it did, as its toast.
pub(crate) fn stopped(turns: u32, workers: u32, queued: u32) -> String {
    let n = |n: u32, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    match (turns, workers, queued) {
        (0, 0, 0) => "Nothing to stop".to_string(),
        (_, 0, 0) => "Stopped what it was doing".to_string(),
        (_, w, 0) => format!("Stopped {}", n(w, "worker", "workers")),
        (_, 0, q) => format!("Dropped {}", n(q, "queued worker", "queued workers")),
        (_, w, q) => format!("Stopped {} and dropped {} queued", n(w, "worker", "workers"), q),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot(id: &str, created_at: i64) -> BotInfo {
        BotInfo { id: id.into(), name: id.into(), created_at, terminal_id: format!("t-{id}"), ..Default::default() }
    }

    fn session(terminal: &str, status: &str) -> Summary {
        Summary { id: "h".into(), terminal_id: terminal.into(), status: status.into(), attached: true, updated_at: 5, ..Default::default() }
    }

    fn task(id: &str, bot: &str, state: &str, state_at: i64) -> WorkRow {
        WorkRow { task_id: id.into(), bot_id: bot.into(), title: format!("Task {id}"), state: state.into(), state_at, ..Default::default() }
    }

    #[test]
    fn the_main_bot_is_the_oldest_unless_another_was_chosen() {
        let bots = [bot("scout", 2), bot("zoe", 1), bot("specs", 3)];
        assert_eq!(main_bot(&bots, None).map(|b| b.id.as_str()), Some("zoe"));
        assert_eq!(main_bot(&bots, Some("specs")).map(|b| b.id.as_str()), Some("specs"));
        assert_eq!(main_bot(&bots, Some("gone")).map(|b| b.id.as_str()), Some("zoe"));
        assert!(main_bot(&[], None).is_none());
    }

    #[test]
    fn a_terminal_belongs_to_the_bot_whose_home_chat_runs_in_it() {
        let bots = [bot("zoe", 1), bot("scout", 2), BotInfo { id: "new".into(), ..Default::default() }];
        assert_eq!(home_of(&bots, "t-scout").map(|b| b.id.as_str()), Some("scout"));
        assert!(home_of(&bots, "t-other").is_none());
        assert!(home_of(&bots, "").is_none());
    }

    #[test]
    fn a_waiting_task_says_how_its_bot_stands_even_while_paused() {
        let b = BotInfo { attention: "review".into(), paused: true, ..bot("mira", 1) };
        assert_eq!(Standing::of(&b, &[session("t-mira", "working")], &[]), Standing::Review);
        assert_eq!(Standing::of(&BotInfo { attention: String::new(), ..b }, &[], &[]), Standing::Paused);
    }

    #[test]
    fn a_bot_whose_computer_is_unreachable_is_offline_whatever_waits() {
        let b = BotInfo { attention: "needs".into(), host_error: "gone".into(), ..bot("nova", 1) };
        assert_eq!(Standing::of(&b, &[], &[]), Standing::Offline);
    }

    #[test]
    fn a_question_in_its_chat_needs_you_and_a_turn_under_way_is_working() {
        let b = bot("pip", 1);
        let asks = Permission { request_id: "r".into(), agent_id: "h".into(), ..Default::default() };
        assert_eq!(Standing::of(&b, &[session("t-pip", "idle")], &[asks]), Standing::Needs);
        assert_eq!(Standing::of(&b, &[session("t-pip", "working")], &[]), Standing::Working);
        assert_eq!(Standing::of(&b, &[session("t-pip", "idle")], &[]), Standing::Available);
        assert_eq!(Standing::of(&BotInfo { running: 1, ..b }, &[], &[]), Standing::Working);
    }

    #[test]
    fn a_row_names_the_latest_task_it_stands_on_then_its_purpose_then_its_computer() {
        let tasks = [task("1", "mira", "review", 1), task("2", "mira", "review", 9), task("3", "mira", "working", 10), task("4", "mira", "closed", 11)];
        let tasks = by_bot(tasks.iter());
        let b = BotInfo { job: "Fixes bugs\nin the store".into(), ..bot("mira", 1) };
        assert_eq!(line(&b, Standing::Review, &tasks["mira"], "Studio"), "Task 2");
        assert_eq!(line(&b, Standing::Available, &tasks["mira"], "Studio"), "Fixes bugs in the store");
        assert_eq!(line(&b, Standing::Needs, &[], "Studio"), "Fixes bugs in the store");
        assert_eq!(line(&BotInfo { needs: "Wants to run make".into(), ..b.clone() }, Standing::Needs, &[], "Studio"), "Wants to run make");
        assert_eq!(line(&bot("sage", 1), Standing::Paused, &[], "Studio"), "Studio");
    }

    #[test]
    fn a_name_two_bots_share_is_told_apart_whatever_its_case() {
        let bots = [bot("Mira", 1), bot("mira", 2), bot("Pip", 3)];
        assert_eq!(shared_names(&bots), HashSet::from(["mira".to_string()]));
    }

    #[test]
    fn a_search_finds_part_of_a_name_or_a_purpose() {
        assert!(finds(" BUG", &["Mira", "Fixes bugs"]));
        assert!(!finds("order", &["Mira", "Fixes bugs"]));
        assert!(finds("  ", &["Mira"]));
    }

    #[test]
    fn a_stop_says_what_it_stopped() {
        assert_eq!(stopped(0, 0, 0), "Nothing to stop");
        assert_eq!(stopped(1, 0, 0), "Stopped what it was doing");
        assert_eq!(stopped(1, 2, 0), "Stopped 2 workers");
        assert_eq!(stopped(0, 1, 0), "Stopped 1 worker");
        assert_eq!(stopped(0, 0, 3), "Dropped 3 queued workers");
        assert_eq!(stopped(0, 2, 1), "Stopped 2 workers and dropped 1 queued");
    }
}
