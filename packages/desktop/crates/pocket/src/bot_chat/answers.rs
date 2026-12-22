//! What the owner answered to questions and permissions here, by request id, until pocketd takes it.

use agents::Decision;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Reply {
    Answers(HashMap<String, String>),
    Decide(Decision),
    /// Allows it with this variant of the ask's own.
    Option(&'static str),
}

struct Sent {
    reply: Reply,
    failed: Option<String>,
}

#[derive(Default)]
pub(crate) struct Answers(HashMap<String, Sent>);

impl Answers {
    /// False when an answer to `request` is on its way already.
    pub(super) fn send(&mut self, request: &str, reply: Reply) -> bool {
        if self.contains(request) {
            return false;
        }
        self.0.insert(request.into(), Sent { reply, failed: None });
        true
    }

    /// Whether an answer went out and didn't fail.
    pub(crate) fn contains(&self, request: &str) -> bool {
        self.0.get(request).is_some_and(|s| s.failed.is_none())
    }

    /// False when the answer wasn't given here.
    pub(super) fn fail(&mut self, request: &str, reason: &str) -> bool {
        let Some(s) = self.0.get_mut(request) else { return false };
        let why = if reason == agents::UNSENT { "The connection was lost." } else { reason };
        s.failed = Some(why.into());
        true
    }

    /// Why the last answer failed, with what it was.
    pub(super) fn failure(&self, request: &str) -> Option<(&str, &Reply)> {
        self.0.get(request).and_then(|s| Some((s.failed.as_deref()?, &s.reply)))
    }

    /// The owner changed the answer, so the failed one is no longer theirs to send again.
    pub(super) fn edited(&mut self, request: &str) {
        self.0.retain(|id, s| id != request || s.failed.is_none());
    }

    /// A new connection lists what is still asked; what failed with the old one is still to be said.
    pub(crate) fn reconnected(&mut self) {
        self.0.retain(|_, s| s.failed.is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::{Answers, Reply};
    use agents::Decision;
    use std::collections::HashMap;

    fn boots() -> Reply {
        Reply::Answers(HashMap::from([("Which orders?".to_string(), "Boots only".to_string())]))
    }

    #[test]
    fn a_refused_answer_is_kept_to_send_again_once() {
        let mut a = Answers::default();
        assert!(a.send("q1", boots()) && a.contains("q1"));
        assert!(!a.send("q1", boots()), "a second press sends nothing");
        assert!(a.fail("q1", "The disk is full.") && !a.contains("q1"));
        assert_eq!(a.failure("q1"), Some(("The disk is full.", &boots())));
        assert!(a.send("q1", boots()) && a.failure("q1").is_none());
        assert!(!a.send("q1", boots()), "nor does a second Retry");
        assert!(!a.fail("elsewhere", "No."), "answered in a session's own chat");
    }

    #[test]
    fn an_answer_lost_with_the_connection_still_says_so_after_it_is_back() {
        let mut a = Answers::default();
        a.send("lost", Reply::Decide(Decision::Allow));
        a.send("taken", boots());
        a.fail("lost", agents::UNSENT);
        a.reconnected();
        assert_eq!(a.failure("lost"), Some(("The connection was lost.", &Reply::Decide(Decision::Allow))));
        assert!(!a.contains("taken"));
    }

    #[test]
    fn changing_the_answer_takes_the_failure_away_but_not_one_on_its_way() {
        let mut a = Answers::default();
        a.send("q1", boots());
        a.edited("q1");
        assert!(a.contains("q1"));
        a.fail("q1", "No.");
        a.edited("q1");
        assert!(a.failure("q1").is_none() && !a.contains("q1"));
    }
}
