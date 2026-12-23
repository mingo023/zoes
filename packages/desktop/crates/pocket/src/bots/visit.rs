//! A session shown on the Bots page in place of what it was opened from: a run's, with the way back to its task, or one a
//! bot's chat started. The Tasks page keeps its place meanwhile, so going back is only drawing it again.

use super::list::logic::home_of;
use super::tab::Tab;
use crate::bot_chat::threads::View;
use crate::desktop::Desktop;
use crate::desktop::chrome::Screen;
use agents::Summary;
use agents::bots::BotInfo;
use agents::bots::work::TaskKey;
use gpui_kit::*;

pub(crate) struct Visit {
    agent: String,
    origin: Option<Origin>,
    /// What had the keys in Sessions.
    focused: Option<String>,
}

struct Origin {
    task: TaskKey,
    /// The run's own session, where Back leaves for the task.
    agent: String,
    bot: Option<String>,
    home_shown: bool,
}

#[derive(Debug, PartialEq)]
enum Place {
    /// In the visit going on, whose way back stays.
    Deeper,
    /// In the chat of this bot, which started it.
    Under(String),
    Elsewhere,
}

/// Whether `id` is `root` or was started by it, however far down.
fn below(list: &[Summary], id: &str, root: &str) -> bool {
    let mut at = id;
    for _ in 0..=list.len() {
        if at == root {
            return true;
        }
        let Some(a) = list.iter().find(|a| a.id == at).filter(|a| crate::status::is_child(a)) else { return false };
        at = &a.parent;
    }
    false
}

fn place(list: &[Summary], bots: &[BotInfo], visited: Option<&str>, id: &str) -> Place {
    if visited.is_some_and(|root| below(list, id, root)) {
        return Place::Deeper;
    }
    let owner = crate::delegated::owner(list, id).and_then(|o| list.iter().find(|a| a.id == o));
    match owner.and_then(|o| home_of(bots, o.term())) {
        Some(bot) => Place::Under(bot.id.clone()),
        None => Place::Elsewhere,
    }
}

impl Desktop {
    /// Shows run session `agent` over task `run` is of, with the way back to it.
    pub(super) fn open_run_session(&mut self, run: &str, agent: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self.bot_screens.tasks.picked().cloned() else { return };
        if self.delegated_away(agent, cx) {
            return;
        }
        let Some(term) = self.agents.get(agent).map(|a| a.term().to_string()) else {
            return self.fail("This session is no longer open.", cx);
        };
        let focused = self.terminal.focused.clone();
        let (bot, home_shown) = (self.bot_screens.selected.clone(), self.bot_screens.home_shown);
        if let Some(home) = home_of(&self.agents.bots.bots, &term).map(|b| b.id.clone()) {
            self.bot_screens.threads.reset();
            self.return_to_bot(&home, Tab::Chat, window, cx);
        }
        self.bot_screens.tasks.opened(run);
        self.delegated_still();
        let origin = Origin { task, agent: agent.to_string(), bot, home_shown };
        self.bot_screens.visit = Some(Visit { agent: agent.to_string(), origin: Some(origin), focused });
        self.focus_visit(window, cx);
        cx.notify();
    }

    /// Shows `agent` on the Bots page if it belongs there: further down in the visit going on, or under a bot's chat.
    pub(crate) fn visit_session(&mut self, agent: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.agents.bots_v2_offered() {
            return false;
        }
        let visited = self.bot_screens.visit.as_ref().and_then(|v| v.origin.as_ref()).map(|o| o.agent.as_str());
        match place(&self.agents.list, &self.agents.bots.bots, visited, agent) {
            Place::Deeper => {
                if let Some(v) = &mut self.bot_screens.visit {
                    v.agent = agent.to_string();
                }
            }
            Place::Under(bot) => {
                self.end_visit();
                let focused = self.terminal.focused.clone();
                self.open_bots(window, cx);
                self.open_bot(&bot, window, cx);
                self.bot_screens.visit = Some(Visit { agent: agent.to_string(), origin: None, focused });
            }
            Place::Elsewhere => return false,
        }
        self.focus_visit(window, cx);
        cx.notify();
        true
    }

    fn focus_visit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((agent, term)) = self.bot_screens.visit.as_ref().and_then(|v| self.agents.get(&v.agent)).map(|a| (a.id.clone(), a.term().to_string())) else {
            return;
        };
        self.terminal.focused = Some(term.clone());
        if self.visiting().is_none() {
            // A bot's own chat has its own composer.
            cx.defer_in(window, |this, window, cx| this.bot_screens.chat.input.update(cx, |s, cx| s.focus(window, cx)));
        } else if self.chat_shown(&term) {
            self.chat_focus_input(&agent, window, cx);
        } else {
            window.focus(&self.terminal.focus, cx);
        }
    }

    pub(crate) fn end_visit(&mut self) -> Option<Visit> {
        let visit = self.bot_screens.visit.take()?;
        self.terminal.focused = visit.focused.clone();
        Some(visit)
    }

    /// Ends a visit whose page or session is gone.
    pub(crate) fn settle_visit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(visit) = &self.bot_screens.visit else { return };
        let gone = self.agents.get(&visit.agent).is_none();
        if !self.bots_listed() || gone && !self.back_to_task(window, cx) {
            self.end_visit();
        }
    }

    /// The session drawn as in Sessions, on the Bots page. A bot's Home chat is drawn as its own page draws it.
    pub(crate) fn visiting(&self) -> Option<&Summary> {
        let visit = self.bot_screens.visit.as_ref().filter(|_| self.screen == Screen::Bots)?;
        self.agents.get(&visit.agent).filter(|a| home_of(&self.agents.bots.bots, a.term()).is_none())
    }

    /// The title of the task Back leaves session `agent` for.
    pub(crate) fn visit_task(&self, agent: &str) -> Option<String> {
        let visit = self.bot_screens.visit.as_ref().filter(|v| v.agent == agent)?;
        let origin = visit.origin.as_ref().filter(|o| o.agent == agent)?;
        Some(self.agents.work.row(&origin.task).map(|r| r.title.clone()).unwrap_or_default())
    }

    /// Back to the task the session on screen was opened from; false when it wasn't opened from one.
    pub(crate) fn back_to_task(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.bot_screens.visit.as_ref().is_none_or(|v| v.origin.is_none()) {
            return false;
        }
        let Some(origin) = self.end_visit().and_then(|v| v.origin) else { return false };
        self.close_menus(cx);
        self.delegated_still();
        if self.bot_screens.tab != Tab::Tasks {
            (self.bot_screens.selected, self.bot_screens.home_shown) = (origin.bot, origin.home_shown);
            self.change_tab(Tab::Tasks, cx);
        }
        self.resume_task(origin.task, window, cx);
        cx.notify();
        true
    }

    /// Whether the session takes the place of the task, as one opened from it does unless it is a bot's own chat.
    pub(super) fn visit_over_task(&self) -> bool {
        self.bot_screens.tab == Tab::Tasks && self.visiting().is_some()
    }

    pub(super) fn visit_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let (agent, term) = self.visiting().map(|a| (a.id.clone(), a.term().to_string()))?;
        let body = if self.chat_shown(&term) {
            self.chat_view(&term, window, cx)
        } else {
            let crumb = self.delegated_crumb(&agent, window, cx).map(crate::delegated::crumb_row);
            div().flex_1().min_h_0().flex().flex_col().children(crumb).child(self.term_body(&term, true, window, cx))
        };
        Some(div().flex_1().min_w_0().min_h_0().flex().flex_col().bg(crate::panels::pane_fill()).child(body))
    }

    /// The bot's chat gives way to a session it started.
    pub(super) fn visit_under_chat(&self) -> bool {
        self.bot_screens.tab == Tab::Chat && self.bot_screens.threads.view == View::Home && self.visiting().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::{Place, place};
    use agents::Summary;
    use agents::bots::BotInfo;

    fn session(id: &str, parent: &str) -> Summary {
        let relationship = if parent.is_empty() { "" } else { "subagent" };
        Summary { id: id.into(), parent: parent.into(), relationship: relationship.into(), ..Default::default() }
    }

    fn home() -> (Summary, BotInfo) {
        (Summary { terminal_id: "t-home".into(), ..session("home", "") }, BotInfo { id: "mira".into(), terminal_id: "t-home".into(), ..Default::default() })
    }

    #[test]
    fn a_bots_worker_opens_under_that_bot_whatever_the_order_of_the_sessions() {
        let (home, mira) = home();
        let atlas = BotInfo { id: "atlas".into(), terminal_id: "t-atlas".into(), ..Default::default() };
        let other = Summary { terminal_id: "t-atlas".into(), ..session("other", "") };
        let mut list = vec![home, session("w1", "home"), session("w2", "other"), other, session("deep", "w1"), session("mine", "")];
        for _ in 0..2 {
            let at = |id: &str| place(&list, &[mira.clone(), atlas.clone()], None, id);
            assert_eq!([at("w1"), at("deep")], [Place::Under("mira".into()), Place::Under("mira".into())]);
            assert_eq!(at("w2"), Place::Under("atlas".into()));
            assert_eq!([at("home"), at("mine"), at("gone")], [Place::Elsewhere, Place::Elsewhere, Place::Elsewhere]);
            list.reverse();
        }
    }

    #[test]
    fn a_session_the_visited_one_started_stays_in_the_visit_and_another_leaves_it() {
        let (home, mira) = home();
        let list = [home, session("w1", "home"), session("w2", "home"), session("deep", "w1")];
        let at = |id: &str| place(&list, std::slice::from_ref(&mira), Some("w1"), id);
        assert_eq!([at("w1"), at("deep")], [Place::Deeper, Place::Deeper]);
        assert_eq!(at("w2"), Place::Under("mira".into()));
    }
}
