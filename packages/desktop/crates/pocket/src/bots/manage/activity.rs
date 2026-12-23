//! Activity: the way to the bot's threads and library, the next steps a review of its work suggests, and what it did,
//! newest first.

use super::logic::Group;
use super::pages::Page;
use super::{failed_line, line, part, record, setting};
use crate::bots::keys::named;
use crate::bots::panel::logic::{Line, Open, Tone, age, all_lines, ask_text, evidence, mark};
use crate::bots::tab::Tab;
use crate::bots::tasks::{off, small};
use crate::bots::writes::Write;
use crate::desktop::Desktop;
use crate::modals::focus::{filled_stop, restore, stop};
use crate::util::now_ms;
use agents::bots::work::NewTask;
use agents::bots::{BotInfo, BotPatch, Suggestion};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::Variant;

const ROW: f32 = 40.;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Row {
    Open(Page),
    Machine,
    Heading(&'static str),
    Suggestion(String),
    Event { id: String, opens: bool },
    Said(&'static str),
    Failed,
    Reviews,
    Note,
}

fn tone_mark(tone: Tone, id: SharedString) -> AnyElement {
    match mark(tone) {
        Some(m) => ui::step_mark(m, 14.).into_any_element(),
        None => spinner(id, 13., WORKING).into_any_element(),
    }
}

impl Desktop {
    pub(super) fn activity_rows(&self, bot: &BotInfo) -> Vec<Row> {
        let suggested = self.agents.bots.suggestions.get(&bot.id).map(|s| &s[..]).unwrap_or_default();
        let mut rows = Vec::new();
        rows.extend(self.threads_offered(bot).then_some(Row::Open(Page::Threads)));
        rows.push(Row::Open(Page::Library));
        if !suggested.is_empty() {
            rows.push(Row::Heading("Suggestions"));
            rows.extend(self.machine_note(bot).map(|_| Row::Machine));
            rows.extend(suggested.iter().map(|s| Row::Suggestion(s.id.clone())));
        }
        rows.push(Row::Heading("Recent"));
        match self.agents.bots.activity.get(&bot.id) {
            Some(entries) => {
                let events = all_lines(entries);
                if events.is_empty() {
                    rows.push(Row::Said("No activity yet"));
                }
                rows.extend(events.into_iter().map(|l| Row::Event { id: l.id, opens: l.open.is_some() }));
            }
            None if self.bot_screens.activity_of.failed() => rows.push(Row::Failed),
            None => rows.push(Row::Said("Loading activity…")),
        }
        rows.push(Row::Reviews);
        rows.extend(self.group_note(bot, Group::Activity).map(|_| Row::Note));
        rows
    }

    pub(super) fn activity_part(&self, bot: &BotInfo, i: usize, row: &Row, cx: &mut Context<Self>) -> Div {
        match row {
            Row::Open(page) => div().child(self.page_opener(bot, *page, cx)),
            Row::Machine => div().children(self.machine_note(bot)),
            Row::Heading(label) => part(label),
            Row::Suggestion(id) => {
                let suggested = self.agents.bots.suggestions.get(&bot.id).and_then(|all| all.iter().find(|s| s.id == *id));
                div().children(suggested.map(|s| self.suggested_row(bot, s, cx)))
            }
            Row::Event { id, .. } => {
                let event = self.agents.bots.activity.get(&bot.id).and_then(|all| all_lines(all).into_iter().find(|l| l.id == *id));
                div().children(event.map(|l| self.bot_screens.manage.rows.keys.row(i, self.activity_row(i, &l, cx))))
            }
            Row::Said(said) => line(*said),
            Row::Failed => failed_line("Couldn’t load activity.", self.page_retry("activity-retry", cx)),
            Row::Reviews => self.reviews_setting(bot, cx),
            Row::Note => div().children(self.group_note(bot, Group::Activity)),
        }
    }

    fn page_opener(&self, bot: &BotInfo, page: Page, cx: &mut Context<Self>) -> Stateful<Div> {
        let (glyph, note) = match page {
            Page::Threads if self.has_tasks(bot) => ("list-checks", "Earlier goals and hand-offs"),
            Page::Threads => ("list-checks", "Goals and worker conversations"),
            Page::Library => ("image", "Images, links and files from this chat"),
        };
        let text = div()
            .flex_1()
            .min_w_0()
            .child(div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(page.name()))
            .child(div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(note));
        stop(div().id(SharedString::from(format!("manage-open-{}", page.name()))))
            .track_focus(self.bot_screens.manage.pages.opener(page))
            .min_h(px(48.))
            .px(px(10.))
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_2))
            .child(icon(glyph, 16., TEXT))
            .child(text)
            .child(icon("chevron-right", 14., TEXT))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| this.open_page(page, matches!(e, ClickEvent::Keyboard(_)), window, cx)))
    }

    fn reviews_setting(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let (id, on) = (bot.id.clone(), bot.reviews);
        let reviews = cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.manage_save(&id, Some(Group::Activity), BotPatch { reviews: Some(!on), ..Default::default() }, cx);
        });
        let reviews = self.bot_screens.writes.press("", filled_stop(ui::switch("bot-reviews", on)), reviews);
        div().pt(px(12.)).child(setting("Suggest next steps", Some("Looks for ways to fix failed work.".into()), reviews))
    }

    fn activity_row(&self, i: usize, l: &Line, cx: &mut Context<Self>) -> Stateful<Div> {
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
                d.cursor_pointer().hover(|s| s.bg(FILL_2)).on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.bot_screens.manage.rows.keys.go(i);
                    this.open_evidence(open.as_ref(), window, cx)
                }))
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
