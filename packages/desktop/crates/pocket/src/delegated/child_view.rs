use crate::automations::logic::clock;
use crate::desktop::Desktop;
use crate::modals::focus::stop;
use crate::sidebar::rail::tipped;
use crate::status;
use agents::Summary;
use chrono::{Local, TimeZone};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::fmt::Display;
use theme::*;

const CRUMB_H: f32 = 48.;

fn inset(delegated: bool) -> f32 {
    if delegated { CRUMB_H } else { 0. }
}

/// The chat that delegated `id`, while it's listed.
pub(super) fn parent_of<'a>(list: &'a [Summary], id: &str) -> Option<&'a Summary> {
    let child = list.iter().find(|a| a.id == id).filter(|a| status::is_child(a))?;
    list.iter().find(|a| a.id == child.parent)
}

/// "Delegated by Claude · 15:34": who delegated it, and when it was delegated, if that is known.
fn by_label<Tz: TimeZone>(by: &str, at: i64, tz: &Tz) -> String
where
    Tz::Offset: Display,
{
    if at > 0 { format!("Delegated by {by} \u{b7} {}", clock(at, tz)) } else { format!("Delegated by {by}") }
}

/// Where a session's breadcrumb goes back to.
#[derive(Clone)]
enum Back {
    Chat {
        id: String,
        title: String,
    },
    /// The task it was opened from, by title, and how wide the page that shows it is.
    Task {
        title: String,
        width: f32,
        /// An open request holds Escape.
        asking: bool,
    },
}

/// The narrowest page with room for the key hint, and for the session's name beside Back to task.
const HINTED: f32 = 520.;
const NAMED: f32 = 240.;
/// What a row `NAMED` wide has left for the branch beside Back to task.
const BRANCH: f32 = 97.;

/// `‹ <chat> / <session>` over the top of a delegated session's chat; Back is the chat that delegated it, or the task it was opened from.
/// The chat fades out beneath it, or on a see-through page, stops at its edge.
#[derive(Clone)]
pub(crate) struct Crumb {
    back: Back,
    of: Of,
    title: String,
    down: Option<String>,
}

#[derive(Clone)]
enum Of {
    /// A session, by its provider.
    Session(String),
    Worktree,
}

impl Crumb {
    /// Back to the task `title` from its worktree, on `branch` ("" for none).
    pub(crate) fn to_worktree(title: String, branch: &str) -> Self {
        // The panes have their own use for Esc.
        Self { back: Back::Task { title, width: f32::MAX, asking: true }, of: Of::Worktree, title: branch.to_string(), down: None }
    }
}

pub(crate) enum CrumbEvent {
    Back(String),
    Task,
}

impl EventEmitter<CrumbEvent> for Crumb {}

impl Render for Crumb {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let solid: Hsla = if is_dark() { window_fill() } else { SURFACE_SUNKEN.into() };
        let (id, label, width, asking) = match &self.back {
            Back::Chat { title, .. } => ("delegated-back", title.clone(), f32::MAX, false),
            Back::Task { width, asking, .. } => ("task-session-back", "Back to task".to_string(), *width, *asking),
        };
        let back = div()
            .id(id)
            .h(px(28.))
            .pl(px(6.))
            .pr(px(9.))
            .flex()
            .items_center()
            .gap(px(6.))
            .map(|d| if matches!(self.back, Back::Task { .. }) { d.flex_none() } else { d.flex_shrink(1.).min_w_0() })
            .rounded(px(8.))
            .text_size(px(13.))
            .text_color(TEXT_3)
            .cursor_pointer()
            .hover(|s| s.bg(FILL_3).text_color(TEXT))
            .child(icon("back", 14., TEXT_3))
            .child(div().min_w_0().truncate().child(label));
        let back = match &self.back {
            Back::Chat { id, .. } => {
                let to = id.clone();
                back.on_click(cx.listener(move |_, _, _, cx| cx.emit(CrumbEvent::Back(to.clone()))))
            }
            Back::Task { title, .. } => {
                let tip = if title.is_empty() { "Back to task".to_string() } else { format!("Back to task \u{b7} {title}") };
                stop(tipped(back, tip)).on_click(cx.listener(|_, _, _, cx| cx.emit(CrumbEvent::Task)))
            }
        };
        let hinted = width >= HINTED;
        let slash = || div().text_size(px(13.)).text_color(TEXT_6).child("/");
        let line = || div().h_full().flex().items_center();
        let down = self.down.clone().filter(|_| hinted);
        let named = |icon: AnyElement| {
            div()
                .min_w_0()
                .px(px(6.))
                .flex()
                .items_center()
                .gap(px(7.))
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT)
                .child(icon)
                .child(div().min_w_0().truncate().child(self.title.clone()))
                .children(down.map(|label| div().flex_none().font_weight(FontWeight::NORMAL).text_color(WAITING_TEXT).child(label)))
        };
        div()
            .id(if matches!(self.back, Back::Task { .. }) { "task-session-crumb" } else { "delegated-crumb" })
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(CRUMB_H))
            .px(px(14.))
            .when(!see_through(), |d| d.bg(linear_gradient(180., linear_color_stop(solid, 0.55), linear_color_stop(solid.opacity(0.), 1.))))
            .when(matches!(self.of, Of::Session(_)), |d| d.block_mouse_except_scroll())
            .flex()
            .items_center()
            .gap(px(4.))
            .map(|d| match &self.of {
                Of::Session(provider) => {
                    d.child(back).when(width >= NAMED, |d| d.child(slash()).child(named(provider_icon(provider, 13., TEXT)))).child(div().flex_1())
                }
                // Wraps out of the row, past its clip, where they'd have less room than in a row `NAMED` wide.
                Of::Worktree => d.flex_wrap().content_start().overflow_hidden().child(line().child(back)).when(!self.title.is_empty(), |d| {
                    let branch = named(icon("branch", 13., TEXT_2).into_any_element());
                    d.child(line().flex_grow(1.).flex_basis(px(BRANCH)).min_w(px(BRANCH)).gap(px(4.)).child(slash()).child(branch))
                }),
            })
            .when(hinted && !asking, |d| d.child(ui::kbd("esc")))
    }
}

/// The breadcrumb as a row of its own, over what doesn't leave room for it.
pub(crate) fn crumb_row(crumb: Entity<Crumb>) -> Div {
    div().relative().w_full().h(px(CRUMB_H)).flex_none().child(crumb)
}

impl Desktop {
    pub(crate) fn delegated_parent(&self, agent: &str) -> Option<&Summary> {
        parent_of(&self.agents.list, agent)
    }

    fn crumb_back(&self, agent: &str) -> Option<Back> {
        if let Some(title) = self.visit_task(agent) {
            return Some(Back::Task { title, width: self.home_width(), asking: self.asking(agent) });
        }
        self.delegated_parent(agent).map(|p| Back::Chat { id: p.id.clone(), title: status::title(p) })
    }

    fn asking(&self, agent: &str) -> bool {
        self.agents.pending.iter().any(|p| p.agent_id == agent)
    }

    pub(crate) fn delegated_inset(&self, agent: &str) -> f32 {
        inset(self.visit_task(agent).is_some() || self.delegated_parent(agent).is_some())
    }

    pub(crate) fn delegated_by(&self, agent: &str) -> Option<(String, String)> {
        let parent = self.delegated_parent(agent)?;
        let at = self
            .agents
            .delegations
            .of(&parent.id)
            .iter()
            .find(|d| d.child_id == agent)
            .map_or_else(|| self.agents.get(agent).map_or(0, |a| a.created_at), |d| d.created_at);
        Some((parent.provider.clone(), by_label(provider_name(&parent.provider), at, &Local)))
    }

    pub(crate) fn delegated_crumb(&mut self, agent: &str, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<Crumb>> {
        let look = self.crumb_back(agent).zip(self.agents.get(agent)).map(|(back, child)| {
            let task = self.agents.delegations.of(&child.parent).iter().find(|d| d.child_id == agent);
            let down = task.and_then(|d| super::unreachable_host(d, &self.fleet.hosts.list, &self.fleet.hosts.links));
            Crumb { back, of: Of::Session(child.provider.clone()), title: status::title(child), down: down.map(|host| super::unreachable_label(&host)) }
        });
        let Some(look) = look else {
            self.delegated.crumbs.remove(agent);
            return None;
        };
        let view = match self.delegated.crumbs.get(agent) {
            Some(slot) => slot.view.clone(),
            None => {
                let view = cx.new(|_| look.clone());
                let sub = cx.subscribe_in(&view, window, |this, _, ev: &CrumbEvent, window, cx| match ev {
                    CrumbEvent::Back(parent) => this.delegated_open(parent, window, cx),
                    CrumbEvent::Task => _ = this.back_to_task(window, cx),
                });
                self.delegated.crumbs.insert(agent.to_string(), super::Slot { view: view.clone(), _sub: sub });
                view
            }
        };
        view.update(cx, |c, _| *c = look);
        Some(view)
    }

    pub(crate) fn delegated_forget(&mut self, agent: &str) {
        self.delegated.crumbs.remove(agent);
        self.delegated.panels.remove(agent);
        self.delegated.remote_pending.remove(agent);
        self.delegated.legacy_remote.remove(agent);
    }

    pub(crate) fn delegated_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.back_from_tree(window, cx) {
            return true;
        }
        if self.session().is_some_and(|id| self.visit_task(id).is_some()) {
            return self.back_to_task(window, cx);
        }
        let Some(parent) = self.session().and_then(|id| self.delegated_parent(id)).map(|p| p.id.clone()) else { return false };
        self.delegated_open(&parent, window, cx);
        true
    }

    pub(crate) fn delegated_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(agent) = self.session().filter(|_| self.session_on_screen(cx) && !self.tasks_searching(window, cx)) else {
            return false;
        };
        escape_leaves(self.visit_task(agent).is_some() || self.delegated_parent(agent).is_some(), self.asking(agent)) && self.delegated_back(window, cx)
    }
}

/// Esc leaves a delegated session, working or not, as the breadcrumb's Back does; but an open permission or question keeps it to deny or step back.
fn escape_leaves(delegated: bool, asking: bool) -> bool {
    delegated && !asking
}

#[cfg(test)]
mod tests {
    use super::{CRUMB_H, by_label, escape_leaves, inset, parent_of};
    use agents::delegations::Delegation;
    use agents::{Agents, Event, Summary};
    use chrono::FixedOffset;

    fn session(id: &str, parent: &str, relationship: &str) -> Summary {
        Summary { id: id.into(), parent: parent.into(), relationship: relationship.into(), ..Default::default() }
    }

    #[test]
    fn a_delegated_session_goes_back_to_the_chat_that_delegated_it_while_that_is_listed() {
        let list = [session("p", "", ""), session("c", "p", "subagent"), session("f", "p", "fork"), session("o", "gone", "subagent")];
        assert_eq!(parent_of(&list, "c").map(|p| p.id.as_str()), Some("p"));
        assert_eq!(
            [parent_of(&list, "p").is_none(), parent_of(&list, "f").is_none(), parent_of(&list, "o").is_none()],
            [true, true, true],
            "a fork, an orphan and a plain chat have none"
        );
    }

    #[test]
    fn a_child_on_a_linked_host_is_a_child_and_goes_back_to_the_chat_that_delegated_it() {
        let mut agents = Agents::default();
        agents.apply(Event::Agents(vec![session("p", "", "")]));
        agents.apply_from(Some("devbox"), Event::Agents(vec![session("devbox/c", "", "")]));
        let task = Delegation { task_id: "t".into(), parent_id: "p".into(), child_id: "devbox/c".into(), created_at: 7, ..Default::default() };
        agents.apply(Event::Delegated { agent: "p".into(), delegation: task });
        assert_eq!(parent_of(&agents.list, "devbox/c").map(|p| p.id.as_str()), Some("p"));
        assert!(agents.get("devbox/c").is_some_and(crate::status::is_child));
        assert!(agents.get("p").is_some_and(|p| !crate::status::is_child(p)));
    }

    #[test]
    fn a_delegated_session_says_who_delegated_it_and_when_while_the_time_is_known() {
        let utc = FixedOffset::east_opt(0).unwrap();
        assert_eq!(by_label("Claude", 1_791_450_840_000, &utc), "Delegated by Claude \u{b7} 09:14");
        assert_eq!(by_label("Claude", 0, &utc), "Delegated by Claude");
    }

    #[test]
    fn esc_leaves_a_delegated_session_even_while_it_works_unless_an_ask_holds_the_key() {
        assert!(escape_leaves(true, false), "a working or idle child alike");
        assert!(!escape_leaves(true, true), "Esc denies a permission or steps back in a question");
        assert!(!escape_leaves(false, false), "a plain chat keeps Esc for stopping");
    }

    #[test]
    fn a_delegated_chat_starts_under_its_breadcrumb_and_a_plain_one_at_its_top() {
        assert_eq!([inset(true), inset(false)], [CRUMB_H, 0.]);
    }
}
