//! The bot list's decisions over plain data (bots.v2): each bot's row (its mark, second line and age), the asks
//! waiting on the owner, what its fold holds, the group rows, what its menus offer, which bot is selected and when a
//! row's hover card shows.

use crate::status::Status;
use agents::bots::{BotInfo, GroupInfo};
use agents::{Permission, Summary};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// How long the pointer rests on a row before its card shows, as the sidebar's tree card waits.
pub(crate) const WAIT: Duration = Duration::from_millis(350);
/// How long a card stays after the pointer leaves both its row and the card.
pub(crate) const CLOSE: Duration = Duration::from_millis(120);
/// How many asks a hover card lists before "+N more asks".
const SHOWN_ASKS: usize = 3;
/// How many members' faces a group row shows.
const FACES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AskKind {
    /// A question the bot asked.
    Answer,
    /// A tool it wants to run.
    Approval,
}

impl AskKind {
    /// How a hover card names the ask.
    pub(crate) fn label(self) -> &'static str {
        match self {
            AskKind::Answer => "Question for you",
            AskKind::Approval => "Wants your approval",
        }
    }
}

/// A pending ask of one of the bot's runs or workers.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ask {
    pub request: String,
    pub agent: String,
    pub kind: AskKind,
    /// The question's words, else what it wants to do.
    pub text: String,
}

/// A row in a bot's fold: its home chat or another run at depth 0, a session one of them delegated at depth 1.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Chat {
    pub agent: String,
    pub title: String,
    pub status: Option<Status>,
    pub depth: usize,
}

/// A bot's row on the list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub id: String,
    pub name: String,
    /// Its emoji, else its initials.
    pub face: String,
    pub paused: bool,
    /// Its most urgent run's or worker's status; none while nothing runs.
    pub status: Option<Status>,
    pub line: String,
    /// When anything of it last changed, else when it was made, in ms.
    pub since: i64,
    pub asks: Vec<Ask>,
    /// Its home chat's agent id, while one runs.
    pub home: Option<String>,
    pub chats: Vec<Chat>,
}

/// A group's row: its name, its lead while that bot exists, and its first members' faces.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GroupRow {
    pub id: String,
    pub name: String,
    pub lead: Option<String>,
    pub faces: Vec<String>,
    pub members: usize,
    /// The members that exist, in order, as (bot id, name): what the group's fold lists when it has no lead.
    pub bots: Vec<(String, String)>,
}

pub(crate) fn face(bot: &BotInfo) -> String {
    if bot.avatar.is_empty() { crate::util::initials(&bot.name) } else { bot.avatar.clone() }
}

fn is_home(bot: &BotInfo, a: &Summary) -> bool {
    !bot.terminal_id.is_empty() && a.terminal_id == bot.terminal_id
}

/// The bot's runs: its home chat first, then the rest newest first.
fn runs<'a>(bot: &BotInfo, list: &'a [Summary]) -> Vec<&'a Summary> {
    let mut own: Vec<&Summary> = list.iter().filter(|a| a.bot.as_ref().is_some_and(|b| b.bot_id == bot.id) || is_home(bot, a)).collect();
    own.sort_by_key(|a| (!is_home(bot, a), std::cmp::Reverse(a.created_at)));
    own
}

fn ask_of(p: &Permission) -> Ask {
    let question = p.questions().into_iter().map(|q| q.question).find(|q| !q.is_empty());
    let kind = if question.is_some() { AskKind::Answer } else { AskKind::Approval };
    Ask { request: p.request_id.clone(), agent: p.agent_id.clone(), kind, text: question.unwrap_or_else(|| p.ask()) }
}

/// What the row's second line says, most pressing first. A first run that failed says so, as its mark does.
fn line(bot: &BotInfo, asks: &[Ask], status: Option<Status>, home: Option<&str>, all: &[&Summary]) -> String {
    if bot.paused {
        return "Paused".to_string();
    }
    if let Some(a) = asks.first() {
        return match a.kind {
            AskKind::Answer => "Question for you",
            AskKind::Approval => "Permission needed",
        }
        .to_string();
    }
    if status == Some(Status::NeedsYou) {
        return "Needs you".to_string();
    }
    if bot.first_run && status == Some(Status::Failed) {
        return "Setup failed".to_string();
    }
    match all.iter().find(|a| Status::of(a) == Some(Status::Working)) {
        Some(a) if Some(a.id.as_str()) == home => "Replying".to_string(),
        Some(a) => format!("Replying in {}", a.title),
        None => "Idle".to_string(),
    }
}

/// Bot `bot`'s row, from the sessions in `list` and the asks in `pending`.
pub(crate) fn entry(bot: &BotInfo, list: &[Summary], pending: &[Permission]) -> Entry {
    let own = runs(bot, list);
    let home = own.first().filter(|a| is_home(bot, a)).map(|a| a.id.clone());
    let (mut chats, mut all) = (Vec::new(), Vec::new());
    for a in &own {
        let title = if Some(&a.id) == home.as_ref() { "Home".to_string() } else { a.title.clone() };
        chats.push(Chat { agent: a.id.clone(), title, status: Status::of(a), depth: 0 });
        all.push(*a);
        let mut workers: Vec<&Summary> = list.iter().filter(|w| w.parent == a.id && !own.iter().any(|o| o.id == w.id)).collect();
        workers.sort_by_key(|w| w.created_at);
        for w in workers {
            chats.push(Chat { agent: w.id.clone(), title: w.title.clone(), status: Status::of(w), depth: 1 });
            all.push(w);
        }
    }
    let asks: Vec<Ask> = pending.iter().filter(|p| all.iter().any(|a| a.id == p.agent_id)).map(ask_of).collect();
    let status = all.iter().filter_map(|a| Status::of(a)).min();
    let since = all.iter().map(|a| a.updated_at).max().unwrap_or(bot.created_at);
    let line = line(bot, &asks, status, home.as_deref(), &all);
    Entry { id: bot.id.clone(), name: bot.name.clone(), face: face(bot), paused: bot.paused, status, line, since, asks, home, chats }
}

/// Every bot's row, in the list's order.
pub(crate) fn entries(bots: &[BotInfo], list: &[Summary], pending: &[Permission]) -> Vec<Entry> {
    bots.iter().map(|b| entry(b, list, pending)).collect()
}

/// How many asks wait on the owner across all bots' runs and workers, each counted once: the rail's Bots count.
pub(crate) fn waiting(bots: &[BotInfo], list: &[Summary], pending: &[Permission]) -> usize {
    let runs: HashSet<&str> = bots.iter().flat_map(|b| runs(b, list)).map(|a| a.id.as_str()).collect();
    let reach: HashSet<&str> = list.iter().filter(|a| runs.contains(a.id.as_str()) || runs.contains(a.parent.as_str())).map(|a| a.id.as_str()).collect();
    pending.iter().filter(|p| reach.contains(p.agent_id.as_str())).map(|p| p.request_id.as_str()).collect::<HashSet<_>>().len()
}

/// Every group's row, in the list's order.
pub(crate) fn group_rows(groups: &[GroupInfo], bots: &[BotInfo]) -> Vec<GroupRow> {
    groups
        .iter()
        .map(|g| GroupRow {
            id: g.id.clone(),
            name: g.name.clone(),
            lead: bots.iter().any(|b| b.id == g.lead_bot_id).then(|| g.lead_bot_id.clone()),
            faces: g.members.iter().filter_map(|m| bots.iter().find(|b| b.id == *m)).take(FACES).map(face).collect(),
            members: g.members.len(),
            bots: g.members.iter().filter_map(|m| bots.iter().find(|b| b.id == *m)).map(|b| (b.id.clone(), b.name.clone())).collect(),
        })
        .collect()
}

/// The bot selected stays while it exists; else the most recently active one is (the first of a tie), none with no bots.
pub(crate) fn keep_selected(selected: Option<String>, entries: &[Entry]) -> Option<String> {
    let recent = || entries.iter().rev().max_by_key(|e| e.since).map(|e| e.id.clone());
    selected.filter(|id| entries.iter().any(|e| e.id == *id)).or_else(recent)
}

pub(crate) fn needs_heading(n: usize) -> String {
    if n == 1 { "1 thing needs you".to_string() } else { format!("{n} things need you") }
}

/// The asks a hover card lists, and how many it folds.
pub(crate) fn shown_asks(asks: &[Ask]) -> (&[Ask], usize) {
    let n = asks.len().min(SHOWN_ASKS);
    (&asks[..n], asks.len() - n)
}

pub(crate) fn more_asks(n: usize) -> String {
    if n == 1 { "+1 more ask".to_string() } else { format!("+{n} more asks") }
}

/// A row of the + menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum NewItem {
    Bot,
    Templates,
    Group,
}

impl NewItem {
    pub(crate) fn label(self) -> &'static str {
        match self {
            NewItem::Bot => "New bot",
            NewItem::Templates => "Browse templates",
            NewItem::Group => "New group",
        }
    }

    pub(crate) fn icon(self) -> &'static str {
        match self {
            NewItem::Bot => "bot",
            NewItem::Templates => "layout-grid",
            NewItem::Group => "people",
        }
    }
}

/// The + menu's rows: New group shows only with two bots or more (hidden, not dimmed: the app has no disabled menu
/// row, and none is invented).
pub(crate) fn new_items(bots: usize) -> Vec<NewItem> {
    let mut items = vec![NewItem::Bot, NewItem::Templates];
    if bots >= 2 {
        items.push(NewItem::Group);
    }
    items
}

/// What a bot's row, menu or hover card does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum BotAction {
    Open,
    Rename,
    Settings,
    Pause,
    Resume,
    Delete,
}

impl BotAction {
    pub(crate) fn label(self) -> &'static str {
        match self {
            BotAction::Open => "Open Home",
            BotAction::Rename => "Rename…",
            BotAction::Settings => "Bot settings…",
            BotAction::Pause => "Pause bot",
            BotAction::Resume => "Resume bot",
            BotAction::Delete => "Delete bot",
        }
    }

    pub(crate) fn icon(self) -> &'static str {
        match self {
            BotAction::Open => "bot",
            BotAction::Rename => "compose",
            BotAction::Settings => "settings",
            BotAction::Pause => "stop",
            BotAction::Resume => "play",
            BotAction::Delete => "trash",
        }
    }
}

/// A bot's context menu, Orca's order (Rename, Bot settings…, Pause/Resume), Delete last.
pub(crate) fn bot_actions(paused: bool) -> [BotAction; 4] {
    [BotAction::Rename, BotAction::Settings, if paused { BotAction::Resume } else { BotAction::Pause }, BotAction::Delete]
}

/// What a group row's context menu does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum GroupAction {
    Rename,
    /// Opens the Manage members dialog on the group.
    Members,
    /// Saves the group as a template, under a name the owner types.
    SaveTemplate,
    Delete,
}

impl GroupAction {
    pub(crate) fn label(self) -> &'static str {
        match self {
            GroupAction::Rename => "Rename…",
            GroupAction::Members => "Manage members\u{2026}",
            GroupAction::SaveTemplate => "Save as template…",
            GroupAction::Delete => "Delete group",
        }
    }

    pub(crate) fn icon(self) -> &'static str {
        match self {
            GroupAction::Rename => "compose",
            GroupAction::Members => "people",
            GroupAction::SaveTemplate => "copy",
            GroupAction::Delete => "trash",
        }
    }
}

/// A group's context menu, as the Projects sidebar's group menu: Rename, Manage members, Save as template, Delete last.
pub(crate) fn group_actions() -> [GroupAction; 4] {
    [GroupAction::Rename, GroupAction::Members, GroupAction::SaveTemplate, GroupAction::Delete]
}

/// The name a rename sends: the typed one trimmed, unless it is blank or the name it already has.
pub(crate) fn renamed(current: &str, typed: &str) -> Option<String> {
    let typed = typed.trim();
    (!typed.is_empty() && typed != current).then(|| typed.to_string())
}

/// Which bot's hover card shows: once the pointer rests on its row; at once on another row while one shows; kept while
/// the pointer is on the row or the card; gone `CLOSE` after it leaves both.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Hover {
    row: Option<(String, Instant)>,
    on_card: bool,
    left: Option<Instant>,
    shown: Option<String>,
}

impl Hover {
    /// The pointer entered `id`'s row. True when its card shows at once; else ask [`Self::waited`] after [`WAIT`].
    pub(crate) fn enter_row(&mut self, id: &str, now: Instant) -> bool {
        self.row = Some((id.to_string(), now));
        self.left = None;
        if self.shown.is_some() {
            self.shown = Some(id.to_string());
            return true;
        }
        false
    }

    /// True when the pointer has rested on `id`'s row for [`WAIT`] and its card now shows.
    pub(crate) fn waited(&mut self, id: &str, now: Instant) -> bool {
        let rested = self.row.as_ref().is_some_and(|(r, at)| r == id && now.duration_since(*at) >= WAIT);
        if rested && self.shown.as_deref() != Some(id) {
            self.shown = Some(id.to_string());
            return true;
        }
        false
    }

    /// The pointer left `id`'s row; ask [`Self::closed`] after [`CLOSE`].
    pub(crate) fn leave_row(&mut self, id: &str, now: Instant) {
        if self.row.as_ref().is_some_and(|(r, _)| r == id) {
            self.row = None;
            self.left = Some(now);
        }
    }

    /// The pointer entered (`over`) or left the shown card.
    pub(crate) fn card(&mut self, over: bool, now: Instant) {
        self.on_card = over;
        self.left = if over { None } else { Some(now) };
    }

    /// True when the card hid: the pointer has been off both row and card for [`CLOSE`].
    pub(crate) fn closed(&mut self, now: Instant) -> bool {
        let gone = self.row.is_none() && !self.on_card && self.left.is_some_and(|t| now.duration_since(t) >= CLOSE);
        gone && self.shown.take().is_some()
    }

    /// A press hides the card until the pointer rests on a row again. True when one showed.
    pub(crate) fn press(&mut self) -> bool {
        self.row = None;
        self.on_card = false;
        self.shown.take().is_some()
    }

    /// A card of a bot no longer listed hides.
    pub(crate) fn forget(&mut self, ids: &[String]) {
        if self.shown.as_ref().is_some_and(|s| !ids.contains(s)) {
            self.shown = None;
        }
    }

    pub(crate) fn shows(&self) -> Option<&str> {
        self.shown.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agents::Bot;
    use std::time::{Duration, Instant};

    fn bot(id: &str, name: &str, terminal: &str) -> BotInfo {
        BotInfo { id: id.into(), name: name.into(), terminal_id: terminal.into(), created_at: 5, ..Default::default() }
    }

    fn run(id: &str, bot_id: &str, terminal: &str, status: &str, updated_at: i64) -> Summary {
        let bot = Some(Bot { bot_id: bot_id.into(), ..Default::default() });
        Summary {
            id: id.into(),
            terminal_id: terminal.into(),
            status: status.into(),
            attached: true,
            bot,
            updated_at,
            title: format!("{id} title"),
            ..Default::default()
        }
    }

    fn worker(id: &str, parent: &str, status: &str, created_at: i64) -> Summary {
        Summary { id: id.into(), parent: parent.into(), status: status.into(), attached: true, created_at, title: format!("{id} title"), ..Default::default() }
    }

    fn ask(request: &str, agent: &str) -> Permission {
        Permission { request_id: request.into(), agent_id: agent.into(), tool_name: "Bash".into(), ..Default::default() }
    }

    #[test]
    fn a_bots_fold_holds_its_home_then_its_workers_and_its_mark_is_its_most_urgent_run() {
        let list = vec![
            run("home", "bot-1", "t1", "idle", 10),
            worker("w2", "home", "working", 2),
            worker("w1", "home", "needsYou", 1),
            run("other", "bot-2", "t2", "idle", 1),
        ];
        let e = entry(&bot("bot-1", "Captain", "t1"), &list, &[]);
        assert_eq!(e.home.as_deref(), Some("home"));
        assert_eq!(e.chats.iter().map(|c| (c.agent.as_str(), c.depth)).collect::<Vec<_>>(), [("home", 0), ("w1", 1), ("w2", 1)]);
        assert_eq!(e.chats[0].title, "Home");
        assert_eq!(e.status, Some(Status::NeedsYou));
        assert_eq!(e.since, 10);
    }

    #[test]
    fn a_bot_that_never_ran_is_idle_since_it_was_made_and_shows_its_emoji_or_initials() {
        let mut b = bot("bot-1", "SEO watcher", "");
        let e = entry(&b, &[], &[]);
        assert_eq!((e.home.as_deref(), e.status, e.line.as_str(), e.since), (None, None, "Idle", 5));
        assert_eq!(e.face, crate::util::initials("SEO watcher"));
        b.avatar = "🔎".into();
        assert_eq!(entry(&b, &[], &[]).face, "🔎");
    }

    #[test]
    fn the_second_line_says_paused_then_what_waits_on_the_owner_then_where_it_replies() {
        let b = bot("bot-1", "Captain", "t1");
        let replying = vec![run("home", "bot-1", "t1", "working", 1)];
        assert_eq!(entry(&b, &replying, &[]).line, "Replying");
        let elsewhere = vec![run("home", "bot-1", "t1", "idle", 1), worker("w1", "home", "working", 1)];
        assert_eq!(entry(&b, &elsewhere, &[]).line, "Replying in w1 title");
        let asking = vec![run("home", "bot-1", "t1", "needsYou", 1)];
        assert_eq!(entry(&b, &asking, &[ask("r1", "home")]).line, "Permission needed");
        assert_eq!(entry(&b, &asking, &[]).line, "Needs you");
        let paused = BotInfo { paused: true, ..b };
        assert_eq!(entry(&paused, &asking, &[ask("r1", "home")]).line, "Paused");
    }

    #[test]
    fn a_bot_whose_first_run_failed_says_setup_failed_not_idle() {
        let b = BotInfo { first_run: true, ..bot("bot-1", "Nova", "t1") };
        let failed = vec![Summary { failed: true, error: "claude exited with status 1".into(), ..run("home", "bot-1", "t1", "done", 1) }];
        let e = entry(&b, &failed, &[]);
        assert_eq!((e.status, e.line.as_str()), (Some(Status::Failed), "Setup failed"));
        let set_up = BotInfo { first_run: false, ..b };
        assert_ne!(entry(&set_up, &failed, &[]).line, "Setup failed");
    }

    #[test]
    fn a_bots_asks_are_its_runs_and_its_workers_and_the_rail_counts_each_ask_once() {
        let bots = [bot("bot-1", "Captain", "t1"), bot("bot-2", "Dev", "")];
        // w1 is the Captain's worker and a run of the Dev bot, so its ask shows on both rows but counts once.
        let list = vec![run("home", "bot-1", "t1", "needsYou", 1), run("w1", "bot-2", "", "needsYou", 1), worker("x", "", "needsYou", 1)];
        let list = list.into_iter().map(|mut a| {
            if a.id == "w1" {
                a.parent = "home".into();
            }
            a
        });
        let list: Vec<Summary> = list.collect();
        let pending = [ask("r1", "home"), ask("r2", "w1"), ask("r3", "x")];
        let all = entries(&bots, &list, &pending);
        assert_eq!(all[0].asks.iter().map(|a| a.request.as_str()).collect::<Vec<_>>(), ["r1", "r2"]);
        assert_eq!(all[1].asks.iter().map(|a| a.request.as_str()).collect::<Vec<_>>(), ["r2"]);
        assert_eq!(all[0].asks[0].kind, AskKind::Approval);
        assert_eq!(waiting(&bots, &list, &pending), 2);
        assert_eq!(waiting(&[], &list, &pending), 0);
    }

    #[test]
    fn the_hover_card_names_how_many_things_wait_and_folds_the_rest() {
        assert_eq!(needs_heading(1), "1 thing needs you");
        assert_eq!(needs_heading(4), "4 things need you");
        let asks: Vec<Ask> = (0..5).map(|i| Ask { request: format!("r{i}"), agent: "a".into(), kind: AskKind::Answer, text: String::new() }).collect();
        let (shown, more) = shown_asks(&asks);
        assert_eq!((shown.len(), more), (3, 2));
        assert_eq!(more_asks(2), "+2 more asks");
        assert_eq!(more_asks(1), "+1 more ask");
    }

    #[test]
    fn a_group_row_names_its_lead_only_while_that_bot_exists() {
        let bots = [bot("bot-1", "Captain", ""), bot("bot-2", "Dev", "")];
        let groups = [
            GroupInfo {
                id: "g1".into(),
                name: "Crew".into(),
                lead_bot_id: "bot-1".into(),
                members: vec!["bot-1".into(), "bot-2".into()],
                ..Default::default()
            },
            GroupInfo { id: "g2".into(), name: "Gone".into(), lead_bot_id: "bot-9".into(), ..Default::default() },
        ];
        let rows = group_rows(&groups, &bots);
        assert_eq!((rows[0].lead.as_deref(), rows[0].members), (Some("bot-1"), 2));
        assert_eq!(rows[0].faces, [crate::util::initials("Captain"), crate::util::initials("Dev")]);
        assert_eq!(rows[1].lead, None);
        assert_eq!(rows[0].bots, [("bot-1".to_string(), "Captain".to_string()), ("bot-2".to_string(), "Dev".to_string())]);
        assert!(rows[1].bots.is_empty());
    }

    #[test]
    fn the_selection_stays_on_a_bot_that_still_exists_else_falls_to_the_most_recently_active() {
        let bots = [bot("bot-1", "A", ""), bot("bot-2", "B", ""), bot("bot-3", "C", "")];
        let list = [run("r2", "bot-2", "t2", "idle", 90), run("r3", "bot-3", "t3", "idle", 40)];
        let rows = entries(&bots, &list, &[]);
        assert_eq!(keep_selected(Some("bot-3".into()), &rows).as_deref(), Some("bot-3"));
        assert_eq!(keep_selected(Some("bot-9".into()), &rows).as_deref(), Some("bot-2"));
        assert_eq!(keep_selected(None, &rows).as_deref(), Some("bot-2"));
        let idle = entries(&bots, &[], &[]);
        assert_eq!(keep_selected(None, &idle).as_deref(), Some("bot-1"));
        assert_eq!(keep_selected(None, &[]), None);
    }

    #[test]
    fn new_group_needs_two_bots_and_a_paused_bot_offers_resume() {
        assert_eq!(new_items(1), [NewItem::Bot, NewItem::Templates]);
        assert_eq!(new_items(2), [NewItem::Bot, NewItem::Templates, NewItem::Group]);
        assert_eq!(bot_actions(false), [BotAction::Rename, BotAction::Settings, BotAction::Pause, BotAction::Delete]);
        assert_eq!(bot_actions(true)[2], BotAction::Resume);
        assert_eq!(BotAction::Delete.label(), "Delete bot");
    }

    #[test]
    fn a_hover_card_shows_after_a_rest_stays_while_on_the_card_and_hides_after_leaving_both() {
        let t0 = Instant::now();
        let mut h = Hover::default();
        assert!(!h.enter_row("bot-1", t0));
        assert!(!h.waited("bot-1", t0 + Duration::from_millis(100)));
        assert!(h.waited("bot-1", t0 + WAIT));
        assert_eq!(h.shows(), Some("bot-1"));
        h.leave_row("bot-1", t0 + WAIT);
        h.card(true, t0 + WAIT + Duration::from_millis(50));
        assert!(!h.closed(t0 + WAIT + CLOSE * 3));
        h.card(false, t0 + WAIT * 2);
        assert!(!h.closed(t0 + WAIT * 2 + Duration::from_millis(10)));
        assert!(h.closed(t0 + WAIT * 2 + CLOSE));
        assert_eq!(h.shows(), None);
    }

    #[test]
    fn moving_to_another_row_while_a_card_shows_swaps_it_at_once_and_a_press_hides_it() {
        let t0 = Instant::now();
        let mut h = Hover::default();
        h.enter_row("bot-1", t0);
        h.waited("bot-1", t0 + WAIT);
        h.leave_row("bot-1", t0 + WAIT);
        assert!(h.enter_row("bot-2", t0 + WAIT));
        assert_eq!(h.shows(), Some("bot-2"));
        assert!(h.press());
        assert_eq!(h.shows(), None);
        h.forget(&[]);
        assert!(!h.press());
    }

    #[test]
    fn a_bot_menu_starts_with_rename_and_a_group_menu_offers_rename_then_delete() {
        assert_eq!(BotAction::Rename.label(), "Rename…");
        assert_eq!(BotAction::Rename.icon(), "compose");
        assert_eq!(group_actions(), [GroupAction::Rename, GroupAction::Members, GroupAction::SaveTemplate, GroupAction::Delete]);
        assert_eq!(GroupAction::Rename.label(), "Rename…");
        assert_eq!(GroupAction::SaveTemplate.label(), "Save as template…");
        assert_eq!(GroupAction::SaveTemplate.icon(), "copy");
        assert_eq!(GroupAction::Delete.label(), "Delete group");
        assert_eq!(GroupAction::Delete.icon(), "trash");
    }

    #[test]
    fn a_rename_sends_the_trimmed_new_name_and_nothing_when_blank_or_unchanged() {
        assert_eq!(renamed("Planner", "  Release planner "), Some("Release planner".to_string()));
        assert_eq!(renamed("Planner", "Planner"), None);
        assert_eq!(renamed("Planner", " Planner "), None);
        assert_eq!(renamed("Planner", "   "), None);
    }

    #[test]
    fn a_group_menu_offers_manage_members_right_after_rename() {
        let menu = group_actions();
        assert_eq!(menu[..2], [GroupAction::Rename, GroupAction::Members]);
        assert_eq!(menu.last(), Some(&GroupAction::Delete));
        assert_eq!(GroupAction::Members.label(), "Manage members\u{2026}");
        assert_eq!(GroupAction::Members.icon(), "people");
    }
}
