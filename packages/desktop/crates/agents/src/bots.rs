//! Generic bots and groups as pocketd's bots.v2 sends them: the lists, the drafts bots proposed, the templates, each
//! bot's skills and the bot files a client read, and the replies to the bot requests this client sent.

use crate::Event;
use crate::ids::BOT;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

pub const BOT_EXISTS: &str = "bot_exists";
pub const UNKNOWN_BOT: &str = "unknown_bot";
pub const UNKNOWN_GROUP: &str = "unknown_group";
pub const STALE_FILE: &str = "stale_file";
pub const DRAFT_GONE: &str = "draft_gone";
pub const OWN_LOGIN_NOT_ACKNOWLEDGED: &str = "own_login_not_acknowledged";
/// The codes only a bots.v2 verb is refused with, so an error carrying one is a bot reply whatever its id.
const CODES: [&str; 6] = [BOT_EXISTS, UNKNOWN_BOT, UNKNOWN_GROUP, STALE_FILE, DRAFT_GONE, OWN_LOGIN_NOT_ACKNOWLEDGED];

/// A bot as pocketd's `bot.list` sends it. `project` is the project's path, empty for a bot of no project; `access`
/// its mode (ask, edits, auto, full); `terminal_id` its home chat, empty until it first opens; `avatar` an emoji, or
/// empty for its initials; `first_run` until the bot finished its setup; `connectors` its connectors' names.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct BotInfo {
    pub id: String,
    pub name: String,
    pub project: String,
    pub template: String,
    pub model: String,
    pub effort: String,
    pub access: String,
    pub github_identity: String,
    pub paused: bool,
    pub terminal_id: String,
    pub avatar: String,
    pub first_run: bool,
    pub connectors: Vec<String>,
    pub created_at: i64,
}

/// A group of bots as pocketd's `group.list` sends it: its members' bot ids in order, its lead's (empty for none),
/// and its GitHub identity (empty when it inherits).
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct GroupInfo {
    pub id: String,
    pub name: String,
    pub project: String,
    pub template: String,
    pub lead_bot_id: String,
    pub github_identity: String,
    pub members: Vec<String>,
    pub created_at: i64,
}

/// What a bot proposed and waits on the owner: a bot, a group or a skill. `bot_id` is the bot that proposed it (the
/// wire's `proposerBotId`; for a skill also the bot that gets it); `body` the proposal, the one of the wire's `bot`,
/// `group` or `skill` that is set; `result` the ids accept made.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Draft {
    pub id: String,
    pub bot_id: String,
    pub kind: String,
    pub body: Value,
    pub status: String,
    pub why: String,
    pub result: DraftResult,
    pub created_at: i64,
    pub expires_at: i64,
}

/// The ids `draft.accept` made: the new bots, and the group for a group draft (empty otherwise).
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct DraftResult {
    pub bot_ids: Vec<String>,
    pub group_id: String,
}

/// A draft as `draft.list` sends it: the body's one set field sits beside the others.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct WireDraft {
    id: String,
    kind: String,
    proposer_bot_id: String,
    status: String,
    why: String,
    bot: Option<Value>,
    group: Option<Value>,
    skill: Option<Value>,
    result: DraftResult,
    created_at: i64,
    expires_at: i64,
}

impl From<WireDraft> for Draft {
    fn from(d: WireDraft) -> Self {
        let body = d.bot.or(d.group).or(d.skill).unwrap_or_default();
        Draft {
            id: d.id,
            bot_id: d.proposer_bot_id,
            kind: d.kind,
            body,
            status: d.status,
            why: d.why,
            result: d.result,
            created_at: d.created_at,
            expires_at: d.expires_at,
        }
    }
}

/// A group template: built in, or one the owner saved.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct TemplateInfo {
    pub id: String,
    pub name: String,
    /// `builtin` or `user`.
    pub source: String,
    pub description: String,
    /// The lead member's key, empty for none.
    pub lead: String,
    /// `app` or `owner`: the identity a group made from it gets.
    pub github_identity: String,
    pub members: Vec<TemplateMember>,
    /// The connectors it offers, by name (offered, never attached).
    pub connectors: Vec<String>,
    /// How many automations a group made from it gets.
    pub automations: usize,
}

/// One bot a template makes: its key in the template, its name, its model (empty for the host default) and its
/// skills' names.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct TemplateMember {
    pub key: String,
    pub name: String,
    pub model: String,
    pub skills: Vec<String>,
}

/// One of a bot's skills; `approved` while its file still has the sha the owner approved.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Skill {
    pub name: String,
    pub sha: String,
    pub approved: bool,
}

/// A file in a bot's folder as pocketd last read or wrote it; `revision` is what a write must name as its base.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct BotFile {
    pub bot_id: String,
    pub path: String,
    pub content: String,
    pub revision: String,
}

/// pocketd refused the bot request `request`; `code` is one of the consts above, or empty for a plain refusal.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct BotError {
    pub request: String,
    pub code: String,
    pub message: String,
    pub detail: Value,
}

/// A bot the owner asks pocketd to make; only what they gave is sent.
#[derive(Serialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewBot {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// One sentence on what it does; SOUL.md's first paragraph.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub github_identity: Option<String>,
    /// The owner read the own-login warning; pocketd refuses own login without it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ack_own_login: bool,
}

/// The fields of a bot a `bot.update` changes; a field left `None` stays.
#[derive(Serialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BotPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub github_identity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused: Option<bool>,
}

/// A group the owner asks pocketd to make: its members always, at most one lead, and its identity; from a template,
/// the members the owner left out by key.
#[derive(Serialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewGroup {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub omit: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Bot ids; left out only for a group made from a template.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead_bot_id: Option<String>,
    pub github_identity: String,
    /// The owner read the own-login warning; pocketd refuses own login without it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ack_own_login: bool,
}

/// The fields of a group a `group.update` changes; a field left `None` stays. An empty lead id clears the lead.
#[derive(Serialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GroupPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub members: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead_bot_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub github_identity: Option<String>,
}

/// Everything bots.v2 keeps on this Mac's pocketd, each list as last sent whole.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Roster {
    pub bots: Vec<BotInfo>,
    pub groups: Vec<GroupInfo>,
    pub drafts: Vec<Draft>,
    pub templates: Vec<TemplateInfo>,
    /// Each bot's skills as its last `bot.skills` said, by bot id.
    pub skills: HashMap<String, Vec<Skill>>,
    /// The bot files read or written, by bot id and path.
    pub files: HashMap<(String, String), BotFile>,
}

impl Roster {
    pub fn bot(&self, id: &str) -> Option<&BotInfo> {
        self.bots.iter().find(|b| b.id == id)
    }

    pub fn group(&self, id: &str) -> Option<&GroupInfo> {
        self.groups.iter().find(|g| g.id == id)
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Frame {
    id: String,
    bots: Vec<BotInfo>,
    groups: Vec<GroupInfo>,
    drafts: Vec<WireDraft>,
    templates: Vec<TemplateInfo>,
    bot_id: String,
    skills: Vec<Skill>,
    path: String,
    content: String,
    revision: String,
    code: String,
    message: String,
    detail: Value,
}

/// The event a bots.v2 frame of type `kind` makes, or none when it is no bots.v2 frame.
pub(crate) fn decode(kind: &str, raw: &str) -> Option<Event> {
    if !matches!(kind, "bot.list" | "group.list" | "draft.list" | "template.list" | "bot.skills" | "bot.file" | "ack" | "error") {
        return None;
    }
    let f: Frame = serde_json::from_str(raw).ok()?;
    match kind {
        "bot.list" => Some(Event::BotList(f.bots)),
        "group.list" => Some(Event::GroupList(f.groups)),
        "draft.list" => Some(Event::DraftList(f.drafts.into_iter().map(Draft::from).collect())),
        "template.list" => Some(Event::TemplateList(f.templates)),
        "bot.skills" => Some(Event::BotSkills { bot: f.bot_id, skills: f.skills }),
        "bot.file" => Some(Event::BotFile { request: f.id, file: BotFile { bot_id: f.bot_id, path: f.path, content: f.content, revision: f.revision } }),
        "ack" if f.id.starts_with(BOT) => Some(Event::BotDone(f.id)),
        "error" if f.id.starts_with(BOT) || CODES.contains(&f.code.as_str()) => {
            Some(Event::BotError(BotError { request: f.id, code: f.code, message: f.message, detail: f.detail }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Event, Summary};

    fn decoded(raw: &str) -> Option<Event> {
        let kind = serde_json::from_str::<serde_json::Value>(raw).unwrap()["type"].as_str().unwrap().to_string();
        decode(&kind, raw)
    }

    #[test]
    fn a_bot_list_becomes_the_bots_with_what_a_bot_left_out_empty() {
        let Some(Event::BotList(bots)) = decoded(golden_text!("server/bot_list.json")) else { panic!("no bots") };
        assert_eq!(bots.len(), 2);
        assert_eq!((bots[0].id.as_str(), bots[0].name.as_str(), bots[0].terminal_id.as_str(), bots[0].paused), ("bot-1", "Tech Lead", "t1", true));
        assert_eq!((bots[1].project.as_str(), bots[1].access.as_str(), bots[1].avatar.as_str()), ("", "ask", ""));
        let Some(Event::BotList(bots)) = decoded(
            r#"{"type":"bot.list","bots":[{"id":"bot-3","name":"SEO watcher","access":"ask","avatar":"🔎","firstRun":true,"connectors":["linear"],"createdAt":3}]}"#,
        ) else {
            panic!("no bots")
        };
        assert_eq!((bots[0].avatar.as_str(), bots[0].first_run, bots[0].connectors.as_slice()), ("🔎", true, ["linear".to_string()].as_slice()));
    }

    #[test]
    fn a_group_list_keeps_each_groups_members_in_order_and_its_lead() {
        let Some(Event::GroupList(groups)) = decoded(golden_text!("server/group_list.json")) else { panic!("no groups") };
        assert_eq!(groups[0].members, ["bot-1", "bot-2"]);
        assert_eq!(groups[0].lead_bot_id, "bot-1");
        assert_eq!((groups[1].lead_bot_id.as_str(), groups[1].github_identity.as_str()), ("", "owner"));
    }

    #[test]
    fn drafts_templates_skills_and_a_file_each_decode_to_their_event() {
        let Some(Event::DraftList(drafts)) = decoded(
            r#"{"type":"draft.list","drafts":[{"id":"drf_1","kind":"group","proposerBotId":"bot-1","status":"accepted","why":"a launch needs three","group":{"name":"Launch crew","members":[]},"result":{"botIds":["bot-7"],"groupId":"grp-2"},"createdAt":1,"expiresAt":2}]}"#,
        ) else {
            panic!("no drafts")
        };
        assert_eq!((drafts[0].bot_id.as_str(), drafts[0].kind.as_str(), drafts[0].body["name"].as_str()), ("bot-1", "group", Some("Launch crew")));
        assert_eq!(
            (drafts[0].why.as_str(), drafts[0].result.bot_ids.as_slice(), drafts[0].result.group_id.as_str()),
            ("a launch needs three", ["bot-7".to_string()].as_slice(), "grp-2")
        );
        let Some(Event::TemplateList(templates)) = decoded(
            r#"{"type":"template.list","templates":[{"id":"software-house","name":"Software house","source":"builtin","lead":"pm","githubIdentity":"app","members":[{"key":"pm","name":"PM","skills":["triage"]}],"connectors":["linear"],"automations":2}]}"#,
        ) else {
            panic!("no templates")
        };
        assert_eq!((templates[0].source.as_str(), templates[0].members[0].name.as_str()), ("builtin", "PM"));
        assert_eq!(
            (templates[0].members[0].skills.as_slice(), templates[0].connectors.len(), templates[0].automations),
            (["triage".to_string()].as_slice(), 1, 2)
        );
        let Some(Event::BotSkills { bot, skills }) =
            decoded(r#"{"type":"bot.skills","botId":"bot-1","skills":[{"name":"deploy","sha":"ab","approved":true}]}"#)
        else {
            panic!("no skills")
        };
        assert_eq!((bot.as_str(), skills[0].approved), ("bot-1", true));
        let Some(Event::BotFile { request, file }) =
            decoded(r##"{"type":"bot.file","id":"botreq-3","botId":"bot-1","path":"SOUL.md","content":"# Soul","revision":"r2"}"##)
        else {
            panic!("no file")
        };
        assert_eq!((request.as_str(), file.path.as_str(), file.revision.as_str()), ("botreq-3", "SOUL.md", "r2"));
    }

    #[test]
    fn only_replies_to_a_bot_request_or_with_a_bot_code_are_taken() {
        assert!(matches!(decoded(r#"{"type":"ack","id":"botreq-1"}"#), Some(Event::BotDone(id)) if id == "botreq-1"));
        let Some(Event::BotError(e)) = decoded(r#"{"type":"error","id":"botreq-2","code":"stale_file","message":"changed","detail":"r3"}"#) else {
            panic!("no error")
        };
        assert_eq!((e.request.as_str(), e.code.as_str(), e.detail.as_str()), ("botreq-2", STALE_FILE, Some("r3")));
        assert!(matches!(decoded(r#"{"type":"error","id":"x-1","code":"unknown_bot","message":"no"}"#), Some(Event::BotError(_))));
        assert!(decoded(r#"{"type":"ack","id":"board-1"}"#).is_none());
        assert!(decoded(r#"{"type":"error","id":"teamreq-1","message":"no"}"#).is_none());
        assert!(decoded(r#"{"type":"agent.list","agents":[]}"#).is_none());
    }

    #[test]
    fn a_session_names_the_bot_it_runs_for_by_id() {
        let run: Summary = serde_json::from_str(r#"{"id":"a1","bot":{"role":"pm","name":"PM","team":"team-a","botId":"bot-1"}}"#).unwrap();
        assert_eq!(run.bot.map(|b| b.bot_id), Some("bot-1".to_string()));
        let older: Summary = serde_json::from_str(r#"{"id":"a2","bot":{"role":"pm","name":"PM"}}"#).unwrap();
        assert_eq!(older.bot.map(|b| b.bot_id), Some(String::new()));
    }

    #[test]
    fn an_automation_names_the_bot_it_runs_as_and_none_from_an_older_pocketd() {
        let base = r#""id":"au1","name":"Weekly SEO report","prompt":"report","provider":"claude","folder":"/w","schedule":{"kind":"webhook"},"enabled":true"#;
        let own: crate::automations::Automation = serde_json::from_str(&format!(r#"{{{base},"botId":"bot-1"}}"#)).unwrap();
        assert_eq!(own.bot_id, "bot-1");
        let older: crate::automations::Automation = serde_json::from_str(&format!("{{{base}}}")).unwrap();
        assert_eq!(older.bot_id, "");
    }

    #[test]
    fn the_roster_finds_a_bot_and_a_group_by_id() {
        let roster = Roster {
            bots: vec![BotInfo { id: "bot-1".into(), name: "Scout".into(), ..Default::default() }],
            groups: vec![GroupInfo { id: "grp-1".into(), lead_bot_id: "bot-1".into(), ..Default::default() }],
            ..Default::default()
        };
        assert_eq!(roster.bot("bot-1").map(|b| b.name.as_str()), Some("Scout"));
        assert!(roster.bot("bot-2").is_none());
        assert_eq!(roster.group("grp-1").map(|g| g.lead_bot_id.as_str()), Some("bot-1"));
    }
}
