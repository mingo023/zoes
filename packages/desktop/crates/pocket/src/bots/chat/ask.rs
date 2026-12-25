use super::Desktop;
use super::bubble::{Near, act, theirs};
use crate::bots::fold::Fold;
use crate::bots::page::small;
use agents::bot_chat::{Answer, Message, answers_at_once};
use agents::{Decision, Permission, Question};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// An option's letter: A, B, C.
fn letter(i: usize, on: bool) -> Div {
    let name = char::from(b'A' + (i % 26) as u8).to_string();
    tile(on).font_family(MONO).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).child(name)
}

fn tile(on: bool) -> Div {
    div()
        .size(px(22.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .map(|d| if on { d.bg(SUCCESS).text_color(ON_TEXT) } else { d.bg(FILL_3).text_color(TEXT_2) })
}

impl Desktop {
    /// What a chat's agent asks, or how that was answered. The main chat names the thread that asks.
    pub(super) fn ask_card(&self, chat: &str, thread: &str, m: &Message, near: Near, cx: &mut Context<Self>) -> AnyElement {
        let Some(ask) = &m.ask else { return Empty.into_any_element() };
        let from = (thread.is_empty() && !m.thread_id.is_empty()).then(|| self.thread_link(&m.thread_id, m, cx)).flatten();
        let card = theirs(near).w_full().max_w(px(440.)).px(px(14.)).py(px(12.)).flex().flex_col().gap(px(8.)).children(from);
        let questions = ask.questions();
        match (questions.is_empty(), m.closed) {
            (true, true) => allowed(ask, m.answer.as_ref()).into_any_element(),
            (true, false) => self.permission(card, chat, ask, cx).into_any_element(),
            (false, true) => card.children(questions.iter().map(|q| answered(q, m.answer.as_ref()))).into_any_element(),
            (false, false) => self.questions(card, chat, thread, m, ask, &questions, cx).into_any_element(),
        }
    }

    fn permission(&self, card: Div, chat: &str, ask: &Permission, cx: &mut Context<Self>) -> Div {
        let (verb, what) = what_of(ask);
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(TEXT)
            .child(icon("shield", 15., WAITING_TEXT))
            .child(verb);
        // The main chat and the thread each fold their own.
        let fold = Fold { id: format!("ask-{chat}-{}", ask.request_id), text: &what, cols: 52, line: 18., ink: TEXT_2 };
        let body = div()
            .px(px(10.))
            .py(px(8.))
            .rounded(px(9.))
            .bg(FILL_2)
            .overflow_hidden()
            .font_family(code_font())
            .text_size(px(12.5))
            .line_height(px(18.))
            .text_color(TEXT)
            .child(self.folded(fold, what.clone(), cx));
        let button = |key: &str, v, label: &str| {
            let label = div().min_w_0().truncate().child(label.to_string());
            small(SharedString::from(format!("ask-{key}-{}", ask.request_id)), v, label).max_w_full()
        };
        let answer = |decision: Decision| {
            let id = ask.request_id.clone();
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.outbox.resolve(&id, decision);
                cx.notify();
            })
        };
        let (allow, deny) = (answer(Decision::Allow), answer(Decision::Deny));
        let always: Vec<_> = ask
            .options
            .iter()
            .map(|o| {
                let (id, option) = (ask.request_id.clone(), o.id.clone());
                button(&o.id, ui::Variant::Secondary, &o.label).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.outbox.allow_with(&id, &option);
                    cx.notify();
                }))
            })
            .collect();
        let buttons = div()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .child(button("allow", ui::Variant::Primary, i18n::t("Allow")).on_click(allow))
            .children(always)
            .child(button("deny", ui::Variant::Ghost, i18n::t("Deny")).on_click(deny));
        card.child(head).child(body).when(!self.agents.observe_only(), |d| d.child(buttons))
    }

    #[expect(clippy::too_many_arguments, reason = "the ask and the chat it is drawn in")]
    fn questions(&self, card: Div, chat: &str, thread: &str, m: &Message, ask: &Permission, questions: &[Question], cx: &mut Context<Self>) -> Div {
        let elsewhere = thread != m.thread_id;
        let picks = self.bots.talks.get(chat).and_then(|t| t.picks.get(&ask.request_id));
        let ready = picks.and_then(|p| p.answers(questions));
        let asked = questions.iter().enumerate().map(|(at, q)| {
            let options = q.options.iter().enumerate().map(|(i, o)| {
                let on = picks.is_some_and(|p| p.has(at, &o.label));
                let (chat, request, label) = (chat.to_string(), ask.clone(), o.label.clone());
                option(SharedString::from(format!("pick-{}-{at}-{i}", ask.request_id)), letter(i, on), &o.label, &o.description)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_answer(&chat, &request, at, &label, cx)))
            });
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(asks(q, TEXT))
                .when(q.multi_select, |d| d.child(div().text_size(px(12.)).text_color(TEXT_3).child(i18n::t("Select one or more."))))
                .child(div().mx(px(-8.)).flex().flex_col().children(options))
        });
        let write = elsewhere.then(|| {
            let thread = m.thread_id.clone();
            let row =
                option(SharedString::from(format!("write-{}", ask.request_id)), tile(false).child(icon("pencil", 12., TEXT_2)), i18n::t("Write an answer"), "");
            div().mx(px(-8.)).mt(px(-8.)).child(row.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_thread(&thread, window, cx))))
        });
        let send = (!answers_at_once(questions) && !self.agents.observe_only()).then(|| {
            let id = ask.request_id.clone();
            let blocked = ready.is_none();
            small(SharedString::from(format!("answer-{id}")), ui::Variant::Primary, i18n::t("Answer"))
                .when(blocked, |b| b.opacity(0.35).cursor_default())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(answers) = &ready {
                        this.outbox.answer(&id, answers);
                        cx.notify();
                    }
                }))
        });
        card.children(asked.collect::<Vec<_>>()).children(write).children(send.map(|b| div().flex().child(b)))
    }

    /// Picks `label` for the question `at` of `ask`, which answers it when that is all it asks.
    fn pick_answer(&mut self, chat: &str, ask: &Permission, at: usize, label: &str, cx: &mut Context<Self>) {
        if self.agents.observe_only() {
            return;
        }
        let questions = ask.questions();
        let Some(talk) = self.bots.talks.get_mut(chat) else { return };
        let picks = talk.picks.entry(ask.request_id.clone()).or_default();
        picks.pick(&questions, at, label);
        if answers_at_once(&questions)
            && let Some(answers) = picks.answers(&questions)
        {
            self.outbox.answer(&ask.request_id, &answers);
        }
        cx.notify();
    }
}

fn asks(q: &Question, ink: Token) -> Div {
    div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(q.question.clone())
}

fn option(id: SharedString, lead: Div, label: &str, hint: &str) -> Stateful<Div> {
    let hint = (!hint.is_empty()).then(|| div().text_size(px(12.)).line_height(px(16.)).text_color(TEXT_3).child(hint.to_string()));
    div().id(id).px(px(8.)).py(px(7.)).flex().items_start().gap(px(10.)).rounded(px(12.)).cursor_pointer().hover(|s| s.bg(FILL_2)).child(lead).child(
        div()
            .flex_1()
            .min_w_0()
            .pt(px(1.5))
            .flex()
            .flex_col()
            .child(div().text_size(px(14.)).line_height(px(19.)).text_color(TEXT).child(label.to_string()))
            .children(hint),
    )
}

/// A question that is over, over the answer it got.
fn answered(q: &Question, answer: Option<&Answer>) -> Div {
    let said = answer.and_then(|a| a.answers.get(&q.question));
    let (lead, text) = match said {
        Some(said) => match q.options.iter().position(|o| o.label == *said) {
            Some(i) => (letter(i, true), said.clone()),
            None => (tile(false).child(icon("pencil", 12., TEXT_2)), said.clone()),
        },
        None => (tile(false).child(icon("minus", 12., TEXT_3)), i18n::t("Not answered").to_string()),
    };
    let ink = if said.is_some() { TEXT } else { TEXT_3 };
    div()
        .flex()
        .flex_col()
        .gap(px(7.))
        .child(asks(q, TEXT_3).font_weight(FontWeight::MEDIUM))
        .child(div().flex().items_center().gap(px(10.)).text_size(px(14.)).text_color(ink).child(lead).child(div().min_w_0().child(text)))
}

/// "You allowed `pnpm test`".
fn allowed(ask: &Permission, answer: Option<&Answer>) -> Div {
    let (glyph, said) = match answer.map(|a| a.decision.as_str()) {
        Some("allow") => ("circle-check", i18n::t("You allowed")),
        Some(_) => ("circle-x", i18n::t("You refused")),
        None => ("clock", i18n::t("No longer needed:")),
    };
    let what = div().min_w_0().truncate().font_family(code_font()).text_size(px(12.)).child(what_of(ask).1);
    act(glyph, TEXT_3).child(div().flex_none().child(said)).child(what)
}

/// "Run a command", and the command.
fn what_of(ask: &Permission) -> (&'static str, String) {
    let title = match ask.detail.kind.as_str() {
        "shell" => i18n::t("Run a command"),
        "read" => i18n::t("Read a file"),
        "edit" | "write" => i18n::t("Edit a file"),
        "search" => i18n::t("Search"),
        "task" => i18n::t("Start an agent"),
        _ => i18n::t("Use a tool"),
    };
    (title, ask.parts().1)
}
