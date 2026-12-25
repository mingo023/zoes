//! The page of a sandbox with no session to show: what it was asked, over how its start goes or why it is gone.

use super::{Act, tray};
use crate::chat::composer::MAX_WIDTH;
use crate::desktop::Desktop;
use crate::desktop::chrome::Screen;
use agents::sandbox::{Sandbox, State};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

fn bubble(prompt: &str) -> Div {
    div().flex().justify_end().child(
        div()
            .max_w(relative(0.8))
            .px(px(14.))
            .py(px(9.))
            .rounded(px(16.))
            .bg(FILL_2)
            .text_size(px(14.))
            .line_height(px(21.))
            .text_color(TEXT_BODY)
            .child(prompt.to_string()),
    )
}

/// What the composer says while nothing can be sent.
fn waits_for(state: State) -> &'static str {
    match state {
        State::Deleted => "This sandbox is gone. Continue in a new one",
        _ => "You can reply once the sandbox is ready",
    }
}

impl Desktop {
    /// Whether the page of a session still being made stands where its panes will.
    pub(crate) fn making_page(&self, cx: &App) -> bool {
        self.shown_create(cx).is_some() || self.shown_sandbox(cx).is_some()
    }

    /// The sandbox on screen, while no session of its own is.
    pub(crate) fn shown_sandbox(&self, cx: &App) -> Option<&Sandbox> {
        let tree = self.session_tree(cx)?;
        self.sandbox_at(&tree)
    }

    fn names_of(&self, s: &Sandbox) -> tray::Names {
        tray::Names { project: self.repo_name(&s.project), agent: self.agent_name(&s.provider) }
    }

    pub(crate) fn sandbox_tray(&self, s: &Sandbox, listed: bool) -> Option<tray::Tray> {
        let link = s.host.as_deref().and_then(|h| self.fleet.hosts.links.get(h));
        let state = &self.fleet.sandboxes.state;
        tray::tray(s, link, &self.names_of(s), listed, state.waits(s), state.is_deleting(&s.request))
    }

    pub(crate) fn sandbox_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(s) = self.shown_sandbox(cx).cloned() else { return div() };
        if self.sandbox_placed(&s, cx)
            && let Some(agent) = s.agent.clone()
        {
            cx.defer_in(window, move |this, window, cx| {
                if this.screen == Screen::Sessions {
                    this.focus_agent(&agent, window, cx);
                }
            });
        }
        let tray = self.sandbox_tray(&s, false).map(|t| {
            let this = cx.entity().downgrade();
            let on = move |act: &Act, window: &mut Window, cx: &mut App| {
                this.update(cx, |d, cx| d.on_sandbox_act(act, window, cx)).ok();
            };
            let fold = cx.listener(|this, _: &ClickEvent, _, cx| {
                this.fleet.sandboxes.steps_open ^= true;
                cx.notify();
            });
            tray::view(&t, self.fleet.sandboxes.steps_open, fold, on).rounded_t(px(crate::chat::composer::RADIUS))
        });
        let project = div()
            .px(px(6.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(icon("folder", 13., TEXT_3))
            .child(div().font_weight(FontWeight::MEDIUM).text_color(TEXT).child(self.repo_name(&s.project)));
        let machine = div().px(px(6.)).flex().items_center().gap(px(6.)).child(icon("package", 13., TEXT_3)).child(i18n::t("Instabox sandbox"));
        let input = div()
            .min_h(px(84.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(crate::chat::composer::RADIUS))
            .bg(SURFACE)
            .text_size(px(14.))
            .text_color(TEXT_4)
            .child(i18n::t(waits_for(s.state)));
        let context = crate::composer::well::context_row([project.into_any_element()], [machine.into_any_element()]);
        let composer = crate::composer::well::well(context, input);
        let column = || div().w_full().max_w(px(MAX_WIDTH)).mx_auto();
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .pt(px(66.))
            .px(px(32.))
            .pb(px(16.))
            .child(
                div()
                    .id("sandbox-prompt")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(column().when_some(s.prompt.as_deref(), |d, prompt| d.child(bubble(prompt)))),
            )
            .child(column().flex().flex_col().children(tray).child(composer));
        crate::desktop::caption::set_strip(crate::desktop::caption::HAS_CAPTION);
        let (pad, toggle) = self.bar_start(12., cx);
        let bar = crate::desktop::chrome::drag_area(ui::page_bar()).absolute().top_0().left_0().right_0().pl(px(pad)).children(toggle);
        crate::panels::shell([body.into_any_element(), bar.into_any_element()], [])
    }
}
