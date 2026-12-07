//! The inspector's Wakes view: a row per wake of the bot, each with its switch and ⋯ menu.

pub(crate) mod logic;

use crate::automations::glyph;
use crate::desktop::Desktop;
use crate::modals::wake_editor::Kind;
use crate::util::now_ms;
use agents::automations::Automation;
use agents::bots::{BotInfo, BotPatch};
use chrono::Local;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// Whose ⋯ menu is open: an automation's, by id, or the ticket wake's.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WakeMenu {
    Automation(String),
    Ticket,
}

fn tile(name: &str, dashed: bool) -> Div {
    div()
        .size(px(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(9.))
        .when(!dashed, |d| d.bg(FILL_2))
        .when(dashed, |d| d.shadow(vec![ui::ring(HAIRLINE, 1.)]))
        .child(icon(name, 16., TEXT_2))
}

fn row(id: impl Into<ElementId>, tile: Div, lines: Div) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(64.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.))
        .pl(px(12.))
        .pr(px(8.))
        .rounded(px(10.))
        .hover(|s| s.bg(FILL_1))
        .child(tile)
        .child(lines.flex_1().min_w_0())
}

fn lines(title: String, meta: &str, status: Option<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .child(div().truncate().text_size(px(13.)).line_height(px(17.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(title))
        .child(div().truncate().text_size(px(12.)).line_height(px(16.)).text_color(TEXT_2).child(meta.to_string()))
        .children(status)
}

fn more(id: impl Into<ElementId>, open: bool) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(24.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(12.))
        .cursor_pointer()
        .when(open, |d| d.bg(FILL_3))
        .hover(|s| s.bg(FILL_3))
        .child(icon("more", 14., TEXT_2))
}

impl Desktop {
    pub(crate) fn wakes_view(&mut self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let id = bot.id.clone();
        let add = super::soul::small("wake-add", ui::Variant::Secondary, "Add wake")
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_wake_editor(&id, None, Kind::Schedule, window, cx)));
        let head = div().flex().items_center().px(px(12.)).py(px(8.)).child(div().flex_1()).child(add);
        let autos: Vec<Automation> = self.agents.automations.items.iter().filter(|a| a.bot_id == bot.id).cloned().collect();
        let rows = autos.iter().enumerate().map(|(i, a)| self.wake_row(i, bot, a, cx).into_any_element()).collect::<Vec<_>>();
        let later = row(
            "wake-later",
            tile("comment", true),
            div()
                .flex()
                .flex_col()
                .child(div().truncate().text_size(px(13.)).line_height(px(17.)).text_color(TEXT_2).child("From Slack or Telegram"))
                .child(div().text_size(px(12.)).line_height(px(16.)).text_color(TEXT_3).child("Later. Today wakes and results stay on your machines.")),
        )
        .child(ui::tag("Later"));
        let list = div().px(px(4.)).flex().flex_col().children(rows).child(self.ticket_row(bot, cx)).child(later);
        div().flex_1().min_h_0().flex().flex_col().child(div().id("wakes").flex_1().min_h_0().overflow_y_scroll().child(head).child(list))
    }

    fn wake_row(&self, i: usize, bot: &BotInfo, a: &Automation, cx: &mut Context<Self>) -> Stateful<Div> {
        let last = self.agents.automations.last_run(&a.id);
        let status = div()
            .flex()
            .items_center()
            .gap(px(5.))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(TEXT_3)
            .children(last.map(|r| ui::dot(6., glyph::tone(r.status))))
            .child(div().truncate().child(logic::status_line(a, last, now_ms(), &Local)));
        let (id, on) = (a.id.clone(), a.enabled);
        let switch = ui::switch(("wake-switch", i), on).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.outbox.local.automation_enable(&id, !on);
            cx.notify();
        }));
        let menu = WakeMenu::Automation(a.id.clone());
        let open = self.bot_screens.wake_menu.as_ref() == Some(&menu);
        let glyph = if a.schedule == agents::automations::Schedule::Webhook { "bolt" } else { "clock" };
        row(("wake", i), tile(glyph, false), lines(logic::title(&a.schedule), logic::meta(&a.schedule), Some(status.into_any_element())))
            .child(switch)
            .child(self.wake_more(("wake-more", i), menu, open, bot, cx))
    }

    fn ticket_row(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Stateful<Div> {
        let (id, on) = (bot.id.clone(), logic::ticket_on(&bot.ticket_quiet));
        let switch = ui::switch("wake-ticket-switch", on).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.outbox.local.bot_update(&id, &BotPatch { ticket_quiet: Some(logic::ticket_switch(!on)), ..Default::default() });
            cx.notify();
        }));
        let open = self.bot_screens.wake_menu == Some(WakeMenu::Ticket);
        row("wake-ticket", tile("list-checks", false), lines(logic::ticket_title(&bot.ticket_quiet), "Ticket · results to the home chat", None))
            .child(switch)
            .child(self.wake_more("wake-ticket-more", WakeMenu::Ticket, open, bot, cx))
    }

    fn wake_more(&self, id: impl Into<ElementId>, menu: WakeMenu, open: bool, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let toggle = menu.clone();
        let trigger = ui::popover_trigger(
            more(id, open),
            open,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                this.close_menus(cx);
                this.bot_screens.wake_menu = Some(toggle.clone());
                cx.notify();
            }),
        );
        div().relative().child(trigger).children(open.then(|| self.wake_menu(menu, bot, cx)))
    }

    fn wake_menu(&self, menu: WakeMenu, bot: &BotInfo, cx: &mut Context<Self>) -> impl IntoElement {
        let bot_id = bot.id.clone();
        let (editing, kind) = match &menu {
            WakeMenu::Automation(id) => {
                let a = self.agents.automations.items.iter().find(|a| &a.id == id);
                (Some(id.clone()), a.map_or(Kind::Schedule, Kind::of))
            }
            WakeMenu::Ticket => (None, Kind::Ticket),
        };
        let edit = ui::menu_row("wake-menu-edit", "pencil", "Edit…", None).on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.bot_screens.wake_menu = None;
            this.open_wake_editor(&bot_id, editing.as_deref(), kind, window, cx);
        }));
        let list = ui::pop(div().occlude().w(px(200.)).p(px(4.)).rounded(px(R_POPOVER)).flex().flex_col()).child(edit);
        let list = match menu {
            WakeMenu::Ticket => list,
            WakeMenu::Automation(id) => {
                let (run, dup, del) = (id.clone(), id.clone(), id);
                let run = ui::menu_row("wake-menu-run", "play", "Run now", None).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.bot_screens.wake_menu = None;
                    this.outbox.local.automation_run(&run);
                    cx.notify();
                }));
                let dup = ui::menu_row("wake-menu-duplicate", "copy", "Duplicate", None).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.bot_screens.wake_menu = None;
                    if let Some(a) = this.agents.automations.items.iter().find(|a| a.id == dup) {
                        this.outbox.local.automation_save(logic::duplicate(a));
                    }
                    cx.notify();
                }));
                let del = ui::danger_row("wake-menu-delete", "trash", "Delete wake").on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.bot_screens.wake_menu = None;
                    this.outbox.local.automation_delete(&del);
                    cx.notify();
                }));
                list.child(run).child(dup).child(ui::menu_divider()).child(del)
            }
        };
        let list = list.on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
            this.bot_screens.wake_menu = None;
            cx.notify();
        }));
        ui::dropdown_right(28., ui::menu_in("wake-menu-in", list))
    }
}
