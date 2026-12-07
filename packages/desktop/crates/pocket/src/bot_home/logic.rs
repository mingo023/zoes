//! Bot Home's decisions over plain data: which sessions are a bot's, what waits on the owner, what is at work, which
//! automations and files are its, and what its Home tab shows.

use crate::status::Status;
use agents::automations::Automation;
use agents::bots::{BotInfo, Skill};
use agents::{Permission, Summary};
use std::collections::HashSet;

/// How many asks Needs you shows before "Show N more".
pub(crate) const NEEDS_SHOWN: usize = 5;

/// The tabs of Bot Home's right panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BotSide {
    #[default]
    Activity,
    Connectors,
    Files,
}

impl BotSide {
    /// Each tab in rail order with its icon and its tooltip.
    pub(crate) const ALL: [(BotSide, &'static str, &'static str); 3] =
        [(BotSide::Activity, "activity", "Activity"), (BotSide::Connectors, "link", "Connectors"), (BotSide::Files, "explorer", "Files")];
}

/// `clicked`'s tab with the panel `open` on `side`: the tab to show, and whether the panel stays open.
pub(crate) fn pick(side: BotSide, open: bool, clicked: BotSide) -> (BotSide, bool) {
    (clicked, !(open && side == clicked))
}

/// The bot's sessions: the ones playing it, and every session delegated or forked from them, at any depth, in list order.
pub(crate) fn sessions_of<'a>(bot: &str, list: &'a [Summary]) -> Vec<&'a Summary> {
    let mut ids: HashSet<&str> = list.iter().filter(|a| a.bot.as_ref().is_some_and(|b| b.bot_id == bot)).map(|a| a.id.as_str()).collect();
    loop {
        let before = ids.len();
        for a in list {
            if !a.parent.is_empty() && ids.contains(a.parent.as_str()) {
                ids.insert(a.id.as_str());
            }
        }
        if ids.len() == before {
            break;
        }
    }
    list.iter().filter(|a| ids.contains(a.id.as_str())).collect()
}

/// One thing waiting on the owner.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Need {
    pub agent: String,
    pub terminal: String,
    /// The question's own words, what the agent wants to do, or its last line.
    pub title: String,
    /// Where it waits: "Permission · {tool} · Dev: {title}", "Your chat with {bot}", ...
    pub detail: String,
    /// A permission prompt, which leads the group.
    pub approval: bool,
    pub provider: String,
    pub at: i64,
}

/// What waits on the owner across the bot's sessions: approvals first, then questions and sessions waiting, oldest first.
pub(crate) fn needs_you(bot: &BotInfo, list: &[Summary], pending: &[Permission]) -> Vec<Need> {
    let mut needs: Vec<Need> = Vec::new();
    for a in sessions_of(&bot.id, list) {
        let place = if a.terminal_id == bot.terminal_id { format!("Your chat with {}", bot.name) } else { format!("{}: {}", who(&bot.id, a), a.title) };
        let asks: Vec<&Permission> = pending.iter().filter(|p| p.agent_id == a.id).collect();
        for p in &asks {
            let approval = p.questions().is_empty();
            let detail = if approval { format!("Permission · {} · {place}", p.tool_name) } else { place.clone() };
            needs.push(Need {
                agent: a.id.clone(),
                terminal: a.terminal_id.clone(),
                title: ask_text(p),
                detail,
                approval,
                provider: a.provider.clone(),
                at: a.updated_at,
            });
        }
        if asks.is_empty() && Status::of(a) == Some(Status::NeedsYou) {
            needs.push(Need {
                agent: a.id.clone(),
                terminal: a.terminal_id.clone(),
                title: last_line(&a.recap.said),
                detail: place,
                approval: false,
                provider: a.provider.clone(),
                at: a.updated_at,
            });
        }
    }
    needs.sort_by_key(|n| (!n.approval, n.at));
    needs
}

/// A session of the bot at work.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Busy {
    pub agent: String,
    pub terminal: String,
    pub title: String,
    pub provider: String,
    /// Whose session it is: "Home" for one of the bot's own chats, else the bot the worker plays ("Dev"), else "Worker".
    pub who: String,
}

/// The bot's sessions at work, the earliest started first.
pub(crate) fn in_progress(bot: &str, list: &[Summary]) -> Vec<Busy> {
    let mut busy: Vec<&Summary> = sessions_of(bot, list).into_iter().filter(|a| Status::of(a) == Some(Status::Working)).collect();
    busy.sort_by_key(|a| a.created_at);
    busy.into_iter()
        .map(|a| Busy { agent: a.id.clone(), terminal: a.terminal_id.clone(), title: a.title.clone(), provider: a.provider.clone(), who: who(bot, a) })
        .collect()
}

/// Who runs one of `bot`'s sessions: "Home" for its own chats, the other bot a delegated worker plays ("Dev", "QA"),
/// or "Worker" for a worker playing none.
fn who(bot: &str, a: &Summary) -> String {
    match &a.bot {
        Some(b) if b.bot_id == bot => "Home".to_string(),
        Some(b) if !b.name.is_empty() => b.name.clone(),
        _ => "Worker".to_string(),
    }
}

/// The automations that run as the bot: enabled ones first, then by name.
pub(crate) fn automations_of<'a>(bot: &str, all: &'a [Automation]) -> Vec<&'a Automation> {
    let mut mine: Vec<&Automation> = all.iter().filter(|a| a.bot_id == bot).collect();
    mine.sort_by(|a, b| b.enabled.cmp(&a.enabled).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    mine
}

/// A row of the Files tab: a path under the bot's folder.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FileRow {
    pub path: String,
    pub label: String,
    /// A skill the bot drafted that waits for the owner's approval; no run loads it.
    pub waiting: bool,
}

/// The files clients can know the bot has: its soul, its memory index, and each skill, by name.
pub(crate) fn files_of(skills: &[Skill]) -> Vec<FileRow> {
    let mut sorted: Vec<&Skill> = skills.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let fixed = [("SOUL.md", "SOUL.md"), ("MEMORY.md", "MEMORY.md")].map(|(p, l)| FileRow { path: p.into(), label: l.into(), waiting: false });
    fixed
        .into_iter()
        .chain(sorted.into_iter().map(|s| FileRow { path: format!("skills/{}/SKILL.md", s.name), label: s.name.clone(), waiting: !s.approved }))
        .collect()
}

/// What the Home tab shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Home {
    /// The Home chat's terminal.
    Chat(String),
    /// pocketd is starting its Home chat.
    Starting,
}

pub(crate) fn home(bot: &BotInfo) -> Home {
    if bot.terminal_id.is_empty() { Home::Starting } else { Home::Chat(bot.terminal_id.clone()) }
}

/// The Home chat Bot Home shows, which counts as on screen (so it asks for its history); none while it is starting.
pub(crate) fn shown_chat(bot: &BotInfo) -> Option<String> {
    match home(bot) {
        Home::Chat(terminal) => Some(terminal),
        Home::Starting => None,
    }
}

/// Whether Bot Home's chat floats its Delegated card: only while the right panel is collapsed, since the open panel's
/// In progress already lists the same workers.
pub(crate) fn delegated_card_shows(panel_open: bool) -> bool {
    !panel_open
}

/// A running bot with no Home chat gets one `bot.open`; `sent` holds the bots already asked.
pub(crate) fn wants_open(bot: &BotInfo, sent: &HashSet<String>) -> bool {
    bot.terminal_id.is_empty() && !bot.paused && !sent.contains(&bot.id)
}

/// What the Home tab says while the bot has no Home chat to show.
pub(crate) fn waiting_line(bot: &BotInfo) -> String {
    if bot.paused {
        "Paused. Nothing runs for you until you turn it back on.".to_string()
    } else {
        format!("{} is starting. Its Home chat opens here once it's ready.", bot.name)
    }
}

/// Of `total` asks, how many show and how many fold under "Show N more".
pub(crate) fn fold(total: usize, open: bool) -> (usize, usize) {
    if open || total <= NEEDS_SHOWN { (total, 0) } else { (NEEDS_SHOWN, total - NEEDS_SHOWN) }
}

/// An ask as one line: a question's own words, else what the agent wants to do.
fn ask_text(p: &Permission) -> String {
    p.questions().into_iter().map(|q| q.question).find(|q| !q.is_empty()).unwrap_or_else(|| p.ask())
}

/// The last non-empty line of what a session said.
fn last_line(said: &str) -> String {
    said.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use agents::automations::Automation;
    use agents::bots::{BotInfo, Skill};
    use agents::{Permission, Summary};
    use std::collections::HashSet;

    fn bot(id: &str, name: &str, terminal: &str) -> BotInfo {
        BotInfo { id: id.into(), name: name.into(), terminal_id: terminal.into(), ..Default::default() }
    }

    fn session(id: &str, bot_id: Option<&str>, parent: &str, status: &str, created: i64) -> Summary {
        Summary {
            id: id.into(),
            terminal_id: format!("term-{id}"),
            title: format!("Title of {id}"),
            provider: "claude".into(),
            parent: parent.into(),
            status: status.into(),
            attached: true,
            created_at: created,
            updated_at: created,
            bot: bot_id.map(|b| agents::Bot { bot_id: b.into(), name: "SEO watcher".into(), ..Default::default() }),
            ..Default::default()
        }
    }

    fn ask(agent: &str, tool: &str) -> Permission {
        Permission { request_id: format!("req-{agent}"), agent_id: agent.into(), tool_name: tool.into(), ..Default::default() }
    }

    fn question(agent: &str, text: &str) -> Permission {
        let detail = agents::Detail { input: serde_json::json!({"questions": [{"question": text}]}), ..Default::default() };
        Permission { detail, ..ask(agent, "AskUserQuestion") }
    }

    #[test]
    fn a_bots_sessions_are_its_own_chats_and_every_worker_under_them_at_any_depth() {
        let list = vec![
            session("home", Some("bot_seo"), "", "idle", 1),
            session("w1", None, "home", "working", 2),
            session("w2", None, "w1", "working", 3),
            session("other", Some("bot_qa"), "", "idle", 4),
            session("stray", None, "other", "working", 5),
        ];
        let ids: Vec<&str> = sessions_of("bot_seo", &list).iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["home", "w1", "w2"]);
    }

    #[test]
    fn approvals_lead_what_needs_you_and_each_says_where_it_waits() {
        let list = vec![session("home", Some("bot_seo"), "", "idle", 1), session("w1", None, "home", "working", 2)];
        let pending = vec![question("home", "Which site first?"), ask("w1", "Bash"), ask("elsewhere", "Bash")];
        let needs = needs_you(&bot("bot_seo", "SEO watcher", "term-home"), &list, &pending);
        assert_eq!(needs.len(), 2);
        assert!(needs[0].approval && needs[0].agent == "w1");
        assert_eq!(needs[0].detail, "Permission · Bash · Worker: Title of w1");
        assert_eq!((needs[1].agent.as_str(), needs[1].title.as_str()), ("home", "Which site first?"));
        assert_eq!(needs[1].detail, "Your chat with SEO watcher");
    }

    #[test]
    fn a_session_waiting_on_the_owner_with_no_pending_ask_still_needs_you() {
        let mut home = session("home", Some("bot_seo"), "", "needsYou", 1);
        home.recap.said = "I drafted the plan.\nWhich site first?\n".into();
        let needs = needs_you(&bot("bot_seo", "SEO watcher", "term-home"), &[home], &[]);
        assert_eq!(needs.len(), 1);
        assert_eq!(needs[0].title, "Which site first?");
        assert!(!needs[0].approval);
    }

    #[test]
    fn in_progress_lists_the_bots_sessions_at_work_the_earliest_first() {
        let list = vec![session("w2", None, "home", "working", 3), session("home", Some("bot_seo"), "", "idle", 1), session("w1", None, "home", "working", 2)];
        let busy = in_progress("bot_seo", &list);
        let working: Vec<&str> = busy.iter().map(|b| b.agent.as_str()).collect();
        assert_eq!(working, ["w1", "w2"]);
        assert!(busy.iter().all(|b| b.who == "Worker"));
    }

    #[test]
    fn a_worker_delegated_to_another_bot_is_named_by_that_bot_and_the_bots_own_chat_is_home() {
        let mut dev = session("w1", Some("bot_dev"), "home", "working", 2);
        dev.bot = Some(agents::Bot { bot_id: "bot_dev".into(), name: "Dev".into(), ..Default::default() });
        let list = vec![session("home", Some("bot_seo"), "", "working", 1), dev, session("w2", None, "home", "working", 3)];
        let busy = in_progress("bot_seo", &list);
        let who: Vec<&str> = busy.iter().map(|b| b.who.as_str()).collect();
        assert_eq!(who, ["Home", "Dev", "Worker"]);
        let needs = needs_you(&bot("bot_seo", "SEO watcher", "term-home"), &list, &[ask("w1", "Bash")]);
        assert_eq!(needs[0].detail, "Permission · Bash · Dev: Title of w1");
    }

    #[test]
    fn only_the_automations_that_run_as_the_bot_show_enabled_ones_first() {
        let auto = |id: &str, bot: &str, enabled: bool| -> Automation {
            serde_json::from_value(serde_json::json!({
                "id": id, "name": id, "prompt": "", "provider": "claude", "folder": "",
                "schedule": {"kind": "interval", "everyMin": 60}, "enabled": enabled, "botId": bot
            }))
            .expect("an automation decodes")
        };
        let all = vec![auto("b-paused", "bot_seo", false), auto("other", "bot_qa", true), auto("a-on", "bot_seo", true)];
        let ids: Vec<&str> = automations_of("bot_seo", &all).iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["a-on", "b-paused"]);
    }

    #[test]
    fn the_files_tab_lists_the_soul_the_memory_and_each_skill_marking_one_waiting_for_approval() {
        let skills =
            vec![Skill { name: "weekly-report".into(), sha: "a1".into(), approved: true }, Skill { name: "audit".into(), sha: "b2".into(), approved: false }];
        let files = files_of(&skills);
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["SOUL.md", "MEMORY.md", "skills/audit/SKILL.md", "skills/weekly-report/SKILL.md"]);
        assert!(files[2].waiting && !files[3].waiting);
        assert_eq!(files[3].label, "weekly-report");
    }

    #[test]
    fn a_bot_with_no_home_chat_is_opened_once_and_shows_it_is_starting() {
        let mut sent = HashSet::new();
        let new = bot("bot_new", "Writer", "");
        assert_eq!(home(&new), Home::Starting);
        assert!(wants_open(&new, &sent));
        sent.insert("bot_new".to_string());
        assert!(!wants_open(&new, &sent));
        let paused = BotInfo { paused: true, ..bot("bot_p", "Paused", "") };
        assert!(!wants_open(&paused, &HashSet::new()));
        assert_eq!(home(&bot("bot_seo", "SEO", "term-home")), Home::Chat("term-home".into()));
    }

    #[test]
    fn bot_homes_chat_is_on_screen_once_it_has_one() {
        assert_eq!(shown_chat(&bot("bot_seo", "SEO", "term-home")).as_deref(), Some("term-home"));
        assert_eq!(shown_chat(&bot("bot_new", "Writer", "")), None);
    }

    #[test]
    fn bot_homes_chat_floats_its_delegated_card_only_while_the_right_panel_is_collapsed() {
        assert!(delegated_card_shows(false));
        assert!(!delegated_card_shows(true));
    }

    #[test]
    fn needs_you_shows_five_then_folds_the_rest_unless_opened() {
        assert_eq!(fold(3, false), (3, 0));
        assert_eq!(fold(8, false), (5, 3));
        assert_eq!(fold(8, true), (8, 0));
    }

    #[test]
    fn a_panel_tab_opens_the_panel_on_it_and_a_second_press_shuts_it() {
        assert_eq!(pick(BotSide::Activity, true, BotSide::Files), (BotSide::Files, true));
        assert_eq!(pick(BotSide::Files, true, BotSide::Files), (BotSide::Files, false));
        assert_eq!(pick(BotSide::Files, false, BotSide::Files), (BotSide::Files, true));
    }

    #[test]
    fn a_bot_with_no_home_chat_says_it_is_starting_unless_it_is_paused() {
        assert_eq!(waiting_line(&bot("bot_new", "Writer", "")), "Writer is starting. Its Home chat opens here once it's ready.");
        let paused = BotInfo { paused: true, ..bot("bot_p", "Writer", "") };
        assert_eq!(waiting_line(&paused), "Paused. Nothing runs for you until you turn it back on.");
    }
}
