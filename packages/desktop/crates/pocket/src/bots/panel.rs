use super::Page;
use crate::desktop::chrome::CARD_RADIUS;
use crate::desktop::{Desktop, caption};
use agents::bots::Bot;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Instant;
use theme::*;

/// The card's own width, wider while it holds a thread's chat; the dock around it adds the gap before it.
const CARD_W: f32 = 372.;
const THREAD_W: f32 = 440.;
const GAP: f32 = 8.;
pub(super) const RESPONSE: f32 = 0.42;
const PAGES: [(Page, &str); 4] = [(Page::Threads, "Threads"), (Page::Memory, "Memory"), (Page::Automations, "Automations"), (Page::Settings, "Settings")];

/// What stands where a list has nothing yet.
pub(super) fn empty(glyph: &str, title: &str, hint: impl Into<SharedString>) -> Div {
    let hint: SharedString = hint.into();
    div()
        .size_full()
        .px(px(24.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .text_center()
        .child(icon(glyph, 22., TEXT_4))
        .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(i18n::t(title).to_string()))
        .child(div().max_w(px(300.)).text_size(px(12.5)).line_height(px(18.)).text_color(TEXT_3).child(i18n::t(&hint).to_string()))
}

/// A titled group of a panel's page.
pub(super) fn group(title: &str, end: Option<AnyElement>, body: impl IntoElement, hint: Option<String>) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .min_h(px(26.))
                .px(px(4.))
                .flex()
                .items_center()
                .child(div().flex_1().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT_3).child(i18n::t(title).to_string()))
                .children(end),
        )
        .child(body)
        .children(hint.map(|h| div().px(px(4.)).text_size(px(12.)).line_height(px(17.)).text_color(TEXT_3).child(h)))
}

/// The box a group's rows sit in, a hairline between them.
pub(super) fn boxed(rows: impl IntoIterator<Item = AnyElement>) -> Div {
    let rows = rows.into_iter().enumerate().map(|(i, row)| div().when(i > 0, |d| d.border_t(px(0.5)).border_color(SEPARATOR)).child(row));
    div().flex().flex_col().rounded(px(11.)).bg(CARD).shadow(vec![ui::ring(SEPARATOR_STRONG, 0.5)]).children(rows)
}

impl Desktop {
    /// The card beside the chat, springing open and shut; nothing once it is shut.
    pub(super) fn bot_panel(&mut self, bot: &Bot, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = !self.store.bots.side_shut;
        if self.bots.glide.tick(if open { 1. } else { 0. }, Instant::now(), cx.reduce_motion() || self.capturing) {
            window.request_animation_frame();
        }
        let at = self.bots.glide.at().max(0.);
        let thread = self.bots.thread.as_deref().and_then(|id| self.agents.get(id)).cloned();
        let wide = if thread.is_some() { THREAD_W } else { CARD_W };
        let dock = at * (wide + GAP);
        if dock < 0.5 && !open {
            return None;
        }
        let bar = self.panel_bar(thread.as_ref().map(|a| a.id.as_str()), cx);
        let body = match &thread {
            Some(a) => self.thread_view(a, bot, false, window, cx).into_any_element(),
            None => {
                let page = match self.bots.page {
                    Page::Threads => self.bot_threads_page(bot, cx),
                    Page::Memory => self.bot_memory_page(bot, cx),
                    Page::Automations => self.bot_automations_page(bot, cx),
                    Page::Settings => self.bot_settings_page(bot, window, cx),
                };
                div()
                    .id(SharedString::from(format!("bot-panel-{}-{:?}", bot.id, self.bots.page)))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pt(px(12.))
                    .px(px(12.))
                    .pb(px(20.))
                    .flex()
                    .flex_col()
                    .child(page)
                    .into_any_element()
            }
        };
        let card = div()
            .w(px(wide))
            .h_full()
            .flex_none()
            .ml(px(GAP))
            .flex()
            .flex_col()
            .overflow_hidden()
            .when_some(crate::panels::bare_card(), |d, fill| d.bg(fill))
            .border_1()
            .border_color(SEPARATOR)
            .rounded(px(CARD_RADIUS))
            .child(bar)
            .child(body);
        Some(div().id("bot-panel").w(px(dock)).h_full().flex_none().flex().overflow_hidden().child(card).into_any_element())
    }

    fn panel_bar(&self, thread: Option<&str>, cx: &mut Context<Self>) -> Div {
        let bar = div().h(px(40.)).flex_none().flex().items_center().gap(px(2.)).px(px(6.)).border_b_1().border_color(SEPARATOR);
        let space = caption::drag_space(div().flex_1().self_stretch());
        let bar = match thread {
            Some(id) => {
                let [lead, trail] = self.thread_bar(id, cx);
                bar.child(lead).child(space).child(trail)
            }
            None => bar.children(PAGES.into_iter().map(|(page, label)| self.panel_tab(page, label, cx)).collect::<Vec<_>>()).child(space),
        };
        let close = ui::icon_button_sized("bot-panel-close", "x", 24., TEXT_2)
            .tooltip(|window, cx| Tooltip::new(i18n::t("Close panel")).build(window, cx))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_bot_panel(window, cx)));
        let caption = self.bots.holds_caption(!self.store.bots.side_shut).then(caption::in_bar).flatten();
        bar.child(close).children(caption.map(|c| c.self_stretch().mr(px(-6.))))
    }

    fn panel_tab(&self, page: Page, label: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let on = page == self.bots.page;
        div()
            .id(label)
            .h(px(28.))
            .px(px(9.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .cursor_pointer()
            .whitespace_nowrap()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .map(|d| if on { d.bg(FILL_2).text_color(TEXT) } else { d.text_color(TEXT_3).hover(|s| s.bg(FILL_1).text_color(TEXT_BODY)) })
            .child(i18n::t(label))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_bot_page(page, cx)))
    }

    pub(super) fn toggle_bot_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shut = !self.store.bots.side_shut;
        self.show_bot_panel(!shut, cx);
        if shut {
            self.focus_bot_body(window, cx);
        }
    }
}
