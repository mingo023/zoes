//! The bots.v2 verbs: making, changing, opening and deleting bots, their files and skills, and the drafts bots
//! proposed. Each returns the request id pocketd's reply carries.

use super::Outbox;
use crate::bots::{BotPatch, FactChange, NewBot};
use crate::ids::bot_request_id;
use serde_json::{Value, json};

impl Outbox {
    /// Sends `m` of type `kind` under a new bot request id, which it returns.
    fn bot_verb(&self, kind: &str, mut m: Value) -> String {
        let id = bot_request_id();
        m["type"] = json!(kind);
        m["id"] = json!(id);
        self.send(m);
        id
    }

    pub fn bot_create(&self, new: &NewBot) -> String {
        self.bot_verb("bot.create", json!(new))
    }

    pub fn bot_update(&self, bot_id: &str, patch: &BotPatch) -> String {
        self.bot_verb("bot.update", json!({"botId": bot_id, "patch": patch}))
    }

    /// pocketd moves the bot's folder to the Trash; its chats stay as ordinary sessions.
    pub fn bot_delete(&self, bot_id: &str) -> String {
        self.bot_verb("bot.delete", json!({"botId": bot_id}))
    }

    /// Starts the bot's home chat if it has none running.
    pub fn bot_open(&self, bot_id: &str) -> String {
        self.bot_verb("bot.open", json!({"botId": bot_id}))
    }

    pub fn bot_file_read(&self, bot_id: &str, path: &str) -> String {
        self.bot_verb("bot.file.read", json!({"botId": bot_id, "path": path}))
    }

    /// Writes the file only if it is still at `base_revision`; else pocketd refuses with `stale_file`.
    pub fn bot_file_write(&self, bot_id: &str, path: &str, content: &str, base_revision: &str) -> String {
        self.bot_verb("bot.file.write", json!({"botId": bot_id, "path": path, "content": content, "baseRevision": base_revision}))
    }

    pub fn bot_skill_approve(&self, bot_id: &str, name: &str, sha: &str) -> String {
        self.bot_verb("bot.skill.approve", json!({"botId": bot_id, "name": name, "sha": sha}))
    }

    pub fn bot_skill_reject(&self, bot_id: &str, name: &str) -> String {
        self.bot_verb("bot.skill.reject", json!({"botId": bot_id, "name": name}))
    }

    /// Accepts the draft, with the owner's `edits` (a whole `{bot}` or `{skill}` body) when given; null or
    /// `{}` accepts it as it stands.
    pub fn draft_accept(&self, draft_id: &str, edits: Value) -> String {
        let mut m = json!({"draftId": draft_id});
        if edits.as_object().is_some_and(|e| !e.is_empty()) {
            m["edits"] = edits;
        }
        self.bot_verb("draft.accept", m)
    }

    pub fn draft_dismiss(&self, draft_id: &str) -> String {
        self.bot_verb("draft.dismiss", json!({"draftId": draft_id}))
    }

    /// Asks for the bot's memory; pocketd sends it again on each change.
    pub fn bot_memory(&self, bot_id: &str) -> String {
        self.bot_verb("bot.memory", json!({"botId": bot_id}))
    }

    pub fn bot_memory_set(&self, bot_id: &str, fact_id: &str, change: &FactChange) -> String {
        let mut m = json!({"botId": bot_id, "factId": fact_id});
        match change {
            FactChange::Keep => m["state"] = json!("kept"),
            FactChange::Archive => m["state"] = json!("archived"),
            FactChange::Text(text) => m["text"] = json!(text),
            FactChange::Forget => m["forget"] = json!(true),
        }
        self.bot_verb("bot.memory.set", m)
    }

    pub fn bot_memory_undo(&self, bot_id: &str, entry_id: &str) -> String {
        self.bot_verb("bot.memory.undo", json!({"botId": bot_id, "entryId": entry_id}))
    }

    /// Asks for the bot's activity; pocketd sends it again on each change.
    pub fn bot_activity(&self, bot_id: &str) -> String {
        self.bot_verb("bot.activity", json!({"botId": bot_id}))
    }

    /// Hands a To do or Queued ticket to the bot: it reads the ticket in its home chat, adds what it knows and starts it.
    pub fn bot_ticket_hand(&self, bot_id: &str, ticket_id: &str) -> String {
        self.bot_verb("bot.ticket.hand", json!({"botId": bot_id, "ticketId": ticket_id}))
    }
}

#[cfg(test)]
mod tests {
    use crate::Outbox;
    use crate::bots::{BotPatch, FactChange, NewBot};
    use serde_json::{Value, json};
    use std::sync::mpsc::channel;

    /// What `send` sent, and the id it returned, which must be the frame's.
    fn sent(send: impl FnOnce(&Outbox) -> String) -> Value {
        let (tx, rx) = channel();
        let id = send(&Outbox(tx));
        let mut sent = rx.try_iter().next().unwrap();
        assert_eq!(sent["id"], json!(id));
        assert!(id.starts_with("botreq-"));
        sent.as_object_mut().unwrap().remove("id");
        sent
    }

    #[test]
    fn a_bot_create_sends_only_what_the_owner_gave() {
        let new = NewBot { name: "SEO watcher".into(), job: Some("Watch our rankings".into()), ..Default::default() };
        assert_eq!(sent(|o| o.bot_create(&new)), json!({"type": "bot.create", "name": "SEO watcher", "job": "Watch our rankings"}));
        let full = NewBot {
            name: "Dev".into(),
            host_id: Some("devbox".into()),
            project: Some("/w/app".into()),
            template: Some("software-house".into()),
            job: None,
            avatar: Some("🛠".into()),
            github_identity: Some("owner".into()),
            ack_own_login: true,
            automation_id: Some("auto-1".into()),
        };
        assert_eq!(
            sent(|o| o.bot_create(&full)),
            json!({"type": "bot.create", "name": "Dev", "hostId": "devbox", "project": "/w/app", "template": "software-house", "avatar": "🛠", "githubIdentity": "owner", "ackOwnLogin": true, "automationId": "auto-1"})
        );
    }

    #[test]
    fn a_bot_update_patches_only_the_fields_set() {
        let patch = BotPatch { paused: Some(true), ..Default::default() };
        assert_eq!(sent(|o| o.bot_update("bot-1", &patch)), json!({"type": "bot.update", "botId": "bot-1", "patch": {"paused": true}}));
    }

    #[test]
    fn the_bot_verbs_name_the_bot() {
        assert_eq!(sent(|o| o.bot_delete("bot-1")), json!({"type": "bot.delete", "botId": "bot-1"}));
        assert_eq!(sent(|o| o.bot_open("bot-1")), json!({"type": "bot.open", "botId": "bot-1"}));
        assert_eq!(sent(|o| o.bot_file_read("bot-1", "SOUL.md")), json!({"type": "bot.file.read", "botId": "bot-1", "path": "SOUL.md"}));
        assert_eq!(
            sent(|o| o.bot_file_write("bot-1", "SOUL.md", "# Soul", "r2")),
            json!({"type": "bot.file.write", "botId": "bot-1", "path": "SOUL.md", "content": "# Soul", "baseRevision": "r2"})
        );
        assert_eq!(
            sent(|o| o.bot_skill_approve("bot-1", "deploy", "ab12")),
            json!({"type": "bot.skill.approve", "botId": "bot-1", "name": "deploy", "sha": "ab12"})
        );
        assert_eq!(sent(|o| o.bot_skill_reject("bot-1", "deploy")), json!({"type": "bot.skill.reject", "botId": "bot-1", "name": "deploy"}));
    }

    #[test]
    fn the_draft_verbs_name_the_draft() {
        assert_eq!(
            sent(|o| o.draft_accept("drf_1", json!({"skill": {"name": "seo", "body": "# SEO"}}))),
            json!({"type": "draft.accept", "draftId": "drf_1", "edits": {"skill": {"name": "seo", "body": "# SEO"}}})
        );
        assert_eq!(sent(|o| o.draft_accept("drf_1", Value::Null)), json!({"type": "draft.accept", "draftId": "drf_1"}));
        assert_eq!(sent(|o| o.draft_accept("drf_1", json!({}))), json!({"type": "draft.accept", "draftId": "drf_1"}));
        assert_eq!(sent(|o| o.draft_dismiss("drf_1")), json!({"type": "draft.dismiss", "draftId": "drf_1"}));
    }

    #[test]
    fn a_memory_change_carries_exactly_one_of_state_text_or_forget() {
        assert_eq!(sent(|o| o.bot_memory("bot-1")), json!({"type": "bot.memory", "botId": "bot-1"}));
        let set = |c: FactChange| sent(move |o| o.bot_memory_set("bot-1", "mem-1", &c));
        assert_eq!(set(FactChange::Keep), json!({"type": "bot.memory.set", "botId": "bot-1", "factId": "mem-1", "state": "kept"}));
        assert_eq!(set(FactChange::Archive)["state"], json!("archived"));
        assert_eq!(set(FactChange::Text("Ask first".into()))["text"], json!("Ask first"));
        assert_eq!(set(FactChange::Forget), json!({"type": "bot.memory.set", "botId": "bot-1", "factId": "mem-1", "forget": true}));
        assert_eq!(sent(|o| o.bot_memory_undo("bot-1", "mch-2")), json!({"type": "bot.memory.undo", "botId": "bot-1", "entryId": "mch-2"}));
    }

    #[test]
    fn asking_for_a_bots_activity_names_the_bot() {
        assert_eq!(sent(|o| o.bot_activity("bot-1")), json!({"type": "bot.activity", "botId": "bot-1"}));
    }

    #[test]
    fn handing_a_ticket_names_the_bot_and_the_ticket_like_the_golden() {
        let golden: Value = serde_json::from_str(include_str!("../../../../../pocketd/internal/proto/testdata/golden/client/bot_ticket_hand.json")).unwrap();
        let mut frame = sent(|o| o.bot_ticket_hand("bot-1", "tk-7"));
        frame["id"] = golden["id"].clone();
        assert_eq!(frame, golden);
    }
}
