use crate::bots::soul::settings::{Choice, Harness};

/// What a bot may be set to: the computers and the harnesses.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Choices {
    pub(crate) computers: Vec<Choice>,
    pub(crate) harnesses: Vec<Harness>,
    pub(crate) remote: std::collections::HashMap<String, Vec<Harness>>,
}

impl Choices {
    pub(crate) fn available(&self, computer: &str) -> &[Harness] {
        if computer.is_empty() {
            return &self.harnesses;
        }
        if !self.computers.iter().any(|c| c.computer.id == computer && c.state == Some("Online")) {
            return &[];
        }
        self.remote.get(computer).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn default_harness(&self) -> Option<String> {
        self.harnesses.iter().filter(|h| h.pickable()).min_by_key(|h| h.id != "claude").map(|h| h.id.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefer_installed_claude_then_any_installed_bot_harness() {
        let h = |id, installed| Harness { id, runs_bots: true, installed, ..Default::default() };
        let of = |harnesses| Choices { harnesses, ..Default::default() };
        assert_eq!(of(vec![h("claude", false), h("codex", true)]).default_harness().as_deref(), Some("codex"));
        assert_eq!(of(vec![h("claude", true), h("codex", true)]).default_harness().as_deref(), Some("claude"));
        assert_eq!(of(vec![h("codex", true), h("claude", false), h("pi", true)]).default_harness().as_deref(), Some("codex"));
        assert_eq!(of(vec![h("claude", false)]).default_harness(), None);
    }

    #[test]
    fn an_unreachable_host_never_uses_local_or_stale_permissions() {
        use crate::bots::soul::settings::Computer;
        let local = Harness { id: "claude", installed: true, runs_bots: true, ..Default::default() };
        let remote = Harness { ask_only: true, ..local.clone() };
        let mut choices = Choices {
            computers: vec![Choice { computer: Computer { id: "remote".into(), name: "Build".into() }, state: Some("Asleep") }],
            remote: [("remote".into(), vec![remote])].into(),
            harnesses: vec![local],
        };
        assert!(choices.available("remote").is_empty());
        choices.computers[0].state = Some("Online");
        assert!(choices.available("remote")[0].ask_only);
        assert!(!choices.available("")[0].ask_only);
    }
}
