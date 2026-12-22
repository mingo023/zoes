use crate::desktop::Desktop;
use crate::desktop::chrome::Confirm;
use crate::status::{Status, is_child};
use crate::terminals::sessions::Session;
use agents::Summary;
use gpui_kit::*;

const KEPT: &str = "This is the only session here, so it can't be closed. Start another one first.";

/// What would be cut off by closing a terminal.
#[derive(Clone, Debug, PartialEq)]
pub enum Busy {
    Agent { title: String },
    Shell { command: String },
}

/// An agent is busy only while Working; any other terminal is busy while a command runs in its foreground.
pub fn busy(summary: Option<&Summary>, session: Option<&Session>) -> Option<Busy> {
    match summary.and_then(|a| Some((a, Status::of(a)?))) {
        Some((a, status)) => (status == Status::Working).then(|| Busy::Agent { title: if a.title.is_empty() { a.provider.clone() } else { a.title.clone() } }),
        None => session.and_then(Session::busy).map(|command| Busy::Shell { command: command.to_string() }),
    }
}

/// The one terminal all of `sessions` run in. A delegated session doesn't count, as it closes with its parent.
fn only_terminal<'a>(sessions: impl Iterator<Item = &'a Summary>) -> Option<&'a str> {
    let mut terminals = sessions.filter(|a| !is_child(a)).map(|a| a.terminal_id.as_str());
    let first = terminals.next()?;
    terminals.all(|t| t == first).then_some(first)
}

impl Desktop {
    /// The terminal of `tree`'s only session, which the user can't close, as it can't be reopened.
    /// `None` where the tree can't be deleted, or that session could never go.
    pub(crate) fn kept_terminal(&self, tree: &str, cx: &App) -> Option<String> {
        if !self.removable(tree) {
            return None;
        }
        let sessions = &self.terminals.read(cx).sessions;
        let here = |a: &&Summary| sessions.get(&a.terminal_id).is_some_and(|s| self.place_of(&s.info, cx).as_deref() == Some(tree));
        only_terminal(self.agents.list.iter().filter(here)).map(str::to_string)
    }

    pub(crate) fn is_kept(&self, id: &str, cx: &App) -> bool {
        let tree = self.terminals.read(cx).sessions.get(id).and_then(|s| self.place_of(&s.info, cx));
        tree.and_then(|t| self.kept_terminal(&t, cx)).is_some_and(|kept| kept == id)
    }

    /// Whether the user can't close terminal `id`, telling them why when it runs its tree's only session.
    pub(crate) fn refuses_close(&self, id: &str, cx: &mut Context<Self>) -> bool {
        if !self.terminals.read(cx).may_close(id, self.agents.observe_only()) {
            return true;
        }
        let kept = self.is_kept(id, cx);
        if kept {
            self.fail(KEPT, cx);
        }
        kept
    }

    /// Asks before closing terminals when one of them is busy, unless the user turned that off; returns whether it asked, so the caller closes them itself otherwise.
    pub(crate) fn ask_close(&mut self, ids: Vec<String>, cx: &mut Context<Self>) -> bool {
        if !self.store.terminal.confirm_close {
            return false;
        }
        let Some((id, busy)) = ids.iter().find_map(|id| Some((id, busy(self.summary(id), self.terminals.read(cx).sessions.get(id))?))) else { return false };
        let worktree = self.terminals.read(cx).sessions.get(id).and_then(|s| self.place_of(&s.info, cx)).map(|t| self.place_name(&t)).unwrap_or_default();
        self.ask(Confirm::CloseTerminals { ids, busy, worktree }, cx);
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Busy, busy, only_terminal};
    use crate::terminals::sessions::Session;
    use agents::Summary;
    use daemon::Info;

    fn agent(status: &str, attached: bool) -> Summary {
        Summary { title: "Fix login".into(), provider: "claude".into(), status: status.into(), attached, ..Default::default() }
    }

    fn shell(foreground: &str) -> Session {
        Session { info: Info { foreground: foreground.into(), ..Default::default() }, term: None, exit: None }
    }

    #[test]
    fn an_agent_is_busy_only_while_working() {
        let s = shell("claude");
        assert_eq!(busy(Some(&agent("working", true)), Some(&s)), Some(Busy::Agent { title: "Fix login".into() }));
        assert_eq!(busy(Some(&agent("idle", true)), Some(&s)), None);
        assert_eq!(busy(Some(&agent("needsYou", true)), Some(&s)), None);
    }

    #[test]
    fn a_shell_is_busy_while_a_command_runs() {
        assert_eq!(busy(None, Some(&shell("npm test"))), Some(Busy::Shell { command: "npm test".into() }));
        assert_eq!(busy(None, Some(&shell(""))), None);
        assert_eq!(busy(Some(&agent("working", false)), Some(&shell("claude"))), Some(Busy::Shell { command: "claude".into() }));
    }

    #[test]
    fn an_untitled_agent_goes_by_its_provider() {
        let a = agent("working", true);
        let untitled = Summary { title: String::new(), ..a };
        assert_eq!(busy(Some(&untitled), None), Some(Busy::Agent { title: "claude".into() }));
    }

    fn in_terminal(id: &str) -> Summary {
        Summary { terminal_id: id.into(), ..Default::default() }
    }

    fn delegated(id: &str) -> Summary {
        Summary { relationship: "subagent".into(), parent: "lead".into(), ..in_terminal(id) }
    }

    #[test]
    fn a_tree_keeps_its_session_only_while_it_has_no_other() {
        assert_eq!(only_terminal([in_terminal("a")].iter()), Some("a"));
        assert_eq!(only_terminal([in_terminal("a"), in_terminal("b")].iter()), None);
        assert_eq!(only_terminal([].iter()), None);
    }

    #[test]
    fn two_agents_in_one_terminal_close_together_so_it_is_kept() {
        assert_eq!(only_terminal([in_terminal("a"), in_terminal("a")].iter()), Some("a"));
    }

    #[test]
    fn a_delegated_session_does_not_stand_in_for_its_parent() {
        assert_eq!(only_terminal([delegated("b"), in_terminal("a")].iter()), Some("a"));
        assert_eq!(only_terminal([delegated("b")].iter()), None);
    }
}
