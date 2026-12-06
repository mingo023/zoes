//! What the Add connector sheet holds, as plain values: the checks pocketd makes (task 34's CheckConnector), made
//! first so the sheet can say what is wrong, and the request it sends.

use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// How pocketd starts the server: a command on this computer, or a URL it calls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Transport {
    #[default]
    Command,
    Url,
}

/// One Environment (command) or Headers (URL) row. A secret row's value goes to the secret store, never the config.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct VarRow {
    pub key: String,
    pub value: String,
    pub secret: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ConnectorDraft {
    pub name: String,
    pub transport: Transport,
    /// The command line, or the URL.
    pub target: String,
    pub rows: Vec<VarRow>,
}

/// `bot.connector.set`'s name, config and secrets.
#[derive(Debug, PartialEq)]
pub(crate) struct ConnectorRequest {
    pub name: String,
    pub config: Value,
    pub secrets: BTreeMap<String, String>,
}

/// pocketd's own servers, which no connector may replace.
const RESERVED: [&str; 2] = ["anywhere", "anywhere-direct"];
const MARKER: &str = "{{secret:";

fn name_ok(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn secret_key_ok(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

impl Transport {
    /// The rows' heading: what the server gets them as.
    pub(crate) fn rows_label(self) -> &'static str {
        match self {
            Transport::Command => "Environment",
            Transport::Url => "Headers",
        }
    }
}

impl ConnectorDraft {
    /// The rows that say something; a row left wholly empty is dropped.
    fn filled(&self) -> impl Iterator<Item = &VarRow> {
        self.rows.iter().filter(|r| !(r.key.trim().is_empty() && r.value.is_empty()))
    }

    /// What stops the sheet from sending, in the order the owner fills it; None when it may send. `taken` are the
    /// bot's connector names now.
    pub(crate) fn problem(&self, taken: &[String]) -> Option<String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Some("Give the connector a name.".into());
        }
        if !name_ok(name) {
            return Some("A name uses letters, digits, - and _.".into());
        }
        if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(name)) {
            return Some(format!("{name} is the app's own connector."));
        }
        if taken.iter().any(|t| t.eq_ignore_ascii_case(name)) {
            return Some(format!("This bot already has {name}."));
        }
        let target = self.target.trim();
        if target.is_empty() {
            return Some(match self.transport {
                Transport::Command => "Type the command that starts the server.".into(),
                Transport::Url => "Type the server's URL.".into(),
            });
        }
        let leak = target.contains(MARKER) || self.filled().any(|r| !r.secret && r.value.contains(MARKER));
        if leak {
            return Some("Put a secret in a Secret row, not in the command, the URL or a plain value.".into());
        }
        if self.transport == Transport::Url && !(target.starts_with("https://") || target.starts_with("http://")) {
            return Some("The URL starts with https:// or http://.".into());
        }
        let mut seen: Vec<&str> = Vec::new();
        for r in self.filled() {
            let key = r.key.trim();
            if key.is_empty() {
                return Some("Each row needs a name.".into());
            }
            if seen.contains(&key) {
                return Some(format!("{key} is set twice."));
            }
            seen.push(key);
            if r.secret && !secret_key_ok(key) {
                return Some("A secret's name uses letters, digits, ., - and _.".into());
            }
            if r.secret && r.value.is_empty() {
                return Some(format!("Type the value of {key}."));
            }
        }
        None
    }

    /// The request to send, or the problem that stops it.
    pub(crate) fn request(&self, taken: &[String]) -> Result<ConnectorRequest, String> {
        if let Some(p) = self.problem(taken) {
            return Err(p);
        }
        let mut vars = Map::new();
        let mut secrets = BTreeMap::new();
        for r in self.filled() {
            let key = r.key.trim().to_string();
            if r.secret {
                vars.insert(key.clone(), json!(format!("{MARKER}{key}}}}}")));
                secrets.insert(key, r.value.clone());
            } else {
                vars.insert(key, json!(r.value));
            }
        }
        let target = self.target.trim();
        let mut config = match self.transport {
            Transport::Command => {
                let mut words = target.split_whitespace();
                let mut c = json!({"command": words.next().unwrap_or_default()});
                let args: Vec<&str> = words.collect();
                if !args.is_empty() {
                    c["args"] = json!(args);
                }
                c
            }
            Transport::Url => json!({"type": "http", "url": target}),
        };
        if !vars.is_empty() {
            let field = if self.transport == Transport::Command { "env" } else { "headers" };
            config[field] = Value::Object(vars);
        }
        Ok(ConnectorRequest { name: self.name.trim().to_string(), config, secrets })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(key: &str, value: &str, secret: bool) -> VarRow {
        VarRow { key: key.into(), value: value.into(), secret }
    }

    #[test]
    fn a_command_connector_keeps_its_secret_out_of_the_config() {
        let d = ConnectorDraft {
            name: "search-console".into(),
            transport: Transport::Command,
            target: "npx -y search-console-mcp".into(),
            rows: vec![row("GSC_KEY", "k-123", true), row("REGION", "eu", false), row("", "", false)],
        };
        let r = d.request(&[]).unwrap();
        assert_eq!(r.name, "search-console");
        assert_eq!(r.config, json!({"command": "npx", "args": ["-y", "search-console-mcp"], "env": {"GSC_KEY": "{{secret:GSC_KEY}}", "REGION": "eu"}}));
        assert_eq!(r.secrets.get("GSC_KEY").map(String::as_str), Some("k-123"));
        assert_eq!(r.secrets.len(), 1);
    }

    #[test]
    fn a_url_connector_sends_its_headers_with_a_secret_one_as_a_marker() {
        let d = ConnectorDraft {
            name: "linear".into(),
            transport: Transport::Url,
            target: "https://mcp.linear.app/mcp".into(),
            rows: vec![row("Authorization", "Bearer lin_123", true)],
        };
        let r = d.request(&[]).unwrap();
        assert_eq!(r.config, json!({"type": "http", "url": "https://mcp.linear.app/mcp", "headers": {"Authorization": "{{secret:Authorization}}"}}));
        assert_eq!(r.secrets.get("Authorization").map(String::as_str), Some("Bearer lin_123"));
        let bare = ConnectorDraft { name: "docs".into(), transport: Transport::Url, target: "https://docs.example.com/mcp".into(), rows: vec![] };
        assert_eq!(bare.request(&[]).unwrap().config, json!({"type": "http", "url": "https://docs.example.com/mcp"}));
    }

    #[test]
    fn names_pocketd_refuses_are_refused_before_sending() {
        let named = |name: &str| ConnectorDraft { name: name.into(), target: "npx".into(), ..Default::default() };
        assert_eq!(named("").problem(&[]).as_deref(), Some("Give the connector a name."));
        assert_eq!(named("my server").problem(&[]).as_deref(), Some("A name uses letters, digits, - and _."));
        assert_eq!(named("Anywhere").problem(&[]).as_deref(), Some("Anywhere is the app's own connector."));
        assert_eq!(named("anywhere-direct").problem(&[]).as_deref(), Some("anywhere-direct is the app's own connector."));
        assert_eq!(named("linear").problem(&["linear".into()]).as_deref(), Some("This bot already has linear."));
        assert_eq!(named("linear").problem(&[]), None);
    }

    #[test]
    fn a_secret_never_goes_where_ps_or_a_log_shows_it() {
        let d = |transport, target: &str, rows| ConnectorDraft { name: "x".into(), transport, target: target.into(), rows };
        let leak = Some("Put a secret in a Secret row, not in the command, the URL or a plain value.");
        assert_eq!(d(Transport::Command, "npx --token={{secret:T}}", vec![]).problem(&[]).as_deref(), leak);
        assert_eq!(d(Transport::Url, "https://a/?k={{secret:T}}", vec![]).problem(&[]).as_deref(), leak);
        assert_eq!(d(Transport::Command, "npx", vec![row("A", "{{secret:T}}", false)]).problem(&[]).as_deref(), leak);
        assert_eq!(d(Transport::Url, "file:///etc/passwd", vec![]).problem(&[]).as_deref(), Some("The URL starts with https:// or http://."));
        assert_eq!(d(Transport::Command, " ", vec![]).problem(&[]).as_deref(), Some("Type the command that starts the server."));
    }

    #[test]
    fn every_row_is_named_once_and_every_secret_has_a_value() {
        let d = |rows| ConnectorDraft { name: "x".into(), target: "npx".into(), rows, ..Default::default() };
        assert_eq!(d(vec![row("", "v", false)]).problem(&[]).as_deref(), Some("Each row needs a name."));
        assert_eq!(d(vec![row("A", "1", false), row("A", "2", false)]).problem(&[]).as_deref(), Some("A is set twice."));
        assert_eq!(d(vec![row("KEY", "", true)]).problem(&[]).as_deref(), Some("Type the value of KEY."));
        assert_eq!(d(vec![row("A B", "v", true)]).problem(&[]).as_deref(), Some("A secret's name uses letters, digits, ., - and _."));
    }
}
