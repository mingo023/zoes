use crate::status::Status;
use agents::Summary;
use agents::bots::BotError;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    Waiting,
    Busy,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Progress {
    pub create: Step,
    pub start: Step,
    pub first: Step,
    pub failure: Option<String>,
}

/// What the screen is worked out from: the bot's first-run flag, its Home session, and a refused `bot.open`.
pub(crate) struct Facts<'a> {
    pub first_run: bool,
    pub session: Option<&'a Summary>,
    pub open_error: Option<&'a str>,
}

pub(crate) fn progress(f: &Facts) -> Progress {
    let at = |start, first, failure: Option<String>| Progress { create: Step::Done, start, first, failure };
    if let Some(e) = f.open_error {
        return at(Step::Failed, Step::Waiting, Some(e.to_string()));
    }
    let Some(s) = f.session else { return at(Step::Busy, Step::Waiting, None) };
    if !s.error.is_empty() || (s.failed && s.status == "done") {
        let why = if s.error.is_empty() { "It stopped before its first message.".to_string() } else { s.error.clone() };
        return at(Step::Done, Step::Failed, Some(why));
    }
    match Status::of(s) {
        None => at(Step::Busy, Step::Waiting, None),
        Some(Status::Working | Status::Idle) => at(Step::Done, Step::Busy, None),
        Some(Status::Done | Status::NeedsYou | Status::Failed) => at(Step::Done, Step::Done, None),
    }
}

/// The screen shows while the bot is in its first run and its first turn has not ended.
pub(crate) fn shows(f: &Facts) -> bool {
    f.first_run && progress(f).first != Step::Done
}

pub(crate) fn labels(agent: &str) -> [String; 3] {
    ["Create bot".into(), format!("Start {agent}"), "First message".into()]
}

/// The first chat screens' own state: `bot.open` retries in flight, refusals per bot, and which Details are open.
#[derive(Default)]
pub(crate) struct FirstChats {
    retries: HashMap<String, String>,
    refused: HashMap<String, String>,
    pub(crate) details: HashSet<String>,
}

impl FirstChats {
    /// A retry went out as request `request` for `bot`; its last refusal is cleared.
    pub(crate) fn sent(&mut self, request: String, bot: &str) {
        self.refused.remove(bot);
        self.details.remove(bot);
        self.retries.insert(request, bot.to_string());
    }

    /// Takes the reply to one of the retries; false when it answers something else.
    pub(crate) fn answered(&mut self, request: &str, error: Option<&BotError>) -> bool {
        let Some(bot) = self.retries.remove(request) else { return false };
        if let Some(e) = error {
            self.refused.insert(bot, e.message.clone());
        }
        true
    }

    pub(crate) fn open_error(&self, bot: &str) -> Option<&str> {
        self.refused.get(bot).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::{Facts, FirstChats, Step, labels, progress, shows};
    use agents::Summary;
    use agents::bots::BotError;

    fn session(status: &str) -> Summary {
        Summary { terminal_id: "scout-home".into(), provider: "claude".into(), status: status.into(), attached: true, ..Default::default() }
    }

    fn facts(session: Option<&Summary>) -> Facts<'_> {
        Facts { first_run: true, session, open_error: None }
    }

    #[test]
    fn a_bot_still_opening_has_been_created_and_is_starting() {
        let p = progress(&facts(None));
        assert_eq!((p.create, p.start, p.first), (Step::Done, Step::Busy, Step::Waiting));
        assert!(shows(&facts(None)));
    }

    #[test]
    fn a_session_not_yet_attached_is_still_starting() {
        let s = Summary { attached: false, ..session("working") };
        assert_eq!(progress(&facts(Some(&s))).start, Step::Busy);
    }

    #[test]
    fn a_working_first_turn_has_started_and_is_writing_its_first_message() {
        let s = session("working");
        let p = progress(&facts(Some(&s)));
        assert_eq!((p.start, p.first), (Step::Done, Step::Busy));
        assert!(shows(&facts(Some(&s))));
    }

    #[test]
    fn the_screen_gives_way_once_the_first_turn_ends_or_asks_the_owner() {
        for status in ["done", "needsYou"] {
            let s = session(status);
            assert_eq!(progress(&facts(Some(&s))).first, Step::Done, "{status}");
            assert!(!shows(&facts(Some(&s))), "{status}");
        }
    }

    #[test]
    fn a_session_that_failed_says_why_and_keeps_the_screen() {
        let s = Summary { failed: true, error: "claude exited with status 1".into(), ..session("done") };
        let p = progress(&facts(Some(&s)));
        assert_eq!((p.start, p.first), (Step::Done, Step::Failed));
        assert_eq!(p.failure.as_deref(), Some("claude exited with status 1"));
        assert!(shows(&facts(Some(&s))));

        let quiet = Summary { failed: true, ..session("done") };
        assert_eq!(progress(&facts(Some(&quiet))).failure.as_deref(), Some("It stopped before its first message."));
    }

    #[test]
    fn a_refused_open_fails_the_start() {
        let f = Facts { first_run: true, session: None, open_error: Some("unknown_bot") };
        let p = progress(&f);
        assert_eq!((p.start, p.first), (Step::Failed, Step::Waiting));
        assert_eq!(p.failure.as_deref(), Some("unknown_bot"));
    }

    #[test]
    fn a_bot_past_its_first_run_never_shows_the_screen() {
        let f = Facts { first_run: false, session: None, open_error: None };
        assert!(!shows(&f));
    }

    #[test]
    fn the_steps_name_the_agent() {
        assert_eq!(labels("Claude Code"), ["Create bot".to_string(), "Start Claude Code".into(), "First message".into()]);
    }

    #[test]
    fn a_retry_is_answered_once_and_a_refusal_becomes_the_bots_failure() {
        let mut c = FirstChats::default();
        c.sent("bot-7".into(), "bot_nova");
        assert!(!c.answered("bot-8", None));
        let refused = BotError { request: "bot-7".into(), code: "unknown_bot".into(), message: "no such bot".into(), ..Default::default() };
        assert!(c.answered("bot-7", Some(&refused)));
        assert_eq!(c.open_error("bot_nova"), Some("no such bot"));
        assert!(!c.answered("bot-7", Some(&refused)));
        c.sent("bot-9".into(), "bot_nova");
        assert_eq!(c.open_error("bot_nova"), None);
    }
}
