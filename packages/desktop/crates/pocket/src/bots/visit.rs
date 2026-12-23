//! A session shown on the Bots page in place of what it was opened from: a run's, with the way back to its task, or one a
//! bot's chat started; or a run's worktree in Sessions, with the way back too. The Tasks page keeps its place meanwhile, so
//! going back is only drawing it again.

use super::list::logic::home_of;
use super::tab::Tab;
use crate::bot_chat::threads::View;
use crate::delegated::{Crumb, CrumbEvent};
use crate::desktop::Desktop;
use crate::desktop::chrome::{Layout, RAIL, Screen};
use agents::Summary;
use agents::bots::BotInfo;
use agents::bots::work::{TaskKey, WorkRun};
use gpui_kit::*;

pub(crate) struct Visit {
    agent: String,
    /// The session it began at, where Back leaves for the task.
    first: String,
    origin: Option<Origin>,
    /// What had the keys in Sessions.
    focused: Option<String>,
}

struct Origin {
    task: TaskKey,
    bot: Option<String>,
    home_shown: bool,
}

/// A run's worktree on screen in Sessions, opened from its task.
pub(super) struct TreeVisit {
    tree: String,
    origin: Origin,
    crumb: Entity<Crumb>,
    /// The button whose menu opened it, which gets the focus back.
    button: Option<FocusHandle>,
    /// It has the sidebar collapsed for want of room, whatever the user keeps it at.
    collapsed: bool,
    _sub: Subscription,
}

/// The least the sidebar leaves a visited worktree before it gives way.
const TREE_ROOM: f32 = 320.;

/// The layout of a window that leaves a visited worktree `room` beside the sidebar, and whether that is the visit's doing.
fn make_room(layout: Layout, collapsed: bool, room: f32) -> (Layout, bool) {
    match layout {
        Layout::Sidebars if room < TREE_ROOM => (Layout::Focus, true),
        Layout::Focus if collapsed && room >= TREE_ROOM => (Layout::Sidebars, false),
        _ => (layout, collapsed),
    }
}

/// Whether the worktree a visit is to is still what's on screen.
fn tree_shown(visited: &str, screen: Screen, tree: Option<&str>) -> bool {
    screen == Screen::Sessions && tree == Some(visited)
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
        let origin = Origin { task, bot, home_shown };
        self.bot_screens.visit = Some(Visit { agent: agent.to_string(), first: agent.to_string(), origin: Some(origin), focused });
        self.focus_visit(window, cx);
        cx.notify();
    }

    /// Shows `agent` on the Bots page if it belongs there: further down in the visit going on, or under a bot's chat.
    pub(crate) fn visit_session(&mut self, agent: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.agents.bots_v2_offered() {
            return false;
        }
        let visited = self.bot_screens.visit.as_ref().filter(|v| v.origin.is_some()).map(|v| v.first.as_str());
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
                self.bot_screens.visit = Some(Visit { agent: agent.to_string(), first: agent.to_string(), origin: None, focused });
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
        let visit = self.bot_screens.visit.as_ref().filter(|v| v.agent == agent && v.first == agent)?;
        visit.origin.as_ref().map(|o| self.title_of(&o.task))
    }

    fn title_of(&self, task: &TaskKey) -> String {
        self.agents.work.row(task).map(|r| r.title.clone()).unwrap_or_default()
    }

    /// Back to the task the session on screen was opened from; false when it wasn't opened from one.
    pub(crate) fn back_to_task(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.bot_screens.visit.as_ref().is_none_or(|v| v.origin.is_none()) {
            return false;
        }
        let Some(origin) = self.end_visit().and_then(|v| v.origin) else { return false };
        self.return_to(origin, window, cx);
        true
    }

    fn return_to(&mut self, origin: Origin, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.delegated_still();
        if self.bot_screens.tab != Tab::Tasks {
            (self.bot_screens.selected, self.bot_screens.home_shown) = (origin.bot, origin.home_shown);
            self.change_tab(Tab::Tasks, cx);
        }
        self.resume_task(origin.task, window, cx);
        cx.notify();
    }

    /// Shows the worktree of `run`, of the task on screen, with the way back to it.
    pub(super) fn visit_tree(&mut self, run: &WorkRun, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self.bot_screens.tasks.picked().cloned() else { return };
        let look = Crumb::to_worktree(self.title_of(&task), &run.branch);
        let crumb = cx.new(|_| look);
        let sub = cx.subscribe_in(&crumb, window, |this, _, _: &CrumbEvent, window, cx| _ = this.back_from_tree(window, cx));
        let origin = Origin { task, bot: self.bot_screens.selected.clone(), home_shown: self.bot_screens.home_shown };
        let button = self.bot_screens.keys.opened_by();
        self.bot_screens.tasks.opened(&run.id);
        self.end_tree_visit(cx);
        self.show_tree(&run.tree, cx);
        self.bot_screens.tree_visit = Some(TreeVisit { tree: run.tree.clone(), origin, crumb, button, collapsed: false, _sub: sub });
    }

    /// Ends a visit whose worktree is off screen, and keeps the sidebar out of the way of one going on.
    pub(crate) fn settle_tree_visit(&mut self, window: &Window, cx: &mut Context<Self>) {
        let room = window.viewport_size().width.as_f32() - RAIL - self.aside_width();
        let (layout, offered) = (self.layout, self.agents.bots_v2_offered());
        let Some(v) = &mut self.bot_screens.tree_visit else { return };
        if !(offered && tree_shown(&v.tree, self.screen, self.worktree.as_deref())) {
            self.end_tree_visit(cx);
            return;
        }
        let (next, collapsed) = make_room(layout, v.collapsed, room);
        v.collapsed = collapsed;
        if next != layout {
            self.snap_layout(next, cx);
        }
    }

    fn end_tree_visit(&mut self, cx: &mut Context<Self>) -> Option<TreeVisit> {
        let visit = self.bot_screens.tree_visit.take()?;
        if visit.collapsed {
            self.snap_layout(Layout::Sidebars, cx);
        }
        Some(visit)
    }

    fn snap_layout(&mut self, layout: Layout, cx: &mut Context<Self>) {
        self.layout = layout;
        self.sidebar.update(cx, |s, _| s.snap(layout));
    }

    /// Whether a visited worktree has the sidebar collapsed, which the user didn't.
    pub(crate) fn tree_collapsed(&self) -> bool {
        self.bot_screens.tree_visit.as_ref().is_some_and(|v| v.collapsed)
    }

    pub(crate) fn tree_crumb(&self) -> Option<Entity<Crumb>> {
        self.bot_screens.tree_visit.as_ref().map(|v| v.crumb.clone())
    }

    /// Back to the task the worktree on screen was opened from; false when it wasn't opened from one.
    pub(crate) fn back_from_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.settle_tree_visit(window, cx);
        let Some(TreeVisit { origin, button, .. }) = self.end_tree_visit(cx) else { return false };
        self.open_bots(window, cx);
        // After what `open_bots` defers, which gives a bot's chat the keys.
        cx.defer_in(window, move |this, window, cx| {
            this.return_to(origin, window, cx);
            if let Some(button) = button.filter(|_| this.returned_to_run()) {
                window.focus(&button, cx);
            }
        });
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
    use super::{Place, make_room, place, tree_shown};
    use crate::desktop::chrome::{Layout, Screen};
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

    #[test]
    fn a_runs_worktree_leads_back_to_its_task_until_another_place_is_on_screen() {
        assert!(tree_shown("/wt/a", Screen::Sessions, Some("/wt/a")));
        assert!(!tree_shown("/wt/a", Screen::Sessions, Some("/wt/b")));
        assert!(!tree_shown("/wt/a", Screen::Sessions, None), "the project's main worktree");
        assert!(!tree_shown("/wt/a", Screen::Bots, Some("/wt/a")));
    }

    #[test]
    fn the_sidebar_gives_way_to_a_visited_worktree_only_while_the_window_is_too_narrow_for_both() {
        let resized = |kept: Layout| {
            let (mut at, mut seen) = ((kept, false), Vec::new());
            for room in [320., 200., 0., 319., 320.] {
                at = make_room(at.0, at.1, room);
                seen.push(at);
            }
            seen
        };
        let (out, given) = ((Layout::Sidebars, false), (Layout::Focus, true));
        assert_eq!(resized(Layout::Sidebars), [out, given, given, given, out]);
        assert_eq!(resized(Layout::Focus), [(Layout::Focus, false); 5], "one the user collapsed stays so");
    }
}
