//! What the main chat and the threads say to each other: a line between the bubbles that opens to the message.

use super::Desktop;
use crate::automations::logic::clock;
use crate::mascot::face;
use agents::bot_chat::{From, Message, Says};
use agents::bots::Bot;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// The widest an opened message gets.
const OPEN: f32 = 600.;

/// A line over what it opens to.
struct Line {
    /// Names it among all the bots' folds.
    key: String,
    lead: AnyElement,
    label: String,
    /// The thread it names, which its title opens.
    thread: Option<(String, String)>,
    at: Option<i64>,
    opens: bool,
}

impl Desktop {
    /// Message `m` of `chat` that passed between a thread and the main chat, or another thread. `inside` is one in an
    /// opened line; `first` is the chat's first held message.
    pub(super) fn relay(&mut self, chat: &str, bot: &Bot, m: &Message, first: bool, inside: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = if m.thread_id.is_empty() || m.from == From::Thread { m.thread_ids.first() } else { Some(&m.thread_id) };
        let thread = id.and_then(|id| self.named_thread(id)).map(|t| (t.thread.id.clone(), t.title()));
        let gone = thread.is_none();
        let glyph = |name: &str| icon(name, 14., TEXT_3).into_any_element();
        let (lead, label, thread, at) = match (m.kind, m.from) {
            (Says::Passed, _) => {
                (glyph("corner-down-right"), i18n::t(if gone { "Passed to a deleted thread" } else { "Passed to" }).into(), thread, Some(m.at))
            }
            (_, From::Main) => (face(16.).into_any_element(), i18n::tf(if first { "{} asked" } else { "{} added" }, &[&bot.name]), None, None),
            (_, From::Thread) => (glyph("conversation"), i18n::t(if gone { "From another thread" } else { "From" }).into(), thread, None),
            _ => (glyph("reply"), i18n::t(if gone { "Answer from a deleted thread" } else { "Answer from" }).into(), thread, Some(m.at)),
        };
        let line = Line { key: format!("{chat}-{}", m.id), lead, label, thread, at, opens: !m.text.is_empty() };
        let body = (line.opens && self.unfolded(&line.key)).then(|| self.relayed_text(chat, m, cx).into_any_element());
        self.line(line, body, inside, cx)
    }

    /// Answers that came one after the other, as one line that opens to a line each.
    pub(super) fn answers(&mut self, chat: &str, bot: &Bot, answers: &[Message], cx: &mut Context<Self>) -> AnyElement {
        let [first, .., last] = answers else { return Empty.into_any_element() };
        let line = Line {
            key: format!("answers-{}", first.id),
            lead: icon("reply", 14., TEXT_3).into_any_element(),
            label: i18n::tf("{} answers from threads", &[&answers.len().to_string()]),
            thread: None,
            at: Some(last.at),
            opens: true,
        };
        let body = self.unfolded(&line.key).then(|| {
            let lines: Vec<AnyElement> = answers.iter().map(|m| self.relay(chat, bot, m, false, true, cx)).collect();
            div().mx(px(-10.)).my(px(-4.)).flex().flex_col().children(lines).into_any_element()
        });
        self.line(line, body, false, cx)
    }

    /// The text of `m` as an opened line shows it.
    pub(super) fn relayed_text(&mut self, chat: &str, m: &Message, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        self.message_text(chat, m, cx).text_size(px(13.5)).line_height(px(20.)).text_color(TEXT_2)
    }

    fn line(&self, l: Line, body: Option<AnyElement>, inside: bool, cx: &mut Context<Self>) -> AnyElement {
        let (key, open) = (l.key.clone(), body.is_some());
        let title = l.thread.map(|(id, title)| {
            div()
                .id(SharedString::from(format!("relay-to-{key}")))
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .text_color(TEXT_2)
                .cursor_pointer()
                .hover(|s| s.text_color(TEXT).underline())
                .child(title)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_thread(&id, window, cx);
                }))
        });
        let chevron = if open { "chevron-up" } else { "chevron-down" };
        let head = div()
            .id(SharedString::from(format!("relay-{key}")))
            .min_w_0()
            .max_w_full()
            .h(px(32.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(7.))
            .rounded(px(10.))
            .text_size(px(12.5))
            .text_color(TEXT_3)
            .child(div().flex_none().child(l.lead))
            .child(div().flex_none().child(l.label))
            .children(title)
            .when(inside, |d| d.child(div().flex_1()))
            .children(l.at.map(|at| div().flex_none().text_size(px(12.)).text_color(TEXT_4).child(clock(at, &chrono::Local))))
            .when(l.opens, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(FILL_1))
                    .child(div().id(SharedString::from(format!("relay-open-{key}"))).flex_none().child(icon(chevron, 13., TEXT_4)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_fold(&key, cx)))
            });
        if inside {
            let body = body.map(|b| div().pl(px(31.)).pr(px(10.)).pb(px(8.)).child(b));
            return div().w_full().min_w_0().flex().flex_col().child(head).children(body).into_any_element();
        }
        let body = body.map(|b| div().w_full().max_w(px(OPEN)).min_w_0().mt(px(4.)).px(px(16.)).py(px(10.)).rounded(px(14.)).bg(FILL_1).child(b));
        div().w_full().flex().flex_col().items_center().child(head).children(body).into_any_element()
    }
}
