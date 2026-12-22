//! Activity: the next steps a review of the bot's work suggests, and what the bot did, newest first.

use super::logic::Group;
use super::{failed_line, line, part, record, setting};
use crate::bots::keys::named;
use crate::bots::panel::logic::{Line, Open, Tone, age, all_lines, ask_text, evidence, mark};
use crate::bots::tab::Tab;
use crate::bots::tasks::{off, small};
use crate::bots::writes::Write;
use crate::desktop::Desktop;
use crate::modals::focus::{restore, stop};
use crate::util::now_ms;
use agents::bots::work::NewTask;
use agents::bots::{BotInfo, BotPatch, Suggestion};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::Variant;

const ROW: f32 = 40.;

fn tone_mark(tone: Tone, id: SharedString) -> AnyElement {
    match mark(tone) {
        Some(m) => ui::step_mark(m, 14.).into_any_element(),
        None => spinner(id, 13., WORKING).into_any_element(),
    }
}

impl Desktop {
    pub(super) fn manage_activity(&mut self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let suggested = self.agents.bots.suggestions.get(&bot.id).cloned().unwrap_or_default();
        let suggestions = suggested.iter().map(|s| self.suggested_row(bot, s, cx)).collect::<Vec<_>>();
        let (id, on) = (bot.id.clone(), bot.reviews);
        let reviews = cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.manage_save(&id, Some(Group::Activity), BotPatch { reviews: Some(!on), ..Default::default() }, cx);
        });
        let reviews = self.bot_screens.writes.press("", stop(ui::switch("bot-reviews", on)), reviews);
        let stopped = !suggestions.is_empty() || !self.has_tasks(bot);
        div()
            .children(self.machine_note(bot).filter(|_| stopped))
            .when(!suggestions.is_empty(), |d| d.child(part("Suggestions")).children(suggestions))
            .child(part("Recent"))
            .child(self.activity_list(bot, cx))
            .children(self.manage_threads(bot, cx))
            .child(self.manage_library(bot, cx))
            .child(setting("Suggest next steps", Some("Looks over its failed work once a day.".into()), reviews).mt(px(12.)))
    }

    fn activity_list(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let Some(entries) = self.agents.bots.activity.get(&bot.id) else {
            if self.bot_screens.activity_of.failed() {
                return failed_line("Couldn’t load activity.", self.page_retry("activity-retry", cx));
            }
            return line("Loading activity…");
        };
        let lines = all_lines(entries);
        if lines.is_empty() {
            return line("No activity yet");
        }
        let m = &self.bot_screens.manage;
        let count = lines.len();
        let rows = cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
            let keys = &this.bot_screens.manage.activity.keys;
            range.map(|i| keys.row(i, this.activity_row(&lines[i], cx))).collect::<Vec<_>>()
        });
        m.activity.view("bot-activity", count, ROW, &m.wheel, rows)
    }

    fn activity_row(&self, l: &Line, cx: &mut Context<Self>) -> Stateful<Div> {
        let open = l.open.clone();
        let when = age(l.at, now_ms());
        let said = match &l.pr {
            Some((_, n)) => format!("#{n} · {} · {when}", l.word),
            None => format!("{} · {when}", l.word),
        };
        div()
            .id(record(Group::Activity, "event-", &l.id))
            .w_full()
            .h(px(ROW))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .child(div().w(px(16.)).flex_none().flex().justify_center().child(tone_mark(l.tone, format!("activity-spin-{}", l.id).into())))
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(TEXT).child(l.title.clone()))
            .child(div().flex_none().text_size(px(12.)).text_color(TEXT_2).child(said))
            .when(open.is_some(), |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(FILL_2))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_evidence(open.as_ref(), window, cx)))
            })
    }

    fn open_evidence(&mut self, open: Option<&Open>, window: &mut Window, cx: &mut Context<Self>) {
        match open {
            Some(Open::Ticket(id)) => self.show_ticket_on_board(id, window, cx),
            Some(Open::Chat(agent)) => {
                let home =
                    self.shown_bot().is_some_and(|b| !b.terminal_id.is_empty() && self.agents.get(agent).is_some_and(|a| a.terminal_id == b.terminal_id));
                if home { self.change_tab(Tab::Chat, cx) } else { self.focus_agent(agent, window, cx) }
            }
            Some(Open::Log(task)) => self.open_worker_log(task, window, cx),
            None => {}
        }
    }

    /// What failed and why, its evidence, and Ask bot, which makes it a task.
    fn suggested_row(&self, bot: &BotInfo, s: &Suggestion, cx: &mut Context<Self>) -> Stateful<Div> {
        let asked = self.agents.work.creating.as_ref().filter(|c| c.bot == bot.id && c.new.suggestion_id == s.id);
        let failed = asked.and_then(|c| c.failed.as_ref()).map(|f| f.message.clone());
        let sending = asked.is_some() && failed.is_none();
        let (id, suggestion) = (bot.id.clone(), s.clone());
        let ask = small(
            "suggestion-ask",
            Variant::Secondary,
            None,
            if sending {
                "Creating…"
            } else if failed.is_some() {
                "Retry"
            } else {
                "Ask bot"
            },
        );
        let (writes, key) = (&self.bot_screens.writes, format!("suggestion-{}", s.id));
        let ask = if sending || !self.bot_reachable(bot) {
            off(ask)
        } else {
            writes.press(&key, ask, cx.listener(move |this, _: &ClickEvent, window, cx| this.ask_suggested(&id, &suggestion, window, cx)))
        };
        let (id, suggestion) = (bot.id.clone(), s.id.clone());
        let write = Write::new(key.clone(), "dismiss this suggestion", move |out| out.bot_suggestion_dismiss(&id, &suggestion));
        let dismiss = small("suggestion-dismiss", Variant::Ghost, None, writes.label(&key, "Dismiss", "Dismissing…"));
        let dismiss = writes.press(&key, dismiss, cx.listener(move |this, _: &ClickEvent, _, cx| this.write_bot(write.clone(), cx)));
        let open = evidence(s);
        let text = div()
            .id("suggestion")
            .flex_1()
            .min_w(px(180.))
            .child(div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT).child(s.title.clone()))
            .when(!s.why.is_empty(), |d| {
                d.child(div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).line_clamp(2).text_ellipsis().child(s.why.clone()))
            })
            .children(
                failed.map(|why| div().text_size(px(12.)).line_height(px(17.)).text_color(FAILED_TEXT).child(format!("Couldn’t ask {}. {why}", bot.name))),
            )
            .when(open.is_some(), |d| {
                stop(d)
                    .rounded(px(6.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_evidence(open.as_ref(), window, cx)))
            });
        let row = div()
            .px(px(10.))
            .py(px(8.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .hover(|s| s.bg(FILL_1))
            .child(text)
            .child(div().flex().flex_none().gap(px(4.)).child(dismiss).child(ask));
        named(record(Group::Activity, "suggestion-", &s.id), row).children(writes.note(&key))
    }

    /// Makes suggestion `s` a task of `bot`, which opens once pocketd made it. A bot without tasks is told in its chat.
    fn ask_suggested(&mut self, bot: &str, s: &Suggestion, window: &mut Window, cx: &mut Context<Self>) {
        let text = ask_text(s);
        if self.agents.bots.bot(bot).is_some_and(|b| self.has_tasks(b)) {
            let work = &mut self.agents.work;
            match &work.creating {
                Some(c) if c.failed.is_some() && c.new.suggestion_id == s.id => work.retry_create(&self.outbox.local),
                _ => work.create(&self.outbox.local, bot, NewTask { text, suggestion_id: s.id.clone(), ..Default::default() }),
            }
            return cx.notify();
        }
        if self.shown_bot().is_some_and(|b| b.id == bot && self.live_chat(&b).is_some()) {
            self.bot_resend(&text, None, Vec::new(), cx);
            self.outbox.local.bot_suggestion_dismiss(bot, &s.id);
        } else {
            self.bot_screens.chat.input.update(cx, |i, cx| restore(i, text, window, cx));
        }
        self.change_tab(Tab::Chat, cx);
    }
}
