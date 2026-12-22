//! Questions keep the last selection on each page until the owner confirms.

use super::answers::Reply;
use super::cards::{shell, small};
use crate::bots::tasks::off;
use crate::bots::writes::CHECKING;
use crate::desktop::Desktop;
use crate::inbox::question::Wizard;
use crate::modals::focus::stop;
use agents::Question;
use agents::bots::BotInfo;
use agents::bots::thread::Kind;
use agents::bots::work::TaskKey;
use agents::delegations::Delegation;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use theme::*;
use ui::Variant;

/// The option key `key` picks on a page of `options`: "1"–"9" the first nine.
pub(crate) fn key_option(key: &str, options: usize) -> Option<usize> {
    key.parse::<usize>().ok().filter(|n| (1..=9).contains(n)).map(|n| n - 1).filter(|&ix| ix < options)
}

/// Each question and what was answered, from the call's result.
pub(crate) fn picks(questions: &[Question], output: &str) -> Vec<(String, String)> {
    let asked: Vec<chat::Question> = questions
        .iter()
        .map(|q| chat::Question {
            header: q.header.clone(),
            question: q.question.clone(),
            options: q.options.iter().map(|o| chat::Choice { label: o.label.clone(), description: o.description.clone() }).collect(),
            multi: q.multi_select,
        })
        .collect();
    chat::answers(&asked, output).into_iter().map(|(q, a)| (q.question.clone(), a)).collect()
}

fn check(on: bool) -> Div {
    let b = div().size(px(15.)).flex_none().flex().items_center().justify_center().rounded(px(4.));
    if on { b.bg(TEXT).child(icon("check", 11., ON_TEXT)) } else { b.border(px(1.5)).border_color(TEXT_3) }
}

fn radio(on: bool) -> Div {
    div()
        .size(px(16.))
        .flex_none()
        .rounded_full()
        .border_1()
        .border_color(if on { TEXT } else { TEXT_3 })
        .flex()
        .items_center()
        .justify_center()
        .when(on, |v| v.bg(TEXT).child(div().size(px(6.)).rounded_full().bg(ON_TEXT)))
}

impl Desktop {
    fn bot_wizard(&mut self, request: &str, questions: usize) -> &mut Wizard {
        self.bot_screens.chat.wizards.entry(request.to_string()).or_insert_with(|| Wizard::new(questions))
    }

    fn bot_pick(&mut self, request: &str, questions: &[Question], option: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.bot_wizard(request, questions.len()).pick(questions, option);
        self.show_typed(request, window, cx);
        self.bot_screens.chat.answered.edited(request);
        cx.notify();
    }

    /// Puts what was typed on the open page in its field.
    fn show_typed(&self, request: &str, window: &mut Window, cx: &mut Context<Self>) {
        let chat = &self.bot_screens.chat;
        let (Some((input, _)), Some(w)) = (chat.typed.get(request), chat.wizards.get(request)) else { return };
        if input.read(cx).value() != w.typed() {
            let text = w.typed().to_string();
            input.update(cx, |s, cx| s.set_value(text, window, cx));
        }
    }

    fn bot_next_page(&mut self, request: &str, questions: &[Question], window: &mut Window, cx: &mut Context<Self>) {
        if let Some((answers, _)) = self.bot_wizard(request, questions.len()).next(questions) {
            self.bot_answer(request, &answers, cx);
        } else {
            self.show_typed(request, window, cx);
        }
        cx.notify();
    }

    /// Whether an answer to `request` would reach who asked.
    pub(super) fn answerable(&self, request: &str) -> bool {
        let Some(p) = self.agents.pending.iter().find(|p| p.request_id == request) else { return false };
        let online = |host: &str| crate::bots::soul::settings::link_word(self.fleet.hosts.links.get(host)) == "Online";
        !self.bot_screens.writes.down() && hosts::session::untag(&p.agent_id).0.is_none_or(online) && !self.asked_offline(p)
    }

    /// Whether `p` belongs to a task of which there is only the copy its offline computer left.
    fn asked_offline(&self, p: &agents::Permission) -> bool {
        let asks = |d: &&Delegation| d.child_id == p.agent_id || d.ask.as_ref().is_some_and(|a| a.request_id == p.request_id);
        self.agents.bots.bots.iter().any(|b| {
            let workers = self.live_chat(b).map(|home| self.agents.bot_delegations(&b.id, &home)).unwrap_or_default();
            let mut asking = workers.into_iter().flatten().filter(asks);
            asking.any(|d| self.agents.work.row(&TaskKey::new(&b.id, &d.bot_task)).is_some_and(|r| r.copy))
        })
    }

    pub(crate) fn bot_answer(&mut self, request: &str, answers: &HashMap<String, String>, cx: &mut Context<Self>) {
        self.bot_reply_to(request, Reply::Answers(answers.clone()), cx);
    }

    /// Sends `reply` to who asked, unless one is on its way.
    pub(super) fn bot_reply_to(&mut self, request: &str, reply: Reply, cx: &mut Context<Self>) {
        if self.answerable(request) && self.bot_screens.chat.answered.send(request, reply.clone()) {
            match reply {
                Reply::Answers(answers) => self.outbox.answer(request, &answers),
                Reply::Decide(d) => self.outbox.resolve(request, d),
                Reply::Option(option) => self.outbox.allow_with(request, option),
            }
        }
        cx.notify();
    }

    pub(crate) fn bot_answer_failed(&mut self, request: &str, reason: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.bot_screens.chat.answered.fail(request, reason) {
            self.show_typed(request, window, cx);
            cx.notify();
        }
    }

    /// What stands in the place of the form while its answer is on its way, or while the link that took it is down.
    pub(super) fn answer_on_its_way(&self, request: &str) -> Option<Div> {
        let answered = &self.bot_screens.chat.answered;
        let said = match (self.answerable(request), answered.contains(request), answered.failure(request)) {
            (true, true, _) => "Sending…",
            (false, true, _) | (false, _, Some(_)) => CHECKING,
            _ => return None,
        };
        Some(div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT_2).child(said))
    }

    /// Why the last answer didn't go through, with the same one to send again.
    pub(super) fn answer_failure(&self, request: &str, cx: &mut Context<Self>) -> Option<Div> {
        let (why, reply) = self.bot_screens.chat.answered.failure(request)?;
        let (id, reply) = (request.to_string(), reply.clone());
        let retry = small(format!("{request}-retry"), Variant::Secondary, None, "Retry")
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.bot_reply_to(&id, reply.clone(), cx)));
        let said = div().flex_1().min_w_0().child(format!("Couldn’t save this answer. {why}"));
        Some(div().flex().items_center().gap(px(8.)).text_size(px(13.)).line_height(px(19.)).text_color(FAILED_TEXT).child(said).child(retry))
    }

    /// Takes words typed into the composer as the answer to the open page of the bot's pending question; true when
    /// there was one to answer.
    pub(super) fn bot_type_answer(&mut self, agent: &str, text: &str, cx: &mut Context<Self>) -> bool {
        let Some(ask) = self.pending_question(agent).filter(|p| !self.bot_screens.chat.answered.contains(&p.request_id)) else { return false };
        let (request, questions) = (ask.request_id.clone(), ask.questions());
        if questions.is_empty() || text.trim().is_empty() {
            return false;
        }
        let wizard = self.bot_wizard(&request, questions.len());
        wizard.type_answer(text.to_string());
        if let Some((answers, _)) = wizard.next(&questions) {
            self.bot_answer(&request, &answers, cx);
        }
        true
    }

    fn bot_skip(&mut self, request: &str, cx: &mut Context<Self>) {
        self.bot_reply_to(request, Reply::Decide(agents::Decision::Deny), cx);
    }

    pub(super) fn pending_question(&self, agent: &str) -> Option<&agents::Permission> {
        self.agents.pending.iter().find(|p| p.agent_id == agent && p.tool_name == "AskUserQuestion" && p.detail.input.get("taskId").is_none())
    }

    pub(super) fn bot_question(&mut self, bot: &BotInfo, id: &str, questions: &[Question], output: &str, open: bool, cx: &mut Context<Self>) -> AnyElement {
        let request = self.live_chat(bot).and_then(|a| self.pending_question(&a)).filter(|p| open && p.questions() == questions).map(|p| p.request_id.clone());
        let latest = self.bot_screens.chat.entries.iter().rev().find(|e| matches!(e.kind, Kind::Question { open: true, .. })).is_some_and(|e| e.id == id);
        if let Some(request) = request.filter(|_| latest) {
            let card = shell().child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .text_color(TEXT_2)
                    .child(super::pixels::PixelMark::Cyan.render(SharedString::from(format!("question-grid-{id}")), true, cx))
                    .child(format!("{} asks", bot.name)),
            );
            let form = self.question_form(&request, questions, cx);
            let (skip, here) = (
                small(format!("{request}-skip"), Variant::Ghost, None, "Cancel"),
                self.answerable(&request) && !self.bot_screens.chat.answered.contains(&request),
            );
            let skip = if here { skip.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.bot_skip(&request, cx))) } else { off(skip) };
            card.child(form).child(div().flex().child(skip)).into_any_element()
        } else {
            self.bot_question_answered(id, questions, output, cx).into_any_element()
        }
    }

    pub(super) fn worker_question(&mut self, d: &Delegation, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ask = self.pending_question(&d.child_id)?;
        let (request, questions) = (ask.request_id.clone(), ask.questions());
        let form = self.question_form(&request, &questions, cx);
        Some(self.task_card(d, cx).child(form).into_any_element())
    }

    /// Leaves the answer being typed, which stays in its field; false when there is none.
    pub(crate) fn leave_answer(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let typing = self.bot_screens.chat.typed.values().any(|(input, _)| input.read(cx).focus_handle(cx).is_focused(window));
        if typing {
            window.focus(&self.root, cx);
        }
        typing
    }

    /// Gives every open question a field to type an answer in; the forms drawn later only read them.
    pub(crate) fn ready_questions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open: Vec<(String, usize)> =
            self.agents.pending.iter().filter(|p| p.tool_name == "AskUserQuestion").map(|p| (p.request_id.clone(), p.questions().len())).collect();
        self.bot_screens.chat.typed.retain(|id, _| open.iter().any(|(o, _)| o == id));
        for (request, questions) in open {
            if self.bot_screens.chat.typed.contains_key(&request) {
                continue;
            }
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Or just type your answer."));
            let id = request.clone();
            let sub = cx.subscribe(&input, move |this, input, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let text = input.read(cx).value().to_string();
                    let w = this.bot_wizard(&id, questions);
                    if w.typed() != text {
                        w.type_answer(text);
                        this.bot_screens.chat.answered.edited(&id);
                    }
                    cx.notify();
                }
            });
            self.bot_screens.chat.typed.insert(request.clone(), (input, sub));
            self.show_typed(&request, window, cx);
        }
    }

    /// The open page of a question: its options, a field for any other answer, and Continue.
    pub(crate) fn question_form(&mut self, request: &str, questions: &[Question], cx: &mut Context<Self>) -> Stateful<Div> {
        let form = div().id(SharedString::from(format!("{request}-ask"))).flex().flex_col().gap(px(8.));
        if let Some(said) = self.answer_on_its_way(request) {
            return form.child(said);
        }
        let typed = self.bot_screens.chat.typed.get(request).is_some_and(|(input, _)| !input.read(cx).value().trim().is_empty());
        let w = self.bot_wizard(request, questions.len());
        let page = w.page();
        let Some(q) = questions.get(page) else { return form };
        let answered = w.has_answer();
        let picked: Vec<_> = (0..q.options.len()).map(|i| !typed && w.is_picked(i)).collect();
        let all: std::rc::Rc<[Question]> = questions.into();
        let last = page + 1 == questions.len();
        let ready = answered && (!last || self.answerable(request));
        let rows = q.options.iter().enumerate().map(|(i, o)| {
            let (id, all) = (request.to_string(), all.clone());
            stop(div().id(SharedString::from(format!("{request}-opt-{page}-{i}"))))
                .min_h(px(36.))
                .px(px(6.))
                .py(px(6.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(8.))
                .cursor_pointer()
                .when(picked[i], |r| r.bg(FILL_2))
                .hover(|s| s.bg(FILL_2))
                .child(if q.multi_select { check(picked[i]) } else { radio(picked[i]) })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(TEXT)
                        .child(o.label.clone())
                        .when(!o.description.trim().is_empty(), |r| {
                            r.child(div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(o.description.clone()))
                        }),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.bot_pick(&id, &all, i, window, cx)))
        });
        let rows: Vec<_> = rows.collect();
        let (id, asked) = (request.to_string(), all.clone());
        let next = small(format!("{request}-next"), Variant::Primary, None, if last { "Continue" } else { "Next" }).h(px(32.)).px(px(12.)).rounded(px(16.));
        let go = cx.listener(move |this, _: &ClickEvent, window, cx| this.bot_next_page(&id, &asked, window, cx));
        let next = if ready { next.on_click(go) } else { off(next) };
        let id = request.to_string();
        let back = (page > 0).then(|| {
            small(format!("{request}-back"), Variant::Secondary, None, "Back").h(px(32.)).rounded(px(16.)).on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| {
                    if let Some(w) = this.bot_screens.chat.wizards.get_mut(&id) {
                        w.back();
                    }
                    this.show_typed(&id, window, cx);
                    cx.notify()
                },
            ))
        });
        let field = self.bot_screens.chat.typed.get(request).map(|(input, _)| {
            ui::field_box()
                .id(("ask-response", page))
                .flex_1()
                .min_w(px(160.))
                .h(px(34.))
                .px(px(10.))
                .flex()
                .items_center()
                .child(Input::new(input).appearance(false).p_0().text_size(px(13.)))
        });
        let count = (questions.len() > 1).then(|| div().text_size(px(12.)).text_color(TEXT_2).child(format!("{} of {}", page + 1, questions.len())));
        let foot = div().flex().flex_wrap().items_center().gap(px(8.)).children(back).children(field).child(next).children(count);
        let focus = self.bot_screens.chat.question_focus.clone();
        let (id, asked, options) = (request.to_string(), all.clone(), q.options.len());
        let keys = cx.listener(move |this: &mut Desktop, e: &KeyDownEvent, window, cx| {
            let typing = this.bot_screens.chat.typed.get(&id).is_some_and(|(input, _)| input.read(cx).focus_handle(cx).is_focused(window));
            if e.keystroke.modifiers.modified() || typing {
                return;
            }
            if let Some(i) = key_option(&e.keystroke.key, options) {
                this.bot_pick(&id, &asked, i, window, cx);
                cx.stop_propagation();
            }
        });
        let held = focus.clone();
        let list = div().id("options").track_focus(&focus).on_click(move |_, window, cx| window.focus(&held, cx)).flex().flex_col().children(rows);
        form.on_key_down(keys)
            .child(
                div()
                    .id(("ask-question", page))
                    .text_size(px(15.))
                    .line_height(px(21.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(TEXT)
                    .child(q.question.clone()),
            )
            .child(list)
            .children(self.answer_failure(request, cx))
            .child(foot)
    }

    pub(super) fn bot_question_answered(&mut self, id: &str, questions: &[Question], output: &str, cx: &mut Context<Self>) -> Div {
        let picks = picks(questions, output);
        let skipped = picks.is_empty();
        let first = questions.first().map(|q| q.question.clone()).unwrap_or_default();
        let open = self.bot_screens.chat.open.contains(id);
        let key = id.to_string();
        let summary = if picks.len() == 1 {
            picks[0].1.clone()
        } else if skipped {
            "Skipped".to_string()
        } else {
            format!("{} answers", picks.len())
        };
        let lines = picks.into_iter().map(|(q, a)| {
            div().flex().flex_col().gap(px(2.)).when(questions.len() > 1, |d| d.child(div().text_size(px(12.)).text_color(TEXT_3).child(q))).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(TEXT)
                    .child(icon("check", 13., SUCCESS_TEXT))
                    .child(a),
            )
        });
        let head = stop(div().id(SharedString::from(format!("answer-{id}"))))
            .h(px(42.))
            .px(px(14.))
            .rounded(px(11.))
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_1))
            .child(super::pixels::PixelMark::Cyan.render("answered-grid", false, cx))
            .child(div().min_w_0().flex_1().truncate().text_size(px(13.)).text_color(TEXT_BODY).child(first.clone()))
            .child(div().max_w(relative(0.45)).truncate().text_size(px(12.5)).text_color(if skipped { TEXT_2 } else { SUCCESS_TEXT }).child(summary))
            .child(icon(if open { "chevron-up" } else { "chevron-down" }, 13., TEXT_3))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let expanded = &mut this.bot_screens.chat.open;
                if !expanded.remove(&key) {
                    expanded.insert(key.clone());
                }
                cx.notify();
            }));
        div().w_full().rounded(px(12.)).bg(FILL_1).border_1().border_color(SEPARATOR).child(head).when(open, |d| {
            d.child(
                div()
                    .px(px(14.))
                    .pb(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .when(questions.len() == 1 || skipped, |c| c.child(self.bot_card_text(&format!("{id}-q"), &first, cx)))
                    .children(lines.collect::<Vec<_>>()),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{key_option, picks};
    use crate::inbox::question::Wizard;
    use agents::Choice;
    use agents::Question;

    fn q(text: &str, options: &[(&str, &str)], multi_select: bool) -> Question {
        let options = options.iter().map(|(l, d)| Choice { label: l.to_string(), description: d.to_string() }).collect();
        Question { question: text.into(), header: String::new(), options, multi_select }
    }

    #[test]
    fn single_choice_is_replaceable_until_continue() {
        let questions = [q("Which?", &[("One", ""), ("Two", "")], false)];
        let mut w = Wizard::new(1);
        assert!(!w.has_answer());
        w.pick(&questions, 0);
        w.pick(&questions, 1);
        assert!(!w.is_picked(0) && w.is_picked(1));
        assert_eq!(w.next(&questions).unwrap().0["Which?"], "Two");
    }

    #[test]
    fn keys_one_to_nine_pick_the_options_the_page_has() {
        assert_eq!((key_option("1", 3), key_option("3", 3), key_option("4", 3)), (Some(0), Some(2), None));
        assert_eq!((key_option("0", 9), key_option("9", 9), key_option("a", 9)), (None, Some(8), None));
    }

    #[test]
    fn paging_answers_each_question_and_the_answered_card_reads_the_picks_back() {
        let qs = [q("Which suites?", &[("Web", ""), ("iOS", ""), ("Go", "")], true), q("Where?", &[("main", ""), ("release", "")], false)];
        let mut w = Wizard::new(2);
        assert!(!w.pick(&qs, 0));
        assert!(!w.pick(&qs, 2));
        assert_eq!(w.next(&qs), None);
        assert_eq!(w.page(), 1);
        assert!(w.pick(&qs, 1), "a single pick moves on");
        let (answers, _) = w.next(&qs).unwrap();
        assert_eq!((answers["Which suites?"].as_str(), answers["Where?"].as_str()), ("Web, Go", "release"));
        let out = r#"User has answered your questions: "Which suites?"="Web, Go", "Where?"="release". You can now continue."#;
        assert_eq!(picks(&qs, out), [("Which suites?".to_string(), "Web, Go".to_string()), ("Where?".to_string(), "release".to_string())]);
    }
}
