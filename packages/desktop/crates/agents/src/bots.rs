//! The bots a pocketd keeps, from `bots.list`, and what the desktop asks of them.

use crate::Event;
use crate::automations::{Automation, Automations, Run};
use crate::ids::{BOT, BOT_CREATE, NEXT};
use crate::outbox::Outbox;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// A teammate with one lasting main chat.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Bot {
    pub id: String,
    pub name: String,
    /// The path of the project it works on; empty for none.
    pub project: String,
    pub provider: String,
    pub model: String,
    pub effort: String,
    pub access: String,
    /// Its main chat; empty until that has started.
    pub agent_id: String,
    /// It takes no message and skips its automations.
    pub paused: bool,
    pub notify_needs: bool,
    pub notify_done: bool,
}

/// One thing a bot remembers.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct MemoryLine {
    pub id: String,
    pub text: String,
    /// Who wrote it, `user` or `bot`; empty when the file was edited by hand.
    pub by: String,
    /// The session it was written in.
    pub agent_id: String,
    /// Unix ms; 0 when it isn't known.
    pub at: i64,
}

/// A bot's soul and what it remembers, as last asked for.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Memory {
    pub soul: String,
    pub lines: Vec<MemoryLine>,
}

/// One pocketd's bots.
#[derive(Default)]
pub struct Hold {
    /// `None` until its first list.
    pub list: Option<Vec<Bot>>,
    /// The threads marked done, by agent id.
    pub done: Vec<String>,
    /// The bots' automations; the other automations are the Automations page's.
    pub automations: Arc<Automations>,
}

/// Every pocketd's bots, this Mac's under "" and a host's under its id.
#[derive(Default)]
pub struct Bots(BTreeMap<String, Hold>);

impl Bots {
    pub(crate) fn apply(&mut self, source: &str, event: BotEvent) {
        if let BotEvent::List { bots, done } = event {
            let hold = self.0.entry(source.into()).or_default();
            (hold.list, hold.done) = (Some(bots), done);
        }
    }

    pub(crate) fn automate(&mut self, source: &str, automations: Vec<Automation>, runs: Vec<Run>) {
        let mut snapshot = Automations::default();
        snapshot.apply(automations, runs);
        self.0.entry(source.into()).or_default().automations = Arc::new(snapshot);
    }

    pub(crate) fn drop_from(&mut self, source: &str) {
        self.0.remove(source);
    }

    pub(crate) fn any(&self) -> bool {
        self.0.values().any(|h| h.list.is_some())
    }

    /// Whether `source`'s pocketd has listed its bots.
    pub fn listed(&self, source: &str) -> bool {
        self.0.get(source).is_some_and(|h| h.list.is_some())
    }

    pub fn iter(&self) -> impl Iterator<Item = &Bot> {
        self.0.values().flat_map(|h| h.list.iter().flatten())
    }

    pub fn get(&self, id: &str) -> Option<&Bot> {
        self.iter().find(|b| b.id == id)
    }

    /// Whether the thread `agent` was marked done.
    pub fn done(&self, agent: &str) -> bool {
        self.0.values().any(|h| h.done.iter().any(|d| d == agent))
    }

    pub fn automations<'a>(&'a self, bot: &'a str) -> impl Iterator<Item = &'a Automation> {
        self.0.values().flat_map(|h| &h.automations.items).filter(move |a| a.bot_id == bot)
    }

    /// The runs of `automation`, newest first.
    pub fn runs<'a>(&'a self, automation: &'a str) -> impl Iterator<Item = &'a Run> {
        self.0.values().flat_map(move |h| h.automations.runs_of(automation))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum BotEvent {
    List { bots: Vec<Bot>, done: Vec<String> },
    Created { bot: String, agent: String },
    CreateFailed { bot: String, reason: String },
    Failed(String),
    Memory { bot: String, memory: Memory },
    MemoryChanged(String),
}

#[derive(Serialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewBot {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub purpose: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub project: String,
    pub provider: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub effort: String,
    pub access: String,
}

/// What `bots.update` changes; `None` leaves a field as it is.
#[derive(Serialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Edit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify_needs: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify_done: Option<bool>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all_fields = "camelCase")]
pub enum Verb {
    #[serde(rename = "bots.create")]
    Create(NewBot),
    #[serde(rename = "bots.update")]
    Update(Edit),
    #[serde(rename = "bots.pause")]
    Pause { paused: bool },
    #[serde(rename = "bots.delete")]
    Delete {},
    #[serde(rename = "bots.memory.get")]
    Memory {},
    #[serde(rename = "bots.soul.set")]
    Soul { text: String },
    /// Adds a line; with `line_id` replaces that one, or forgets it when `text` is empty.
    #[serde(rename = "bots.memory.set")]
    Remember {
        #[serde(skip_serializing_if = "String::is_empty")]
        line_id: String,
        text: String,
    },
    #[serde(rename = "bots.memory.undo")]
    Undo { line_id: String },
    #[serde(rename = "bots.thread.done")]
    ThreadDone { agent_id: String, done: bool },
    #[serde(rename = "bots.thread.delete")]
    ThreadDelete { agent_id: String },
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Frame {
    id: String,
    bot_id: String,
    agent_id: String,
    bots: Vec<Bot>,
    done: Vec<String>,
    soul: String,
    lines: Vec<MemoryLine>,
    message: String,
}

pub(super) fn decode(kind: &str, raw: &str) -> Option<Event> {
    if !kind.starts_with("bots.") && kind != "error" {
        return None;
    }
    let f: Frame = serde_json::from_str(raw).ok()?;
    let event = match kind {
        "bots.list" => BotEvent::List { bots: f.bots, done: f.done },
        "bots.created" => BotEvent::Created { bot: f.bot_id, agent: f.agent_id },
        "bots.memory" => BotEvent::Memory { bot: f.bot_id, memory: Memory { soul: f.soul, lines: f.lines } },
        "bots.memory.changed" => BotEvent::MemoryChanged(f.bot_id),
        "error" => match f.id.strip_prefix(BOT_CREATE) {
            Some(bot) => BotEvent::CreateFailed { bot: bot.into(), reason: f.message },
            None if f.id.starts_with(BOT) => BotEvent::Failed(f.message),
            None => return None,
        },
        _ => return None,
    };
    Some(Event::Bot(event))
}

/// An id for a new bot, which pocketd keeps, so a create sent twice makes one.
pub fn new_id() -> String {
    crate::request_id().replace(|c: char| !c.is_ascii_alphanumeric(), "")
}

impl Outbox {
    /// Asks pocketd to do `verb` to its bot `bot`.
    pub fn bot(&self, bot: &str, verb: &Verb) {
        let id = match verb {
            Verb::Create(_) => format!("{BOT_CREATE}{bot}"),
            _ => format!("{BOT}{}", NEXT.fetch_add(1, Ordering::Relaxed)),
        };
        let mut m = json!(verb);
        (m["id"], m["botId"]) = (id.into(), bot.into());
        let _ = self.0.send(m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Agents;
    use serde_json::Value;
    use std::path::Path;

    fn golden(side: &str, name: &str) -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../pocketd/internal/proto/testdata/golden");
        std::fs::read_to_string(root.join(side).join(name)).unwrap()
    }

    fn event(name: &str) -> BotEvent {
        let raw = golden("server", name);
        let kind = serde_json::from_str::<Value>(&raw).unwrap()["type"].as_str().unwrap().to_string();
        match decode(&kind, &raw) {
            Some(Event::Bot(ev)) => ev,
            _ => panic!("{name} didn't decode"),
        }
    }

    #[test]
    fn the_bots_a_pocketd_lists_decode_with_the_threads_it_marked_done() {
        let BotEvent::List { bots, done } = event("bots_list.json") else { panic!("no list") };
        assert_eq!((bots[0].name.as_str(), bots[0].agent_id.as_str(), bots[0].notify_needs), ("Scout", "a1", true));
        assert_eq!((bots[1].project.as_str(), bots[1].paused, done), ("", true, vec!["a4".to_string()]));
        assert_eq!(event("bots_created.json"), BotEvent::Created { bot: "b1".into(), agent: "a1".into() });
        let BotEvent::Memory { memory, .. } = event("bots_memory.json") else { panic!("no memory") };
        assert_eq!((memory.lines.len(), memory.lines[2].by.as_str()), (3, ""));
        assert_eq!(event("bots_memory_changed.json"), BotEvent::MemoryChanged("b1".into()));
    }

    #[test]
    fn a_refused_create_names_its_bot_and_other_errors_are_left_to_their_senders() {
        let said = |id: &str| decode("error", &json!({"type": "error", "id": id, "message": "No"}).to_string());
        assert!(matches!(said("botcreate-b9"), Some(Event::Bot(BotEvent::CreateFailed { bot, .. })) if bot == "b9"));
        assert!(matches!(said("bot-4"), Some(Event::Bot(BotEvent::Failed(m))) if m == "No"));
        assert!(said("board-4").is_none());
    }

    #[test]
    fn every_verb_goes_out_as_pocketd_reads_it() {
        let (tx, rx) = std::sync::mpsc::channel();
        let outbox = Outbox::from(tx);
        let edit = Edit {
            name: Some("Scout 2".into()),
            project: Some(String::new()),
            provider: Some("codex".into()),
            model: Some(String::new()),
            effort: Some("high".into()),
            access: Some("ask".into()),
            notify_needs: Some(false),
            notify_done: Some(true),
        };
        let new = NewBot {
            name: "Scout".into(),
            purpose: "Take bug reports and fix them".into(),
            project: "/Users/me/dev/pocket".into(),
            provider: "claude".into(),
            model: "opus".into(),
            effort: "medium".into(),
            access: "auto".into(),
        };
        let verbs = [
            ("bots_create.json", Verb::Create(new)),
            ("bots_update.json", Verb::Update(edit)),
            ("bots_pause.json", Verb::Pause { paused: true }),
            ("bots_delete.json", Verb::Delete {}),
            ("bots_memory_get.json", Verb::Memory {}),
            ("bots_soul_set.json", Verb::Soul { text: "# Scout\n\nTake bug reports.".into() }),
            ("bots_memory_set.json", Verb::Remember { line_id: "4f1c".into(), text: "Branch from main".into() }),
            ("bots_memory_undo.json", Verb::Undo { line_id: "4f1c".into() }),
            ("bots_thread_done.json", Verb::ThreadDone { agent_id: "a2".into(), done: true }),
            ("bots_thread_delete.json", Verb::ThreadDelete { agent_id: "a2".into() }),
        ];
        for (name, verb) in verbs {
            outbox.bot("b1", &verb);
            let mut sent = rx.try_recv().unwrap();
            let mut want: Value = serde_json::from_str(&golden("client", name)).unwrap();
            (sent["id"], want["id"]) = (Value::Null, Value::Null);
            assert_eq!(sent, want, "{name}");
        }
    }

    #[test]
    fn each_pocketd_keeps_its_own_bots_through_a_reconnect_but_not_one_to_a_pocketd_without_them() {
        let mut a = Agents::default();
        let list = |id: &str| Event::Bot(BotEvent::List { bots: vec![Bot { id: id.into(), ..Default::default() }], done: vec![] });
        a.apply(list("b1"));
        a.apply_from(Some("devbox"), list("devbox/b2"));
        assert_eq!(a.bots.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["b1", "devbox/b2"]);
        let connected = |caps: Vec<String>| Event::Connected { scopes: vec![], caps, version: String::new() };
        a.apply(connected(vec!["bots.v3".into()]));
        assert_eq!(a.bots.iter().count(), 2);
        a.apply(connected(vec![]));
        assert_eq!(a.bots.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["devbox/b2"]);
    }

    #[test]
    fn a_bots_automations_stay_off_the_automations_page() {
        let auto = |id: &str, bot: &str| -> Automation {
            let raw = json!({"id": id, "name": id, "prompt": "p", "provider": "claude", "folder": "", "botId": bot, "schedule": {"kind": "interval", "everyMin": 5}, "enabled": true});
            serde_json::from_value(raw).unwrap()
        };
        let mut a = Agents::default();
        a.apply(Event::Automations { automations: vec![auto("mine", ""), auto("bots", "b1")], runs: vec![] });
        assert_eq!(a.automations.items.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["mine"]);
        assert_eq!(a.bots.automations("b1").map(|a| a.id.as_str()).collect::<Vec<_>>(), ["bots"]);
        a.apply_from(Some("devbox"), Event::Automations { automations: vec![auto("theirs", ""), auto("far", "devbox/b2")], runs: vec![] });
        assert_eq!((a.automations.items.len(), a.bots.automations("devbox/b2").count()), (1, 1));
    }
}
