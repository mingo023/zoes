//! The connector verbs: a bot's MCP servers, added with their secrets and removed. Each returns its request id.

use crate::Outbox;
use serde_json::{Value, json};
use std::collections::BTreeMap;

impl Outbox {
    /// `config` holds `{{secret:KEY}}` where a secret goes; `secrets` are those values by KEY, sent only when some are
    /// given (pocketd keeps a KEY left out as it was).
    pub fn bot_connector_set(&self, bot_id: &str, name: &str, config: &Value, secrets: &BTreeMap<String, String>) -> String {
        let mut m = json!({"botId": bot_id, "name": name, "config": config});
        if !secrets.is_empty() {
            m["secrets"] = json!(secrets);
        }
        self.bot_verb("bot.connector.set", m)
    }

    /// pocketd deletes the connector's secrets with it.
    pub fn bot_connector_delete(&self, bot_id: &str, name: &str) -> String {
        self.bot_verb("bot.connector.delete", json!({"botId": bot_id, "name": name}))
    }
}

#[cfg(test)]
mod tests {
    use crate::Outbox;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::sync::mpsc::channel;

    #[test]
    fn the_connector_verbs_send_their_config_and_only_the_secrets_given() {
        let (tx, rx) = channel();
        let o = Outbox(tx);
        let secrets = BTreeMap::from([("TOKEN".to_string(), "lin_123".to_string())]);
        let config = json!({"type": "http", "url": "https://mcp.linear.app/mcp", "headers": {"Authorization": "{{secret:TOKEN}}"}});
        let id = o.bot_connector_set("bot_a", "linear", &config, &secrets);
        let mut m = rx.try_iter().next().unwrap();
        assert_eq!(m["id"], json!(id));
        m.as_object_mut().unwrap().remove("id");
        assert_eq!(m, json!({"type": "bot.connector.set", "botId": "bot_a", "name": "linear", "config": config, "secrets": {"TOKEN": "lin_123"}}));
        o.bot_connector_set("bot_a", "files", &json!({"command": "npx"}), &BTreeMap::new());
        assert!(rx.try_iter().next().unwrap().get("secrets").is_none());
        let id = o.bot_connector_delete("bot_a", "linear");
        let m = rx.try_iter().next().unwrap();
        assert_eq!(m, json!({"type": "bot.connector.delete", "id": id, "botId": "bot_a", "name": "linear"}));
    }
}
