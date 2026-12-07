//! The Bots page's main pane: the bot's title bar and ⋯ menu, its home chat, the inspector beside it, the empty and
//! loading states, and the Delete dialog.

use super::inspector::{self, Inspector, View};
use super::soul::{self, small};
use super::status;
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::modals::new_bot::draft::EMPTY_STARTS;
use agents::bots::BotInfo;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::{Face, Light, Variant};

fn ghost(id: impl Into<ElementId>, name: &str, on: bool, tip: &'static str) -> Stateful<Div> {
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
        let page = div().flex_1().min_w_0().min_h_0().flex().flex_col();
        if !self.agents.bots.listed {
            return page.child(self.detail_bar(div().flex_1(), div(), cx)).child(loading());
        }
        let Some(bot) = self.shown_bot() else {
            return page.child(self.detail_bar(div().flex_1(), div(), cx)).child(self.empty_bots(cx));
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
        let inspector = self.bot_screens.inspector.open.then(|| self.inspector_view(&bot, over, cx));
        let column = div().flex_1().min_w_0().min_h_0().flex().flex_col().children(paused).children(stopped).child(chat);
        let body = div().relative().flex_1().min_h_0().flex().child(column).children(inspector);
        page.child(bar).child(body)
    }

    fn bot_bar(&mut self, bot: &BotInfo, light: Light, cx: &mut Context<Self>) -> Div {
        let menu_open = self.bot_screens.menu;
        let more = ui::popover_trigger(
            ghost("bot-more", "more", menu_open, "Options"),
            menu_open,
            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.close_menus(cx);
                this.bot_screens.menu = true;
                cx.notify();
            }),
        );
        let menu = menu_open.then(|| self.bot_menu(bot, cx));
        let title = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(ui::bot_face(Face::decode(&bot.avatar), 20., light, bot.paused))
            .child(div().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(bot.name.clone()))
            .child(div().relative().child(more).children(menu));
        let insp = self.bot_screens.inspector;
        let views = View::ALL.into_iter().enumerate().map(|(i, (view, name))| {
            ghost(("bot-view", i), name, insp.shows(view), view.name())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.change_inspector(|i| i.press(view), cx)))
        });
        let toggle = ghost("bot-inspector", "sidebar", insp.open, "Show or hide the inspector")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_inspector(Inspector::toggle, cx)));
        let right = div().flex().items_center().gap(px(2.)).children(views).child(div().w(px(1.)).h(px(16.)).mx(px(4.)).bg(SEPARATOR_STRONG)).child(toggle);
        self.detail_bar(title, right, cx)
    }

    fn bot_menu(&self, bot: &BotInfo, cx: &mut Context<Self>) -> impl IntoElement {
        let id = bot.id.clone();
        let paused = bot.paused;
        let pause =
            if paused { ui::menu_row("bot-menu-pause", "play", "Resume", None) } else { ui::menu_row("bot-menu-pause", "status-paused", "Pause", None) }
                .when(!paused, |d| d.child(div().pl(px(16.)).text_size(px(12.)).text_color(TEXT_2).child("wakes stop")))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_bot_paused(&id, !paused, cx)));
        let soul = ui::menu_row("bot-menu-soul", "sparkle", "Soul & skills", None).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.bot_screens.menu = false;
            this.change_inspector(|i| i.show(View::Soul), cx);
        }));
        let id = bot.id.clone();
        let delete = ui::danger_row("bot-menu-delete", "trash", "Delete bot…").on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.bot_screens.menu = false;
            this.ask_delete_bot(&id, window, cx);
        }));
        let list = ui::pop(div().occlude().w(px(236.)).p(px(4.)).rounded(px(R_POPOVER)).flex().flex_col())
            .child(pause)
            .child(soul)
            .child(ui::menu_divider())
            .child(delete)
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.bot_screens.menu = false;
                cx.notify();
            }));
        ui::dropdown(32., ui::menu_in("bot-menu-in", list))
    }

    fn inspector_view(&mut self, bot: &BotInfo, over: bool, cx: &mut Context<Self>) -> Div {
        let view = self.bot_screens.inspector.view;
        let close = ghost("bot-inspector-close", "x", false, "Close")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_inspector(|i| i.open = false, cx)));
        let head = div()
            .h(px(44.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .pl(px(16.))
            .pr(px(8.))
            .border_b(px(0.5))
            .border_color(HAIRLINE)
            .child(div().flex_1().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(view.name()))
            .child(close);
        let body = match view.empty(&bot.name) {
            None if view == View::Wakes => self.wakes_view(bot, cx),
            None if view == View::Memory => {
                let frame = super::memory::Frame { bot: bot.id.clone(), name: bot.name.clone(), memory: self.agents.bots.memory.get(&bot.id).cloned() };
                self.bot_screens.memory.update(cx, |m, cx| m.set(frame, cx));
                div().flex_1().min_h_0().child(self.bot_screens.memory.clone())
            }
            Some((title, text)) => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .p(px(24.))
                .text_center()
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(title))
                .child(div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT_2).child(text)),
            None => {
                let frame = soul::Frame {
                    bot: bot.clone(),
                    skills: self.agents.bots.skills.get(&bot.id).cloned().unwrap_or_default(),
                    drafts: self.agents.bots.drafts.clone(),
                    board_limit: self.agents.board.limit,
                };
                self.bot_screens.soul.update(cx, |s, cx| s.set(frame, cx));
                div().flex_1().min_h_0().child(self.bot_screens.soul.clone())
            }
        };
        let panel = div().w(px(inspector::WIDTH)).flex_none().flex().flex_col().min_h_0().child(head).child(body);
        if over {
            panel.absolute().top_0().right_0().bottom_0().bg(POPOVER).shadow(vec![ui::shadow(rgba(0x0000001f), 0., 28.), ui::ring(SEPARATOR_STRONG, 0.5)])
        } else {
            panel.border_l(px(0.5)).border_color(HAIRLINE)
        }
    }

    fn empty_bots(&self, cx: &mut Context<Self>) -> Div {
        let new = ui::button("bots-empty-new", Variant::Primary, Some("plus"), "New bot")
            .child(ui::button_kbd("⌥⌘B"))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open(Overlay::NewBot, window, cx)));
        let rows = EMPTY_STARTS.iter().enumerate().map(|(i, t)| {
            div()
                .id(("bots-empty-template", i))
                .h(px(44.))
                .px(px(14.))
                .flex()
                .items_center()
                .gap(px(10.))
                .cursor_pointer()
                .hover(|s| s.bg(FILL_2))
                .when(i > 0, |d| d.border_t(px(0.5)).border_color(HAIRLINE))
                .child(ui::bot_face(t.face, 20., Light::Off, false))
                .child(div().flex_none().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(t.title))
                .child(div().min_w_0().truncate().text_size(px(12.)).text_color(TEXT_2).child(t.line))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_new_bot_from(t, window, cx)))
        });
        div().flex_1().flex().items_center().justify_center().child(
            div()
                .w(px(460.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .p(px(24.))
                .text_center()
                .child(ui::bot_face(Face::default(), 64., Light::Off, false))
                .child(div().mt(px(8.)).text_size(px(13.)).text_color(TEXT_BODY).child(
                    "A bot does a repeating job for you and remembers how you like it done. When it needs code changed, it files a ticket on the Board.",
                ))
                .child(div().mt(px(6.)).child(new))
                .child(
                    div()
                        .w_full()
                        .mt(px(16.))
                        .rounded(px(12.))
                        .bg(SURFACE)
                        .shadow(vec![ui::ring(HAIRLINE, 1.)])
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .children(rows),
                ),
        )
    }

    pub(crate) fn delete_bot_view(&mut self, bot: &str, cx: &mut Context<Self>) -> Div {
        let Some(bot) = self.agents.bots.bot(bot).cloned() else { return div() };
        let wakes = self.agents.automations.items.iter().filter(|a| a.bot_id == bot.id).count();
        let what = match wakes {
            0 => "its soul, memory and its chat".to_string(),
            n => format!("its soul, memory, {} and its chat", crate::util::plural(n, "wake", "wakes")),
        };
        let lead = div().flex().items_center().gap(px(10.)).child(ui::bot_face(Face::decode(&bot.avatar), 36., Light::Off, false));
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
