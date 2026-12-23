//! Task settings: whether tasks the bot proposes wait for the owner, how many run at once, and its Board tickets.

use super::logic::{self, Group};
use super::{line, part, save_key, save_of, setting};
use crate::bots::keys::choices;
use crate::bots::soul::settings::{Change, CodeWork, OPEN_AT_ONCE, TICKET_WAKES, code_work_hint, patch, wakes};
use crate::bots::tasks::{off, small};
use crate::desktop::Desktop;
use crate::modals::focus::{filled_stop, stop};
use agents::bots::{BotInfo, BotPatch};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::Variant;

impl Desktop {
    pub(super) fn save_limit(&mut self, cx: &mut Context<Self>) {
        let m = &self.bot_screens.manage;
        let bot = m.bot.clone();
        let Some(n) = logic::at_once(&m.limit.read(cx).value()) else { return };
        if self.agents.bots.bot(&bot).is_some_and(|b| b.tasks_at_once == n) {
            self.bot_screens.manage.draft().limit = None;
            return cx.notify();
        }
        let (id, held) = (bot.clone(), bot.clone());
        let write = save_of(&bot, Some(Group::Tasks), BotPatch { tasks_at_once: Some(n), ..Default::default() })
            .then(move |this, _, _| {
                if let Some(d) = this.bot_screens.manage.drafts.get_mut(&id) {
                    d.limit.take_if(|typed| logic::at_once(typed) == Some(n));
                }
            })
            .landed(move |a| a.bots.bot(&held).is_some_and(|b| b.tasks_at_once == n));
        self.write_bot(write, cx);
    }

    fn change_setting(&mut self, bot: &str, group: Group, change: Change, cx: &mut Context<Self>) {
        if let Some(patch) = self.agents.bots.bot(bot).and_then(|b| patch(b, change)) {
            self.manage_save(bot, Some(group), patch, cx);
        }
    }

    pub(super) fn manage_tasks(&mut self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let tasks = self.has_tasks(bot);
        let (id, asks) = (bot.id.clone(), bot.new_work == "ask");
        let ask = cx.listener(move |this, _: &ClickEvent, _, cx| {
            let new_work = if asks { "now" } else { "ask" };
            this.manage_save(&id, Some(Group::Tasks), BotPatch { new_work: Some(new_work.into()), ..Default::default() }, cx);
        });
        let ask = self.bot_screens.writes.press("", filled_stop(ui::switch("bot-ask-first", asks)), ask);
        let note = if tasks { format!("Only for tasks {} proposes.", bot.name) } else { "Waits for your OK before it starts a worker.".into() };
        let mut out = div().child(setting("Ask before starting", Some(note.into()), ask));
        if tasks {
            let m = &self.bot_screens.manage;
            let typed = m.limit.read(cx).value().to_string();
            let bad = logic::at_once(&typed).is_none();
            let changed = logic::at_once(&typed).is_some_and(|n| n != bot.tasks_at_once.max(1));
            let save = small("bot-at-once-save", Variant::Secondary, None, "Save");
            let save = if changed {
                let press = cx.listener(|this, _: &ClickEvent, _, cx| this.save_limit(cx));
                self.bot_screens.writes.press(&save_key(&bot.id, Some(Group::Tasks), "tasksAtOnce"), save, press)
            } else {
                off(save)
            };
            let field = ui::field_box()
                .id("field-at-once")
                .w(px(72.))
                .h(px(32.))
                .px(px(10.))
                .flex()
                .items_center()
                .child(Input::new(&m.limit).appearance(false).p_0().text_size(px(13.)));
            let limit = div().flex().items_center().gap(px(8.)).child(field).child(save);
            out = out
                .child(setting("Tasks at once", Some("Applies to the queue. Active tasks carry on.".into()), limit))
                .when(bad, |d| d.child(line("Enter a whole number from 1 to 20.").text_color(FAILED_TEXT)));
        }
        out.child(self.ticket_settings(bot, cx))
    }

    fn set_ticket(bot: &str, change: Change, cx: &mut Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let (desktop, bot) = (cx.weak_entity(), bot.to_string());
        move |_, _, cx| _ = desktop.update(cx, |d, cx| d.change_setting(&bot, Group::Tasks, change.clone(), cx))
    }

    /// The bot's work on the Board, which its tasks leave as it was.
    fn ticket_settings(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let to = |change: Change, cx: &mut Context<Self>| Self::set_ticket(&bot.id, change, cx);
        let writes = &self.bot_screens.writes;
        let file = writes.press("", filled_stop(ui::switch("bot-tickets", bot.tickets)), to(Change::Tickets(!bot.tickets), cx));
        let head = setting("File Board tickets", Some("Off, code changes go to a worker in its own worktree.".into()), file);
        if !bot.tickets {
            return div().child(head);
        }
        let work = CodeWork::of(&bot.code_work);
        let id = bot.id.clone();
        let desktop = cx.weak_entity();
        let picker = choices("bot-code-work", &CodeWork::ALL, work, true, move |w: &CodeWork, _, cx| {
            _ = desktop.update(cx, |this, cx| this.change_setting(&id, Group::Tasks, Change::CodeWork(*w), cx));
        });
        let n = bot.open_at_once;
        let step = |id: &'static str, glyph: &'static str, by: i32, on: bool, cx: &mut Context<Self>| {
            let button = ui::icon_button_sized(id, glyph, 28., if on { TEXT_2 } else { TEXT_4 });
            if on { writes.press("", stop(button), to(Change::OpenAtOnce(by), cx)) } else { button }
        };
        let open = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(step("bot-open-less", "minus", -1, n > *OPEN_AT_ONCE.start(), cx))
            .child(div().text_size(px(13.)).text_color(TEXT).child(n.to_string()))
            .child(step("bot-open-more", "plus", 1, n < *OPEN_AT_ONCE.end(), cx));
        let mut out = div().child(head).child(setting(
            "When it needs code changed",
            Some(code_work_hint(self.agents.board.limit).into()),
            div().flex_none().child(picker),
        ));
        if work == CodeWork::Never {
            return out;
        }
        out = out.child(setting("Tickets open at once", None, open)).child(part("A ticket it filed wakes it when"));
        for (i, (name, label)) in TICKET_WAKES.iter().enumerate() {
            let on = wakes(bot, name);
            out = out.child(setting(
                *label,
                None,
                writes.press("", filled_stop(ui::switch(("bot-ticket-wake", i), on)), to(Change::Wake(name.to_string(), !on), cx)),
            ));
        }
        out
    }
}
