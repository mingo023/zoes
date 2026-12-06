//! The bots.v2 verbs: making, changing, opening and deleting bots and groups, their files and skills, the drafts bots
//! proposed and the group templates. Each returns the request id pocketd's reply carries.

mod connectors;

use super::Outbox;
use crate::bots::{BotPatch, GroupPatch, NewBot, NewGroup};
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

    /// `bot_update` once the owner read the own-login warning and chose their own login.
    pub fn bot_update_own_login(&self, bot_id: &str, patch: &BotPatch) -> String {
        self.bot_verb("bot.update", json!({"botId": bot_id, "patch": patch, "ackOwnLogin": true}))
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

    pub fn group_create(&self, new: &NewGroup) -> String {
        self.bot_verb("group.create", json!(new))
    }

    /// `ack_own_login` once the owner read the own-login warning; pocketd refuses own login without it.
    pub fn group_update(&self, group_id: &str, patch: &GroupPatch, ack_own_login: bool) -> String {
        let mut m = json!({"groupId": group_id, "patch": patch});
        if ack_own_login {
            m["ackOwnLogin"] = json!(true);
        }
        self.bot_verb("group.update", m)
    }

    pub fn group_delete(&self, group_id: &str) -> String {
        self.bot_verb("group.delete", json!({"groupId": group_id}))
    }

    /// Opens the group lead's home chat.
    pub fn group_open(&self, group_id: &str) -> String {
        self.bot_verb("group.open", json!({"groupId": group_id}))
    }

    /// Accepts the draft, with the owner's `edits` (a whole `{bot}`, `{group}` or `{skill}` body) when given; null or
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

    pub fn template_list(&self) -> String {
        self.bot_verb("template.list", json!({}))
    }

    pub fn template_save(&self, group_id: &str, name: &str) -> String {
        self.bot_verb("template.save", json!({"groupId": group_id, "name": name}))
    }

    pub fn template_delete(&self, template_id: &str) -> String {
        self.bot_verb("template.delete", json!({"templateId": template_id}))
    }
}

#[cfg(test)]
mod tests {
    use crate::Outbox;
    use crate::bots::{BotPatch, GroupPatch, NewBot, NewGroup};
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
        };
        assert_eq!(
            sent(|o| o.bot_create(&full)),
            json!({"type": "bot.create", "name": "Dev", "hostId": "devbox", "project": "/w/app", "template": "software-house", "avatar": "🛠", "githubIdentity": "owner", "ackOwnLogin": true})
        );
    }

    #[test]
    fn a_bot_update_patches_only_the_fields_set() {
        let patch = BotPatch { paused: Some(true), ..Default::default() };
        assert_eq!(sent(|o| o.bot_update("bot-1", &patch)), json!({"type": "bot.update", "botId": "bot-1", "patch": {"paused": true}}));
        let own = BotPatch { github_identity: Some("owner".into()), ..Default::default() };
        assert_eq!(
            sent(|o| o.bot_update_own_login("bot-1", &own)),
            json!({"type": "bot.update", "botId": "bot-1", "patch": {"githubIdentity": "owner"}, "ackOwnLogin": true})
        );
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
    fn a_group_create_always_names_its_identity_and_sends_members_and_own_login_only_when_given() {
        let new = NewGroup { name: "Launch crew".into(), members: vec!["bot-1".into(), "bot-2".into()], github_identity: "app".into(), ..Default::default() };
        assert_eq!(
            sent(|o| o.group_create(&new)),
            json!({"type": "group.create", "name": "Launch crew", "members": ["bot-1", "bot-2"], "githubIdentity": "app"})
        );
        let own = NewGroup {
            name: "Crew".into(),
            template: Some("software-house".into()),
            omit: vec!["designer".into()],
            project: Some("/w/app".into()),
            lead_bot_id: Some("bot-1".into()),
            github_identity: "owner".into(),
            ack_own_login: true,
            ..Default::default()
        };
        assert_eq!(
            sent(|o| o.group_create(&own)),
            json!({"type": "group.create", "name": "Crew", "template": "software-house", "omit": ["designer"], "project": "/w/app", "leadBotId": "bot-1", "githubIdentity": "owner", "ackOwnLogin": true})
        );
    }

    #[test]
    fn the_group_draft_and_template_verbs_name_what_they_act_on() {
        let patch = GroupPatch { lead_bot_id: Some("bot-2".into()), ..Default::default() };
        assert_eq!(sent(|o| o.group_update("grp-1", &patch, false)), json!({"type": "group.update", "groupId": "grp-1", "patch": {"leadBotId": "bot-2"}}));
        let own = GroupPatch { github_identity: Some("owner".into()), ..Default::default() };
        assert_eq!(
            sent(|o| o.group_update("grp-1", &own, true)),
            json!({"type": "group.update", "groupId": "grp-1", "patch": {"githubIdentity": "owner"}, "ackOwnLogin": true})
        );
        assert_eq!(sent(|o| o.group_delete("grp-1")), json!({"type": "group.delete", "groupId": "grp-1"}));
        assert_eq!(sent(|o| o.group_open("grp-1")), json!({"type": "group.open", "groupId": "grp-1"}));
        assert_eq!(
            sent(|o| o.draft_accept("drf_1", json!({"skill": {"name": "seo", "body": "# SEO"}}))),
            json!({"type": "draft.accept", "draftId": "drf_1", "edits": {"skill": {"name": "seo", "body": "# SEO"}}})
        );
        assert_eq!(sent(|o| o.draft_accept("drf_1", Value::Null)), json!({"type": "draft.accept", "draftId": "drf_1"}));
        assert_eq!(sent(|o| o.draft_accept("drf_1", json!({}))), json!({"type": "draft.accept", "draftId": "drf_1"}));
        assert_eq!(sent(|o| o.draft_dismiss("drf_1")), json!({"type": "draft.dismiss", "draftId": "drf_1"}));
        assert_eq!(sent(|o| o.template_list()), json!({"type": "template.list"}));
        assert_eq!(sent(|o| o.template_save("grp-1", "My crew")), json!({"type": "template.save", "groupId": "grp-1", "name": "My crew"}));
        assert_eq!(sent(|o| o.template_delete("tpl-1")), json!({"type": "template.delete", "templateId": "tpl-1"}));
    }

    #[test]
    fn a_group_rename_sends_only_its_new_name() {
        let patch = GroupPatch { name: Some("Launch crew".into()), ..Default::default() };
        assert_eq!(sent(|o| o.group_update("grp-1", &patch, false)), json!({"type": "group.update", "groupId": "grp-1", "patch": {"name": "Launch crew"}}));
    }
}
