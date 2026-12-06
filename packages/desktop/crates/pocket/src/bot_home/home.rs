//! Bot Home's main area: the bar naming the bot's Home chat, over that chat.

use super::logic::{self, Home};
use crate::desktop::Desktop;
use agents::bots::{BotInfo, BotPatch};
use gpui_kit::*;
use theme::*;
use ui::Variant;

impl Desktop {
    /// The selected bot's Home tab; empty when no bot is selected.
    pub(crate) fn bot_home_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(bot) = self.bot_home_bot(cx) else { return div().flex_1() };
        if logic::wants_open(&bot, &self.bot_screens.bot_home.opened) {
            self.bot_screens.bot_home.opened.insert(bot.id.clone());
            self.outbox.local.bot_open(&bot.id);
        }
        let right = bot.paused.then(|| self.resume_button(&bot, cx));
        let bar = self.detail_bar(div().flex_1().min_w_0().flex().child(ui::breadcrumb(vec![bot.name.clone(), "Home".to_string()])), div().children(right), cx);
        let body = match logic::home(&bot) {
            Home::Chat(terminal) => {
                self.take_home_keys(&terminal, window, cx);
                let first = self.first_chat_view(&bot.id, cx);
                self.chat_view_with(&terminal, first, window, cx)
            }
            Home::Starting => waiting(&bot),
        };
        div().flex_1().min_w_0().min_h_0().flex().flex_col().child(bar).child(body)
    }

    /// A bot newly shown hands the keys to its Home chat once, so typing goes to it; later clicks move them as anywhere.
    fn take_home_keys(&mut self, terminal: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.bot_screens.bot_home.focused.as_deref() == Some(terminal) {
            return;
        }
        self.bot_screens.bot_home.focused = Some(terminal.to_string());
        let terminal = terminal.to_string();
        cx.defer_in(window, move |this, window, cx| this.focus_chat_or_terminal(terminal, window, cx));
    }

    fn resume_button(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = bot.id.clone();
        ui::button("bot-resume", Variant::Secondary, None, "Resume").on_click(cx.listener(move |this, _: &ClickEvent, _, _| {
            this.outbox.local.bot_update(&id, &BotPatch { paused: Some(false), ..Default::default() });
        }))
    }
}

/// The Home tab while the bot has no chat: starting, or paused.
fn waiting(bot: &BotInfo) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .border_t(px(0.5))
        .border_color(SEPARATOR)
        .child(icon("bot", 28., TEXT_3))
        .child(div().max_w(px(360.)).text_center().text_size(px(13.)).text_color(TEXT_2).child(logic::waiting_line(bot)))
}
