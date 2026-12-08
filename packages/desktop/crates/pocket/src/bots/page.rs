//! The Bots page's main pane: the bot's title bar, its home chat, the Settings panel beside it, the Create bot and
//! loading states, and the Delete dialog.

use super::inspector::{self, Inspector, View};
use super::list::logic::humanise;
use super::soul::small;
use super::status;
use crate::desktop::Desktop;
use agents::bots::BotInfo;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::{Face, Light, Variant};

pub(super) fn ghost(id: impl Into<ElementId>, name: &str, on: bool, tip: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .cursor_pointer()
        .when(on, |d| d.bg(FILL_3))
        .hover(|s| s.bg(FILL_2))
        .active(|s| s.bg(FILL_4))
        .child(icon(name, 16., if on { TEXT } else { TEXT_2 }))
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
}

fn banner(text: impl Into<SharedString>, button: Stateful<Div>) -> Div {
    div()
        .mx(px(16.))
        .mt(px(10.))
        .pl(px(12.))
        .pr(px(10.))
        .py(px(8.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .rounded(px(10.))
        .bg(FILL_2)
        .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(TEXT).child(text.into()))
        .child(button)
}

fn centred(text: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .child(div().max_w(px(360.)).text_center().text_size(px(13.)).text_color(TEXT_2).child(text.into()))
}

impl Desktop {
    pub(crate) fn bots_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let pane = self.bots_pane(window, cx);
        pane.children(self.bot_row_menu(cx))
    }

    fn bots_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let page = div().flex_1().min_w_0().min_h_0().flex().flex_col();
        if !self.agents.bots.listed {
            return page.child(self.detail_bar(div().flex_1(), div(), cx)).child(loading());
        }
        if self.bot_screens.create {
            return page.child(self.detail_bar(div().flex_1(), div(), cx)).child(self.create_bot_pane(cx));
        }
        let Some(bot) = self.shown_bot() else {
            return page.child(self.detail_bar(div().flex_1(), div(), cx)).child(self.create_bot_pane(cx));
        };
        let line = status::line(&bot, &self.agents.list, &self.agents.pending, crate::util::now_ms());
        let bar = self.bot_bar(&bot, line.light, cx);
        let id = bot.id.clone();
        let paused = bot.paused.then(|| {
            banner(
                "Paused. Wakes won't run; its tickets keep going on the Board.",
                small("bot-resume", Variant::Secondary, "Resume").on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_bot_paused(&id, false, cx))),
            )
        });
        let id = bot.id.clone();
        let stopped = (!bot.paused && status::first_chat_failed(&bot, &self.agents.list)).then(|| {
            banner(
                format!("{}'s first chat stopped.", bot.name),
                small("bot-retry", Variant::Secondary, "Try again")
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, _| _ = this.outbox.local.bot_open(&id))),
            )
        });
        let chat = if bot.terminal_id.is_empty() {
            centred(if bot.paused {
                "Paused. Nothing runs for you until you resume it.".to_string()
            } else {
                format!("{} is starting. Its chat opens here once it's ready.", bot.name)
            })
        } else {
            self.chat_view(&bot.terminal_id, window, cx)
        };
        let over = inspector::overlays(window.viewport_size().width.as_f32());
        let inspector = self.bot_screens.inspector.open.then(|| self.bot_panel(&bot, over, cx));
        let column = div().flex_1().min_w_0().min_h_0().flex().flex_col().children(paused).children(stopped).child(chat);
        let body = div().relative().flex_1().min_h_0().flex().child(column).children(inspector);
        page.child(bar).child(body)
    }

    fn bot_bar(&mut self, bot: &BotInfo, light: Light, cx: &mut Context<Self>) -> Div {
        let role = humanise(&bot.template);
        let title = div()
            .id("bot-title")
            .min_w_0()
            .h(px(28.))
            .px(px(4.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_2))
            .active(|s| s.bg(FILL_4))
            .child(ui::bot_face(Face::decode(&bot.avatar), 20., light, bot.paused))
            .child(div().min_w_0().truncate().text_size(px(14.)).text_color(TEXT).child(bot.name.clone()))
            .children((!role.is_empty()).then(|| div().flex_none().text_size(px(13.)).text_color(TEXT_3).child(format!("· {role}"))))
            .tooltip(|window, cx| Tooltip::new("Settings").build(window, cx))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_inspector(|i| i.show(View::Settings), cx)));
        let toggle = ghost("bot-inspector", "sidebar", self.bot_screens.inspector.open, "Show or hide the panel")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_inspector(Inspector::toggle, cx)));
        self.detail_bar(div().flex_1().min_w_0().flex().child(title), toggle, cx)
    }

    pub(crate) fn delete_bot_view(&mut self, bot: &str, cx: &mut Context<Self>) -> Div {
        let Some(bot) = self.agents.bots.bot(bot).cloned() else { return div() };
        let wakes = self.agents.automations.items.iter().filter(|a| a.bot_id == bot.id).count();
        let what = match wakes {
            0 => "its soul, memory and its chat".to_string(),
            n => format!("its soul, memory, {} and its chat", crate::util::plural(n, "wake", "wakes")),
        };
        let lead = div().size(px(36.)).flex().flex_none().items_center().justify_center().rounded_full().bg(FAILED_BG).child(icon("trash", 18., FAILED));
        let body = div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT_BODY).child(format!("This removes {what} from This Mac. You can't undo it."));
        let cancel = ui::button("bot-delete-cancel", Variant::Secondary, None, "Cancel")
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx)));
        let id = bot.id.clone();
        let delete = ui::button("bot-delete-go", Variant::Danger, None, "Delete bot")
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.delete_bot(&id, window, cx)));
        ui::ruled_dialog(Some(lead), &format!("Delete {}?", bot.name), [body.into_any_element()], [cancel, delete])
    }
}

fn loading() -> Div {
    let bar = super::list::skeleton_bar;
    div()
        .w_full()
        .max_w(px(760.))
        .mx_auto()
        .mt(px(40.))
        .px(px(24.))
        .flex()
        .flex_col()
        .gap(px(22.))
        .child(bar(0.6, 11.))
        .child(bar(0.82, 11.))
        .child(div().flex().justify_end().child(div().h(px(36.)).w(relative(0.4)).rounded(px(16.)).bg(FILL_3)))
        .child(bar(0.46, 11.))
        .child(bar(0.74, 11.))
}
