use super::Page;
use crate::desktop::chrome::CARD_RADIUS;
use crate::desktop::{Desktop, caption};
use crate::panels::CHAT_MIN_W;
use agents::bots::Bot;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Instant;
use theme::*;

/// The card's own width; the dock around it adds the gap before it.
const CARD_W: f32 = 372.;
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
        .gap(px(6.))
        .text_center()
        .child(icon(glyph, 20., TEXT_3))
        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(i18n::t(title).to_string()))
        .child(div().max_w(px(300.)).text_size(px(13.)).line_height(px(18.)).text_color(TEXT_3).child(i18n::t(&hint).to_string()))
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

/// An empty box. Its edge is a border: a ring is painted under the whole box, and would show through the fill.
pub(super) fn bare_box() -> Div {
    div().rounded(px(11.)).bg(BOT_CARD).border(px(0.5)).border_color(SEPARATOR_STRONG)
}

/// The box a group's rows sit in, a hairline between them.
pub(super) fn boxed(rows: impl IntoIterator<Item = AnyElement>) -> Div {
    let rows = rows.into_iter().enumerate().map(|(i, row)| div().when(i > 0, |d| d.border_t(px(0.5)).border_color(SEPARATOR)).child(row));
    bare_box().flex().flex_col().children(rows)
}

impl Desktop {
    /// The card beside the chat, springing open and shut; nothing once it is shut.
    pub(super) fn bot_panel(&mut self, bot: &Bot, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let beside = f32::from(window.viewport_size().width) - self.lead_width(cx) - 2. * GAP - (CARD_W + GAP);
        self.bots.floats = beside < CHAT_MIN_W;
        let (open, floats) = (self.bot_panel_open(), self.bots.floats);
        if self.bots.glide.tick(if open { 1. } else { 0. }, Instant::now(), cx.reduce_motion() || self.capturing) {
            window.request_animation_frame();
        }
        let at = self.bots.glide.at().max(0.);
        let dock = at * (CARD_W + GAP);
        if dock < 0.5 && !open {
            return None;
        }
        let bar = self.panel_bar(cx);
        let page = match self.bots.page {
            // A list that scrolls itself: a bot's threads only grow in number.
            Page::Threads => None,
            Page::Memory => Some(self.bot_memory_page(bot, cx)),
            Page::Automations => Some(self.bot_automations_page(bot, cx)),
            Page::Settings => Some(self.bot_settings_page(bot, window, cx)),
        };
        let body = match page {
            None => div().flex_1().min_h_0().child(self.bot_threads_page(bot, cx)).into_any_element(),
            Some(page) => div()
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
                .into_any_element(),
        };
        let card =
            div()
                .w(px(CARD_W))
                .h_full()
                .flex_none()
                .ml(px(GAP))
                .flex()
                .flex_col()
                .overflow_hidden()
                .map(|d| {
                    if floats {
                        d.bg(POPOVER).shadow(vec![ui::shadow(SHADOW, 12., 32.)])
                    } else {
                        d.when_some(crate::panels::bare_card(), |d, fill| d.bg(fill))
                    }
                })
                .border_1()
                .border_color(SEPARATOR)
                .rounded(px(CARD_RADIUS))
                .child(bar)
                .child(body);
        let dock = div().id("bot-panel").w(px(dock)).h_full().flex_none().flex().overflow_hidden().child(card);
        Some(dock.when(floats, |d| d.absolute().top_0().right_0().occlude()).into_any_element())
    }

    fn panel_bar(&self, cx: &mut Context<Self>) -> Div {
        let tabs: Vec<_> = PAGES.into_iter().map(|(page, label)| self.panel_tab(page, label, cx)).collect();
        let bar = div()
            .h(px(40.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(2.))
            .px(px(6.))
            .border_b_1()
            .border_color(SEPARATOR)
            .children(tabs)
            .child(caption::drag_space(div().flex_1().self_stretch()));
        let close = ui::icon_button_sized("bot-panel-close", "x", 24., TEXT_2)
            .tooltip(|window, cx| Tooltip::new(i18n::t("Close panel")).build(window, cx))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_bot_panel(window, cx)));
        let caption = self.bots.holds_caption(self.bot_panel_open()).then(caption::in_bar).flatten();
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
        let shut = self.bot_panel_open();
        self.show_bot_panel(!shut, cx);
        if shut {
            self.focus_bot_body(window, cx);
        }
    }
}
