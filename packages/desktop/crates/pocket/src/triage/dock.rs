use super::{Fix, Triage, TriageEvent, logic};
use crate::chat::composer::send_button::send_button;
use crate::status::Status;
use chat::Action;
use gpui_kit::component::input::Textarea;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

const WIDTH: f32 = 800.;

impl Triage {
    /// Where the open PR is asked about, in the session on it or a new one.
    pub(super) fn dock(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let item = self.list.open.as_ref().filter(|_| !self.side.observe_only)?;
        let session = self.side.sessions.get(&item.url);
        let context = match (session, &self.side.project) {
            (Some(s), _) => {
                let id = s.id.clone();
                let lead = match s.status {
                    Status::Working => spinner("triage-dock-working", 12., TEXT_3).into_any_element(),
                    _ => icon("session", 12., TEXT_3).into_any_element(),
                };
                div()
                    .child(lead)
                    .child(div().flex_none().child(s.agent.clone()))
                    .child(div().min_w_0().truncate().text_color(TEXT_3).child(s.title.clone()))
                    .child(
                        div()
                            .id("triage-open-session")
                            .ml_auto()
                            .flex_none()
                            .px(px(6.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .hover(|s| s.bg(FILL_2))
                            .child("Open session")
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(TriageEvent::OpenSession(id.clone())))),
                    )
            }
            (None, Some(_)) => {
                div().child(icon("worktree", 12., TEXT_3)).child(div().min_w_0().truncate().child(format!("Starts a session in {}", self.side.project_name)))
            }
            (None, None) => {
                let said = format!("Add {} to Zoes to ask an agent about this", item.repo);
                let line = div().child(icon("info", 12., TEXT_3)).child(div().min_w_0().truncate().child(said));
                return Some(dock().child(context_line(line)));
            }
        };
        let empty = self.ask.read(cx).value().trim().is_empty();
        let focused = self.ask.focus_handle(cx).is_focused(window);
        let ideas = (focused && empty).then(|| {
            let ideas = self.shown().map(|pr| logic::ideas(item, pr)).unwrap_or_default();
            let chips = ideas.into_iter().enumerate().map(|(i, idea)| {
                ui::button(("triage-idea", i), ui::Variant::Secondary, None, idea)
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .text_size(px(12.5))
                    // The press would take the keyboard from the box, and the ideas with it, before the click lands.
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.send_text(idea, cx)))
            });
            div().pb(px(8.)).flex().flex_wrap().gap(px(6.)).children(chips)
        });
        let send = send_button("triage-send".into(), Action::Send, empty, false)
            .when(!empty, |b| b.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.send_ask(window, cx))));
        let field = div()
            .pl(px(4.))
            .pr(px(6.))
            .py(px(6.))
            .flex()
            .items_end()
            .gap(px(8.))
            .rounded(px(14.))
            .bg(COMPOSER_SURFACE)
            .border_1()
            .border_color(if focused { SEPARATOR_STRONG } else { SEPARATOR })
            .child(div().flex_1().min_w_0().text_size(px(13.5)).child(Textarea::new(&self.ask).appearance(false)))
            .when(!focused && empty, |d| d.child(div().h(px(32.)).flex().items_center().child(ui::kbd("A"))))
            .child(send);
        Some(dock().children(ideas).child(field).child(context_line(context).mt(px(6.))))
    }

    pub(super) fn askable(&self) -> bool {
        let session = || self.open_url().is_some_and(|u| self.side.sessions.contains_key(u));
        !self.side.observe_only && self.list.open.is_some() && (self.side.project.is_some() || session())
    }

    pub(super) fn send_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.ask.read(cx).value().trim().to_string();
        if text.is_empty() || !self.askable() {
            return;
        }
        self.ask.update(cx, |s, cx| s.set_value("", window, cx));
        self.send_text(&text, cx);
    }

    fn send_text(&self, text: &str, cx: &mut Context<Self>) {
        if let Some(url) = self.open_url() {
            let text = logic::first_prompt(text, url);
            cx.emit(TriageEvent::Send { url: url.to_string(), text, fix: Fix::default() });
        }
    }
}

fn dock() -> Div {
    div().flex_none().w_full().max_w(px(WIDTH)).mx_auto().px(px(20.)).pt(px(8.)).pb(px(14.)).flex().flex_col()
}

fn context_line(line: Div) -> Div {
    line.min_h(px(20.)).px(px(4.)).flex().items_center().gap(px(6.)).text_size(px(12.)).text_color(TEXT_2)
}
