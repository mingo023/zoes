//! pocketd's answers to bots.v2 requests: the form that sent one takes it first; any other refusal is an error
//! toast with one plain line per code (Orca shows bot errors as toasts, orca-ux.md §10).

use crate::desktop::Desktop;
use agents::bots::{BOT_EXISTS, BotError, DRAFT_GONE, OWN_LOGIN_NOT_ACKNOWLEDGED, STALE_FILE, UNKNOWN_BOT, UNKNOWN_GROUP};
use gpui_kit::*;

/// Orca's line for a refusal that says nothing more.
pub(crate) const FALLBACK: &str = "Something went wrong. Try again.";

/// A group that is no longer listed (deleted here or on another device).
pub(crate) const GROUP_GONE: &str = "That group is gone. It was deleted, maybe on another device.";

/// The toast line for pocketd's refusal `e`.
pub(crate) fn message(e: &BotError) -> String {
    match e.code.as_str() {
        BOT_EXISTS => "A bot with that name already exists. Pick another name.".to_string(),
        UNKNOWN_BOT => "That bot is gone. It was deleted, maybe on another device.".to_string(),
        UNKNOWN_GROUP => GROUP_GONE.to_string(),
        STALE_FILE => {
            let file = e.detail.get("path").and_then(|p| p.as_str()).unwrap_or("The file");
            format!("{file} changed since you opened it. Open it again to see the new version.")
        }
        DRAFT_GONE => "That proposal is gone: it was accepted, dismissed or it expired.".to_string(),
        OWN_LOGIN_NOT_ACKNOWLEDGED => "Your own GitHub login needs its warning read and ticked first.".to_string(),
        _ if e.message.trim().is_empty() => FALLBACK.to_string(),
        _ => e.message.clone(),
    }
}

impl Desktop {
    /// pocketd answered the bots.v2 request `request`: `error` is its refusal, none for an `ack`. The form that sent
    /// it takes it first; any other refusal becomes an error toast.
    pub(crate) fn on_bot_reply(&mut self, request: &str, error: Option<&BotError>, window: &mut Window, cx: &mut Context<Self>) {
        if self.bot_form_reply(request, error, window, cx) {
            return;
        }
        if self.group_form_reply(request, error, window, cx) {
            return;
        }
        if self.connector_form_reply(request, error, window, cx) {
            return;
        }
        if self.template_save_reply(request, error, cx) {
            return;
        }
        if let Some(e) = error {
            self.fail(message(e), cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{FALLBACK, GROUP_GONE, message};
    use agents::bots::{BOT_EXISTS, BotError, DRAFT_GONE, OWN_LOGIN_NOT_ACKNOWLEDGED, STALE_FILE, UNKNOWN_BOT, UNKNOWN_GROUP};
    use serde_json::json;

    fn refused(code: &str, message: &str) -> BotError {
        BotError { request: "botreq-1".into(), code: code.into(), message: message.into(), ..Default::default() }
    }

    #[test]
    fn every_phase_one_code_reads_as_its_own_plain_line() {
        let codes = [BOT_EXISTS, UNKNOWN_BOT, UNKNOWN_GROUP, STALE_FILE, DRAFT_GONE, OWN_LOGIN_NOT_ACKNOWLEDGED];
        let lines: Vec<String> = codes.iter().map(|c| message(&refused(c, "raw text from pocketd"))).collect();
        for line in &lines {
            assert_ne!(line, "raw text from pocketd");
            assert_ne!(line, FALLBACK);
        }
        let mut unique = lines.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), codes.len());
        assert_eq!(message(&refused(UNKNOWN_GROUP, "")), GROUP_GONE);
        assert_eq!(message(&refused(BOT_EXISTS, "")), "A bot with that name already exists. Pick another name.");
    }

    #[test]
    fn a_changed_file_is_named_when_pocketd_says_which() {
        let mut e = refused(STALE_FILE, "changed");
        assert_eq!(message(&e), "The file changed since you opened it. Open it again to see the new version.");
        e.detail = json!({"path": "SOUL.md", "revision": "r3"});
        assert_eq!(message(&e), "SOUL.md changed since you opened it. Open it again to see the new version.");
    }

    #[test]
    fn any_other_refusal_shows_pocketds_words_else_the_fallback() {
        assert_eq!(message(&refused("spawn_failed", "claude exited with status 1")), "claude exited with status 1");
        assert_eq!(message(&refused("", "  ")), FALLBACK);
        assert_eq!(FALLBACK, "Something went wrong. Try again.");
    }
}
