//! The bots a pocketd keeps, from `bots.list`, and what the desktop asks of them.

use crate::automations::{Automation, Automations, Run};
use crate::bot_chat::{Chat, From, Message};
use crate::ids::{BOT, BOT_CREATE, BOT_OLDER, BOT_SEND, NEXT};
use crate::outbox::Outbox;
use crate::{Event, Item};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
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

/// One piece of a bot's work, with its own chat, session and worktree.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Thread {
    pub id: String,
    pub bot_id: String,
    /// The session that runs it; empty until that has started.
    pub agent_id: String,
    /// Why it never started.
    pub error: String,
    /// Empty for the session's own.
    pub title: String,
    pub done: bool,
    /// Unix ms.
    pub created_at: i64,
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
    pub threads: Vec<Thread>,
    /// What was said, by the bot whose main chat or the thread it was said in.
    chats: HashMap<String, Chat>,
    /// What the agent did before a message, by the message.
    steps: HashMap<String, Vec<Item>>,
    /// What each chat's agent does now, by the chat: its latest thought, or the tool it runs.
    doing: HashMap<String, Item>,
    /// The bots' automations; the other automations are the Automations page's.
    pub automations: Arc<Automations>,
}

/// Every pocketd's bots, this Mac's under "" and a host's under its id.
#[derive(Default)]
pub struct Bots(BTreeMap<String, Hold>);

impl Bots {
    pub(crate) fn apply(&mut self, source: &str, event: BotEvent) {
        let hold = self.0.entry(source.into()).or_default();
        match event {
            BotEvent::List { bots, threads } => {
                hold.chats.retain(|id, _| bots.iter().any(|b| b.id == *id) || threads.iter().any(|t| t.id == *id));
                (hold.list, hold.threads) = (Some(bots), threads);
            }
            BotEvent::Chat { chat, messages, older, earlier } => {
                if let Some(c) = hold.chats.get_mut(&chat) {
                    if earlier { c.before(messages, older) } else { c.newest(messages, older) }
                }
            }
            BotEvent::Said { bot, message } => {
                if !message.thread_id.is_empty()
                    && let Some(c) = hold.chats.get_mut(&message.thread_id)
                {
                    c.put((*message).clone());
                }
                if (message.thread_id.is_empty() || message.main)
                    && let Some(c) = hold.chats.get_mut(&bot)
                {
                    c.put(*message);
                }
            }
            BotEvent::Doing { chat, item } => match item {
                Some(item) => _ = hold.doing.insert(chat, *item),
                None => _ = hold.doing.remove(&chat),
            },
            BotEvent::Unsent { message, reason } => {
                for c in hold.chats.values_mut() {
                    if let Some(m) = c.messages.iter().find(|m| m.id == message).cloned() {
                        c.put(Message { unsent: true, error: reason.clone(), ..m });
                    }
                }
            }
            BotEvent::Steps { message, items } => _ = hold.steps.insert(message, items),
            BotEvent::Created { .. } | BotEvent::CreateFailed { .. } | BotEvent::Failed(_) | BotEvent::Memory { .. } | BotEvent::MemoryChanged(_) => {}
        }
    }

    /// `source`'s link opened again, and may have missed what was said meanwhile.
    pub(crate) fn relinked(&mut self, source: &str) {
        let Some(hold) = self.0.get_mut(source) else { return };
        // Its pocketd says again what each does.
        hold.doing.clear();
        for c in hold.chats.values_mut() {
            (c.asked, c.asked_older) = (false, false);
        }
    }

    fn hold_of(&mut self, chat: &str) -> Option<&mut Hold> {
        self.0.values_mut().find(|h| h.list.iter().flatten().any(|b| b.id == chat) || h.threads.iter().any(|t| t.id == chat))
    }

    /// The main chat of the bot `id`, or the thread `id`, once it was asked for.
    pub fn chat(&self, id: &str) -> Option<&Chat> {
        self.0.values().find_map(|h| h.chats.get(id))
    }

    /// Whether the newest page of `chat` is still to be asked for, which counts as asking.
    pub fn wants_page(&mut self, chat: &str) -> bool {
        let Some(hold) = self.hold_of(chat) else { return false };
        !std::mem::replace(&mut hold.chats.entry(chat.into()).or_default().asked, true)
    }

    /// The message to ask for the page before, unless there is none or it is on its way; asking counts.
    pub fn wants_older(&mut self, chat: &str) -> Option<i64> {
        let c = self.hold_of(chat)?.chats.get_mut(chat)?;
        let before = c.messages.first().map(|m| m.seq).filter(|_| c.older && c.loaded && !c.asked_older)?;
        c.asked_older = true;
        Some(before)
    }

    /// Shows what the user wrote in `chat` until its pocketd says it has it.
    pub fn sending(&mut self, chat: &str, thread: &str, id: &str, text: &str, now: i64) {
        let Some(hold) = self.hold_of(chat) else { return };
        let c = hold.chats.entry(chat.into()).or_default();
        let seq = c.messages.iter().find(|m| m.id == id).map_or(i64::MAX, |m| m.seq);
        c.put(Message { id: id.into(), seq, thread_id: thread.into(), from: From::User, text: text.into(), at: now, ..Message::default() });
    }

    /// What the agent of `chat` does now, when that has a name.
    pub fn doing(&self, chat: &str) -> Option<&Item> {
        self.0.values().find_map(|h| h.doing.get(chat))
    }

    /// What the agent did before `message`, once asked for.
    pub fn steps(&self, message: &str) -> Option<&[Item]> {
        self.0.values().find_map(|h| h.steps.get(message)).map(Vec::as_slice)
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

    /// `bot`'s threads, oldest first.
    pub fn threads<'a>(&'a self, bot: &'a str) -> impl Iterator<Item = &'a Thread> {
        self.0.values().flat_map(|h| &h.threads).filter(move |t| t.bot_id == bot)
    }

    pub fn thread(&self, id: &str) -> Option<&Thread> {
        self.0.values().flat_map(|h| &h.threads).find(|t| t.id == id)
    }

    /// The thread the session `agent` runs.
    pub fn thread_of(&self, agent: &str) -> Option<&Thread> {
        self.0.values().flat_map(|h| &h.threads).find(|t| !agent.is_empty() && t.agent_id == agent)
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
    List {
        bots: Vec<Bot>,
        threads: Vec<Thread>,
    },
    /// A page of the bot's main chat or the thread that `chat` names; the one before what is held when `earlier`.
    Chat {
        chat: String,
        messages: Vec<Message>,
        older: bool,
        earlier: bool,
    },
    /// A message added or changed.
    Said {
        bot: String,
        message: Box<Message>,
    },
    /// What the agent of the main chat or the thread that `chat` names does now.
    Doing {
        chat: String,
        item: Option<Box<Item>>,
    },
    /// The user's `message` that its pocketd refused.
    Unsent {
        message: String,
        reason: String,
    },
    Steps {
        message: String,
        items: Vec<Item>,
    },
    Created {
        bot: String,
        agent: String,
    },
    CreateFailed {
        bot: String,
        reason: String,
    },
    Failed(String),
    Memory {
        bot: String,
        memory: Memory,
    },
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
    /// Asks for a page of the thread, or of the main chat for "": the newest one, or the one before `before`.
    #[serde(rename = "bots.chat.get")]
    Chat {
        #[serde(skip_serializing_if = "String::is_empty")]
        thread_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        before: Option<i64>,
    },
    /// Writes to the bot. Sent again with the same `message_id`, it is said once.
    #[serde(rename = "bots.send")]
    Send {
        #[serde(skip_serializing_if = "String::is_empty")]
        thread_id: String,
        message_id: String,
        text: String,
    },
    /// Stops the turn of the thread, or of the main chat for "".
    #[serde(rename = "bots.stop")]
    Stop {
        #[serde(skip_serializing_if = "String::is_empty")]
        thread_id: String,
    },
    #[serde(rename = "bots.steps.get")]
    Steps { message_id: String },
    #[serde(rename = "bots.thread.rename")]
    ThreadRename { thread_id: String, title: String },
    #[serde(rename = "bots.thread.done")]
    ThreadDone { thread_id: String, done: bool },
    #[serde(rename = "bots.thread.delete")]
    ThreadDelete { thread_id: String },
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Frame {
    id: String,
    bot_id: String,
    agent_id: String,
    bots: Vec<Bot>,
    threads: Vec<Thread>,
    thread_id: String,
    messages: Vec<Message>,
    older: bool,
    message_id: String,
    items: Vec<Item>,
    item: Option<Box<Item>>,
    soul: String,
    lines: Vec<MemoryLine>,
    /// An error's words, or what was said.
    message: Value,
}

pub(super) fn decode(kind: &str, raw: &str) -> Option<Event> {
    if !kind.starts_with("bots.") && kind != "error" {
        return None;
    }
    let f: Frame = serde_json::from_str(raw).ok()?;
    let reason = || f.message.as_str().unwrap_or_default().to_string();
    let chat = if f.thread_id.is_empty() { &f.bot_id } else { &f.thread_id };
    let event = match kind {
        "bots.list" => BotEvent::List { bots: f.bots, threads: f.threads },
        "bots.chat" => BotEvent::Chat { chat: chat.clone(), messages: f.messages, older: f.older, earlier: f.id.starts_with(BOT_OLDER) },
        "bots.doing" => BotEvent::Doing { chat: chat.clone(), item: f.item },
        "bots.message" => BotEvent::Said { bot: f.bot_id, message: serde_json::from_value(f.message).ok()? },
        "bots.steps" => BotEvent::Steps { message: f.message_id, items: f.items },
        "bots.created" => BotEvent::Created { bot: f.bot_id, agent: f.agent_id },
        "bots.memory" => BotEvent::Memory { bot: f.bot_id, memory: Memory { soul: f.soul, lines: f.lines } },
        "bots.memory.changed" => BotEvent::MemoryChanged(f.bot_id),
        "error" => {
            if let Some(bot) = f.id.strip_prefix(BOT_CREATE) {
                BotEvent::CreateFailed { bot: bot.into(), reason: reason() }
            } else if let Some(message) = f.id.strip_prefix(BOT_SEND) {
                BotEvent::Unsent { message: message.into(), reason: reason() }
            } else if f.id.starts_with(BOT) {
                BotEvent::Failed(reason())
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(Event::Bot(event))
}

/// An id for a new bot or a message to one, which pocketd keeps, so one sent twice counts once.
pub fn new_id() -> String {
    crate::request_id().replace(|c: char| !c.is_ascii_alphanumeric(), "")
}

impl Outbox {
    /// Asks pocketd to do `verb` to its bot `bot`.
    pub fn bot(&self, bot: &str, verb: &Verb) {
        let id = match verb {
            Verb::Create(_) => format!("{BOT_CREATE}{bot}"),
            Verb::Send { message_id, .. } => format!("{BOT_SEND}{message_id}"),
            Verb::Chat { before: Some(_), .. } => format!("{BOT_OLDER}{}", NEXT.fetch_add(1, Ordering::Relaxed)),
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
    use std::path::Path;

    fn golden(side: &str, name: &str) -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../pocketd/internal/proto/testdata/golden");
        std::fs::read_to_string(root.join(side).join(name)).unwrap()
    }

    #[test]
    fn every_bot_message_reaches_its_decoder_through_the_links_own_frame() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../pocketd/internal/proto/testdata/golden/server");
        let names = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
        let bots: Vec<String> = names.filter(|n| n.starts_with("bots_")).collect();
        assert!(bots.len() > 5);
        bots.iter().for_each(|name| _ = event(name));
    }

    fn event(name: &str) -> BotEvent {
        let raw = golden("server", name);
        // The link reads every message as this first, and drops one that isn't.
        let frame: crate::event::Frame = serde_json::from_str(&raw).unwrap();
        match decode(&frame.kind, &raw) {
            Some(Event::Bot(ev)) => ev,
            _ => panic!("{name} didn't decode"),
        }
    }

    #[test]
    fn the_bots_a_pocketd_lists_decode_with_their_threads() {
        let BotEvent::List { bots, threads } = event("bots_list.json") else { panic!("no list") };
        assert_eq!((bots[0].name.as_str(), bots[0].agent_id.as_str(), bots[0].notify_needs), ("Scout", "a1", true));
        assert_eq!((bots[1].project.as_str(), bots[1].paused), ("", true));
        assert_eq!((threads[0].agent_id.as_str(), threads[0].done, threads[1].error.as_str()), ("a4", true, "no git here"));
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
        assert!(matches!(said("botsend-m9"), Some(Event::Bot(BotEvent::Unsent { message, .. })) if message == "m9"));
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
            ("bots_chat_get.json", Verb::Chat { thread_id: String::new(), before: None }),
            ("bots_send.json", Verb::Send { thread_id: "bt1".into(), message_id: "m1".into(), text: "on tablets too".into() }),
            ("bots_stop.json", Verb::Stop { thread_id: String::new() }),
            ("bots_steps_get.json", Verb::Steps { message_id: "a2/7".into() }),
            ("bots_thread_rename.json", Verb::ThreadRename { thread_id: "bt1".into(), title: "Uploads stall".into() }),
            ("bots_thread_done.json", Verb::ThreadDone { thread_id: "bt1".into(), done: true }),
            ("bots_thread_delete.json", Verb::ThreadDelete { thread_id: "bt1".into() }),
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
        let list = |id: &str| Event::Bot(BotEvent::List { bots: vec![Bot { id: id.into(), ..Default::default() }], threads: vec![] });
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
    fn a_threads_message_the_main_chat_shows_is_in_both_chats_and_others_in_their_own() {
        let mut a = Agents::default();
        a.apply(Event::Bot(event("bots_list.json")));
        a.apply(Event::Bot(event("bots_message_ask.json")));
        assert!(a.bots.chat("b1").is_none(), "nothing is held of a chat nobody asked for");
        assert!(a.bots.wants_page("b1") && a.bots.wants_page("bt1") && !a.bots.wants_page("b1") && !a.bots.wants_page("b9"));
        a.apply(Event::Bot(event("bots_chat.json")));
        a.apply(Event::Bot(event("bots_message_ask.json")));
        let count = |a: &Agents, id: &str| a.bots.chat(id).unwrap().messages.len();
        assert_eq!((count(&a, "b1"), count(&a, "bt1")), (8, 1));
        assert_eq!((a.bots.wants_older("b1"), a.bots.wants_older("b1")), (Some(4), None));
        let answer = a.bots.chat("bt1").unwrap().messages[0].answer.clone().unwrap();
        assert_eq!(answer.answers["Behind a flag?"], "Yes");
        a.apply(Event::Connected { scopes: vec![], caps: vec!["bots.v3".into()], version: String::new() });
        assert!(a.bots.wants_page("b1"), "a new link asks again");
    }

    #[test]
    fn what_a_chats_agent_does_shows_until_it_does_nothing_or_the_link_opens_again() {
        let mut a = Agents::default();
        a.apply(Event::Bot(event("bots_list.json")));
        a.apply(Event::Bot(event("bots_doing.json")));
        assert_eq!(a.bots.doing("bt1").unwrap().call.as_ref().unwrap().name, "Bash");
        a.apply(Event::Bot(event("bots_doing_nothing.json")));
        assert!(a.bots.doing("bt1").is_some() && a.bots.doing("b1").is_none(), "each chat has its own");
        a.apply(Event::Connected { scopes: vec![], caps: vec!["bots.v3".into()], version: String::new() });
        assert!(a.bots.doing("bt1").is_none());
    }

    #[test]
    fn what_the_user_wrote_shows_until_pocketd_has_it_or_refuses_it() {
        let mut a = Agents::default();
        a.apply(Event::Bot(event("bots_list.json")));
        a.bots.sending("bt1", "bt1", "m1", "on tablets too", 9);
        a.apply(Event::Bot(BotEvent::Unsent { message: "m1".into(), reason: "Scout is paused".into() }));
        assert!(a.bots.chat("bt1").unwrap().messages[0].unsent);
        a.bots.sending("bt1", "bt1", "m1", "on tablets too", 10);
        let m = &a.bots.chat("bt1").unwrap().messages[0];
        assert_eq!((m.unsent, m.seq), (false, i64::MAX));
        let stored = [("m1", 1), ("m2", 2)].map(|(id, seq)| Message { id: id.into(), seq, ..Default::default() });
        a.apply(Event::Bot(BotEvent::Chat { chat: "bt1".into(), messages: stored.into(), older: false, earlier: false }));
        let held: Vec<_> = a.bots.chat("bt1").unwrap().messages.iter().map(|m| (m.id.as_str(), m.seq)).collect();
        assert_eq!(held, [("m1", 1), ("m2", 2)], "pocketd's own stands for what was held");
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
