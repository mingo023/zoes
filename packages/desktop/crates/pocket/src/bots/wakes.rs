//! A bot's automations in Manage: a row per wake with its switch and ⋯ menu, opening on its latest runs.

pub(crate) mod form;
pub(crate) mod logic;

use super::keys::named;
use super::manage::logic::Group;
use super::manage::{line, record};
use super::tasks::ids::segment;
use super::tasks::{off, small};
use super::writes::{Write, Writes};
use crate::automations::glyph;
use crate::desktop::Desktop;
use crate::modals::focus::{filled_stop, stop};
use crate::util::now_ms;
use agents::automations::{Automation, Run};
use agents::bots::work::TaskKey;
use agents::bots::{BotInfo, BotPatch, BotWake};
use chrono::Local;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::Variant;

/// How many of a wake's runs show under it.
const RUNS: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Wake {
    Automation(String),
    Ticket,
    /// The rule for hand-offs from the bot with this id.
    Bot(String),
}

/// One wake: its mark, its lines, which `press` may open, and what follows them.
fn row(id: impl Into<ElementId>, glyph: &str, lines: Stateful<Div>) -> Stateful<Div> {
    div()
        .id(id)
        .min_h(px(56.))
        .px(px(10.))
        .py(px(6.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(px(8.))
        .hover(|s| s.bg(FILL_1))
        .child(div().flex_none().child(icon(glyph, 16., TEXT_2)))
        .child(lines.flex_1().min_w_0())
}

fn lines(id: impl Into<ElementId>, title: String, under: impl IntoIterator<Item = String>) -> Stateful<Div> {
    let under = under.into_iter().filter(|l| !l.is_empty());
    div()
        .id(id)
        .child(div().truncate().text_size(px(13.)).line_height(px(19.)).text_color(TEXT).child(title))
        .children(under.map(|l| div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(l)))
}

/// Turns a wake on or off by `write`.
fn switch(id: impl Into<ElementId>, on: bool, of: &str, writes: &Writes, write: Write) -> Stateful<Div> {
    let sends = writes.clone();
    writes.press(of, filled_stop(ui::switch(id, on)), move |_, _, cx| sends.send(write.clone(), cx))
}

/// What a wake's changes are of.
fn key_of(bot: &str, wake: &Wake) -> String {
    match wake {
        Wake::Automation(id) => format!("wake-{id}"),
        Wake::Ticket => format!("wake-{bot}-ticket"),
        Wake::Bot(from) => format!("wake-{bot}-from-{from}"),
    }
}

fn more(id: impl Into<ElementId>, open: bool) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(7.))
        .cursor_pointer()
        .when(open, |d| d.bg(FILL_3))
        .hover(|s| s.bg(FILL_3))
        .child(icon("more", 14., TEXT_2))
}

impl Desktop {
    pub(super) fn wakes_view(&mut self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let id = bot.id.clone();
        let add = small("wake-add", Variant::Secondary, Some("plus"), "Add wake");
        let add = self.bot_screens.writes.press("", add, cx.listener(move |this, _: &ClickEvent, window, cx| this.open_wake_editor(&id, None, window, cx)));
        let autos: Vec<Automation> = self.agents.automations.items.iter().filter(|a| a.bot_id == bot.id).cloned().collect();
        let mut rows: Vec<AnyElement> = autos.iter().enumerate().map(|(i, a)| self.wake_row(i, bot, a, cx).into_any_element()).collect();
        rows.extend(bot.bot_wakes.iter().enumerate().map(|(i, w)| self.rule_row(i, bot, w, cx).into_any_element()));
        rows.extend(bot.tickets.then(|| self.ticket_row(bot, cx).into_any_element()));
        div()
            .children(self.machine_note(bot))
            .when(rows.is_empty(), |d| d.child(line("No automations yet")))
            .children(rows)
            .child(div().px(px(10.)).pt(px(8.)).flex().child(add))
    }

    fn wake_row(&self, i: usize, bot: &BotInfo, a: &Automation, cx: &mut Context<Self>) -> Stateful<Div> {
        let last = self.agents.automations.last_run(&a.id);
        let menu = Wake::Automation(a.id.clone());
        let (of, id, on) = (key_of(&bot.id, &menu), a.id.clone(), a.enabled);
        let turn = Write::new(format!("{of}/enable"), if on { "turn this off" } else { "turn this on" }, move |out| out.bot_automation_enable(&id, !on));
        let unplaced = a.folder.is_empty();
        let switch = if unplaced { off(ui::switch(("wake-switch", i), on)) } else { switch(("wake-switch", i), on, &of, &self.bot_screens.writes, turn) };
        let open = self.bot_screens.wake_menu.as_ref() == Some(&menu);
        let glyph = if a.schedule == agents::automations::Schedule::Webhook { "bolt" } else { "clock" };
        let (title, under) = logic::names(a);
        let status = if unplaced { String::new() } else { logic::status_line(a, last, now_ms(), &Local) };
        let under = if unplaced { format!("{} · Off", logic::title(&a.schedule)) } else { under };
        let shown = self.bot_screens.manage.runs_of.as_deref() == Some(a.id.as_str());
        let id = a.id.clone();
        let (place, wake) = (bot.id.clone(), menu.clone());
        let text = lines(("wake-lines", i), title, [under, status]);
        let text = if unplaced {
            let text = text.child(div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(logic::NO_PROJECT));
            self.bot_screens.writes.press(
                "",
                stop(text),
                cx.listener(move |this, _: &ClickEvent, window, cx| this.open_wake_editor(&place, Some(wake.clone()), window, cx)),
            )
        } else {
            text
        };
        let text = text.when(last.is_some() && !unplaced, |d| {
            stop(d).rounded(px(6.)).cursor_pointer().on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let runs = &mut this.bot_screens.manage.runs_of;
                *runs = (runs.as_ref() != Some(&id)).then(|| id.clone());
                cx.notify();
            }))
        });
        let runs = shown.then(|| {
            let runs = self.agents.automations.runs_of(&a.id).take(RUNS);
            div().pb(px(6.)).children(runs.map(|r| self.wake_run(bot, r, cx)))
        });
        let row = row(("wake", i), glyph, text).child(switch).child(self.wake_more(("wake-more", i), menu, open, bot, cx));
        named(record(Group::Automations, "", &a.id), row).children(self.bot_screens.writes.note(&of)).children(runs)
    }

    /// A firing: when, how it went, and the way to its task.
    fn wake_run(&self, bot: &BotInfo, r: &Run, cx: &mut Context<Self>) -> Stateful<Div> {
        let at = crate::automations::logic::stamp(r.started_at, now_ms(), &Local);
        let task = (self.tasks_available() && !r.bot_task.is_empty()).then(|| {
            let key = TaskKey::new(bot.id.clone(), r.bot_task.clone());
            small("wake-run-task", Variant::Ghost, None, "View task")
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_task_from_chat(key.clone(), window, cx)))
        });
        div()
            .id(SharedString::from(format!("wake-run-{}", segment(&r.id))))
            .min_h(px(32.))
            .pl(px(36.))
            .pr(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(12.))
            .text_color(TEXT_2)
            .child(ui::dot(6., glyph::tone(r.status)))
            .child(div().flex_1().min_w_0().truncate().child(format!("{at} · {}", logic::run_line(r))))
            .children(task)
    }

    fn rule_row(&self, i: usize, bot: &BotInfo, w: &BotWake, cx: &mut Context<Self>) -> Stateful<Div> {
        let from = self.agents.bots.bot(&w.from).map_or("a bot that is gone", |b| b.name.as_str());
        let menu = Wake::Bot(w.from.clone());
        let (of, id, patch) = (key_of(&bot.id, &menu), bot.id.clone(), logic::rule_switch(bot, &w.from));
        let turn = Write::new(format!("{of}/enable"), if w.enabled { "turn this off" } else { "turn this on" }, move |out| out.bot_update(&id, &patch));
        let switch = switch(("wake-rule-switch", i), w.enabled, &of, &self.bot_screens.writes, turn);
        let open = self.bot_screens.wake_menu.as_ref() == Some(&menu);
        let text = lines(("wake-rule-lines", i), logic::rule_title(from), [logic::rule_meta(w)]);
        let row = row(("wake-rule", i), "bot", text).child(switch).child(self.wake_more(("wake-rule-more", i), menu, open, bot, cx));
        named(record(Group::Automations, "from-", &w.from), row).children(self.bot_screens.writes.note(&of))
    }

    fn ticket_row(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Stateful<Div> {
        let (of, id, on) = (key_of(&bot.id, &Wake::Ticket), bot.id.clone(), logic::ticket_on(&bot.ticket_quiet));
        let patch = BotPatch { ticket_quiet: Some(logic::ticket_switch(!on)), ..Default::default() };
        let turn = Write::new(format!("{of}/enable"), if on { "turn this off" } else { "turn this on" }, move |out| out.bot_update(&id, &patch));
        let switch = switch("wake-ticket-switch", on, &of, &self.bot_screens.writes, turn);
        let open = self.bot_screens.wake_menu == Some(Wake::Ticket);
        let row =
            row("wake-ticket", "list-checks", lines("wake-ticket-lines", logic::ticket_title(&bot.ticket_quiet), [logic::ticket_meta(bot.ticket_only_found)]))
                .child(switch)
                .child(self.wake_more("wake-ticket-more", Wake::Ticket, open, bot, cx));
        named(record(Group::Automations, "ticket", ""), row).children(self.bot_screens.writes.note(&of))
    }

    fn wake_more(&self, id: impl Into<ElementId>, menu: Wake, open: bool, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let (toggle, desktop) = (menu.clone(), cx.weak_entity());
        let trigger = self.bot_screens.keys.opener(more(id, open), open, move |_, cx| {
            _ = desktop.update(cx, |this, cx| {
                this.close_menus(cx);
                this.bot_screens.wake_menu = Some(toggle.clone());
                cx.notify();
            });
        });
        div().relative().child(trigger).children(open.then(|| self.wake_menu(menu, bot, cx)))
    }

    fn wake_menu(&self, menu: Wake, bot: &BotInfo, cx: &mut Context<Self>) -> impl IntoElement {
        let (writes, of) = (&self.bot_screens.writes, key_of(&bot.id, &menu));
        let (bot_id, wake) = (bot.id.clone(), menu.clone());
        let edit = stop(ui::menu_row("wake-menu-edit", "pencil", "Edit…", None));
        let edit = writes.press(
            &of,
            edit,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.bot_screens.wake_menu = None;
                this.bot_screens.keys.back(window, cx);
                this.open_wake_editor(&bot_id, Some(wake.clone()), window, cx);
            }),
        );
        let sends = |row: Stateful<Div>, write: Write, cx: &mut Context<Self>| {
            writes.press(
                &of,
                stop(row),
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.bot_screens.wake_menu = None;
                    this.write_bot(write.clone(), cx);
                    cx.notify();
                }),
            )
        };
        let delete = || ui::danger_row("wake-menu-delete", "trash", "Delete wake");
        let deletes = |send: Box<dyn Fn(&agents::Outbox) -> String>| Write::new(format!("{of}/delete"), "delete this wake", send);
        let list = ui::pop(div().occlude().w(px(200.)).p(px(4.)).rounded(px(R_POPOVER)).flex().flex_col()).child(edit);
        let list = match menu {
            Wake::Ticket => list,
            Wake::Bot(from) => {
                let (id, patch) = (bot.id.clone(), logic::rule_delete(bot, &from));
                list.child(ui::menu_divider()).child(sends(delete(), deletes(Box::new(move |out| out.bot_update(&id, &patch))), cx))
            }
            Wake::Automation(id) => {
                let wake = self.agents.automations.items.iter().find(|a| a.id == id);
                let (copy, placed) = (wake.map(logic::duplicate), wake.is_some_and(|a| !a.folder.is_empty()));
                let (run, del) = (id.clone(), id);
                let row = ui::menu_row("wake-menu-run", "play", "Run now", None);
                let runs = Write::new(format!("{of}/run"), "run this wake", move |out| out.bot_automation_run(&run));
                let run = if placed && self.bot_reachable(bot) { sends(row, runs, cx) } else { off(row) };
                let dup = copy.filter(|_| placed).map(|draft| {
                    let copies = Write::new(format!("{of}/duplicate"), "duplicate this wake", move |out| out.bot_schedule(draft.clone()));
                    sends(ui::menu_row("wake-menu-duplicate", "copy", "Duplicate", None), copies, cx)
                });
                let del = sends(delete(), deletes(Box::new(move |out| out.bot_automation_delete(&del))), cx);
                list.child(run).children(dup).child(ui::menu_divider()).child(del)
            }
        };
        let list = list.on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
            this.bot_screens.wake_menu = None;
            cx.notify();
        }));
        ui::dropdown_right(32., ui::menu_in("wake-menu-in", self.bot_screens.keys.menu("wake-menu", list)))
    }
}
