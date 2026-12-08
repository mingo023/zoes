//! The Settings panel: its header and the page it shows. The root page is `soul::root`, which the pages that hold the
//! bot's files share its state with.

use super::inspector::{self, View};
use super::memory::logic::saved;
use super::page::ghost;
use super::soul::{self, SoulView};
use super::wakes::logic::count;
use crate::desktop::Desktop;
use agents::bots::BotInfo;
use gpui_kit::*;
use theme::*;

const HEADER_H: f32 = 40.;

impl Desktop {
    /// The Settings panel beside the chat (over it when `over`): its header and the page it shows.
    pub(crate) fn bot_panel(&mut self, bot: &BotInfo, over: bool, cx: &mut Context<Self>) -> Div {
        let view = self.bot_screens.inspector.view;
        let back = if view.has_back() {
            ghost("bot-inspector-back", "back", false, "Back")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_inspector(|i| i.back(), cx)))
                .into_any_element()
        } else {
            div().size(px(28.)).into_any_element()
        };
        let close = ghost("bot-inspector-close", "x", false, "Close")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_inspector(|i| i.open = false, cx)));
        let head = div()
            .h(px(HEADER_H))
            .flex_none()
            .flex()
            .items_center()
            .px(px(8.))
            .border_b(px(0.5))
            .border_color(HAIRLINE)
            .child(back)
            .child(div().flex_1().min_w_0().truncate().text_center().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(view.name()))
            .child(close);
        let body = match view {
            View::Settings => self.soul_page(bot, View::Settings, cx),
            View::Soul | View::Skills => self.soul_page(bot, view, cx),
            View::Wakes => self.wakes_view(bot, cx),
            View::Activity => {
                let frame = self.activity_frame(bot);
                self.bot_screens.activity.update(cx, |a, cx| a.set(frame, cx));
                div().flex_1().min_h_0().child(self.bot_screens.activity.clone())
            }
            View::Memory => {
                let frame = super::memory::Frame { bot: bot.id.clone(), name: bot.name.clone(), memory: self.agents.bots.memory.get(&bot.id).cloned() };
                self.bot_screens.memory.update(cx, |m, cx| m.set(frame, cx));
                div().flex_1().min_h_0().child(self.bot_screens.memory.clone())
            }
        };
        let panel = div().w(px(inspector::WIDTH)).flex_none().flex().flex_col().min_h_0().child(head).child(body);
        if over {
            panel.absolute().top_0().right_0().bottom_0().bg(POPOVER).shadow(vec![ui::shadow(rgba(0x0000001f), 0., 28.), ui::ring(SEPARATOR_STRONG, 0.5)])
        } else {
            panel.border_l(px(0.5)).border_color(HAIRLINE)
        }
    }

    /// The root, Instructions or Skills: all three come from the one view that keeps the bot's files.
    fn soul_page(&mut self, bot: &BotInfo, view: View, cx: &mut Context<Self>) -> Div {
        let wakes = self.agents.automations.items.iter().filter(|a| a.bot_id == bot.id).count();
        let frame = soul::Frame {
            view,
            bot: bot.clone(),
            skills: self.agents.bots.skills.get(&bot.id).cloned().unwrap_or_default(),
            drafts: self.agents.bots.drafts.clone(),
            board_limit: self.agents.board.limit,
            wakes: count(wakes, bot),
            saved: self.agents.bots.memory.get(&bot.id).map(|m| saved(&m.facts)),
        };
        self.bot_screens.soul.update(cx, |s: &mut SoulView, cx| s.set(frame, cx));
        div().flex_1().min_h_0().child(self.bot_screens.soul.clone())
    }
}
