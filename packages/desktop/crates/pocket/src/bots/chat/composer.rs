use super::Desktop;
use crate::chat::composer::voice::{self, Target};
use crate::util::now_ms;
use agents::bots::{Bot, Verb, new_id};
use gpui_kit::component::input::Textarea;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// How wide a button in the box is, and how tall one line of it.
const SIDE: f32 = 30.;

fn round(id: impl Into<ElementId>, tip: &'static str) -> Stateful<Div> {
    ui::control(div().id(id))
        .size(px(SIDE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .tooltip(move |window, cx| Tooltip::new(i18n::t(tip)).build(window, cx))
}

fn send(id: SharedString, stops: bool, off: bool) -> Stateful<Div> {
    let sign = if stops { div().size(px(9.)).rounded(px(2.)).bg(ON_TEXT).into_any_element() } else { icon("arrow-up", 15., ON_TEXT).into_any_element() };
    round(id, if stops { "Stop" } else { "Send" })
        .bg(TEXT)
        .child(sign)
        .when(off, |d| d.opacity(0.35))
        .when(!off, |d| d.cursor_pointer().hover(|s| s.opacity(0.85)).active(|s| s.opacity(0.7)))
}

impl Desktop {
    /// The box under `chat`: what is typed goes to the bot, or answers what the chat asks.
    pub(super) fn talk_composer(&mut self, chat: &str, bot: &Bot, thread: &str, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let asks = self.agents.bots.chat(chat).and_then(|c| c.asks(thread));
        let hint = match (asks, thread) {
            (Some(p), _) if !p.questions().is_empty() => i18n::t("Write your answer").to_string(),
            (Some(p), _) if p.feedback => i18n::t("Say what to do instead").to_string(),
            (_, "") => i18n::tf("Message {}", &[&bot.name]),
            _ => i18n::t("Reply in this thread").to_string(),
        };
        let shut = !self.takes_words(bot);
        let working = self.talk_busy(chat);
        let talk = self.talk(chat, window, cx);
        if talk.hint != hint {
            talk.input.update(cx, |s, cx| s.set_placeholder(hint.clone(), window, cx));
            talk.hint = hint;
        }
        let input = talk.input.clone();
        let empty = input.read(cx).value().trim().is_empty();
        let typing = input.read(cx).focus_handle(cx).is_focused(window);
        let target = Target::Prompt(input.clone());
        let host = &self.chats.composer;
        let dictates = host.read(cx).voice.owns(&target);
        let mic = (!shut).then(|| voice::control(host, &host.read(cx).voice, target, format!("talk-mic-{chat}").into(), SIDE, cx.reduce_motion())).flatten();
        let stops = working && empty && !dictates;
        let off = shut || dictates;
        let own = chat.to_string();
        let button = send(format!("talk-send-{chat}").into(), stops, off)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| if stops { this.stop_talk(&own, cx) } else { this.send_talk(&own, window, cx) }));
        // A path here says nothing to a bot on another computer.
        let attach = (!shut && hosts::session::untag(&bot.id).0.is_none()).then(|| {
            let own = chat.to_string();
            round(SharedString::from(format!("talk-attach-{chat}")), "Attach files")
                .bg(FILL_2)
                .cursor_pointer()
                .hover(|s| s.bg(FILL_4))
                .child(icon("plus", 16., TEXT_2))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.attach_to_talk(&own, window, cx)))
        });
        // A thread runs on what it was started with.
        let model = thread.is_empty().then(|| self.bot_model_pill(bot, input.read(cx).focus_handle(cx), cx));
        let field = Textarea::new(&input).appearance(false).disabled(shut).text_size(px(14.5)).line_height(px(20.));
        let attaches = attach.is_some();
        // The field pads its text, more than a line in this box has room for.
        let pill = crate::chat::composer::frame(typing)
            .rounded(px(24.))
            .px(px(9.))
            .py(px(9.))
            .flex_row()
            .items_end()
            .gap(px(8.))
            .children(attach)
            .child(div().flex_1().min_w_0().my(px(-3.)).when(attaches, |d| d.ml(px(-8.))).child(field))
            .child(div().flex_none().flex().items_center().gap(px(6.)).children(model).children(mic).child(button));
        div().flex_none().w_full().px(px(10.)).pb(px(10.)).child(pill)
    }

    /// Writes the paths of the files the user picks in the box of `chat`.
    fn attach_to_talk(&mut self, chat: &str, window: &mut Window, cx: &mut Context<Self>) {
        let chat = chat.to_string();
        self.pick_path(false, window, cx, move |this, paths, window, cx| {
            let input = this.talk(&chat, window, cx).input.clone();
            let said: String = paths.iter().map(|p| format!("`{}` ", p.display())).collect();
            input.update(cx, |s, cx| {
                s.insert(said, window, cx);
                s.focus(window, cx);
            });
        });
    }

    fn takes_words(&self, bot: &Bot) -> bool {
        !bot.paused && self.bot_online(bot) && !self.agents.observe_only()
    }

    /// Sends what is typed in `chat`.
    pub(super) fn send_talk(&mut self, chat: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((bot, thread)) = self.talk_of(chat) else { return };
        let input = self.talk(chat, window, cx).input.clone();
        if self.leave_dictation_in(&input, true, window, cx) {
            return;
        }
        let text = input.read(cx).value().trim().to_string();
        if text.is_empty() || !self.takes_words(&bot) {
            return;
        }
        let id = new_id();
        if self.answer_typed(chat, &thread, &text) {
            self.talk(chat, window, cx).list.set_follow_mode(FollowMode::Tail);
        } else if self.tell_bot(&bot.id, chat, &thread, id.clone(), text, cx) {
            self.talk(chat, window, cx).note_sent(id);
        } else {
            return;
        }
        input.update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    /// Puts `text` in the box of `chat`, to be changed or sent.
    pub(super) fn write_in_talk(&mut self, chat: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.talk(chat, window, cx).input.clone();
        input.update(cx, |s, cx| {
            s.set_value(text.to_string(), window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    /// Answers what `chat` asks with `text`; false when it asks nothing that takes words.
    fn answer_typed(&mut self, chat: &str, thread: &str, text: &str) -> bool {
        let Some(ask) = self.agents.bots.chat(chat).and_then(|c| c.asks(thread)).cloned() else { return false };
        let questions = ask.questions();
        if questions.is_empty() {
            if ask.feedback {
                self.outbox.reply(&ask.request_id, text);
            }
            return ask.feedback;
        }
        let Some(talk) = self.bots.talks.get_mut(chat) else { return false };
        let picks = talk.picks.entry(ask.request_id.clone()).or_default();
        picks.write(&questions, text);
        if let Some(answers) = picks.answers(&questions) {
            self.outbox.answer(&ask.request_id, &answers);
        }
        true
    }

    /// Says `text` as the message `id`, which shows at once.
    pub(super) fn tell_bot(&mut self, bot: &str, chat: &str, thread: &str, id: String, text: String, cx: &mut Context<Self>) -> bool {
        let sent = self.ask_bot(bot, Verb::Send { thread_id: thread.into(), message_id: id.clone(), text: text.clone() }, cx);
        if sent {
            self.agents.bots.sending(chat, thread, &id, &text, now_ms());
            cx.notify();
        }
        sent
    }

    fn stop_talk(&mut self, chat: &str, cx: &mut Context<Self>) {
        if let Some((bot, thread_id)) = self.talk_of(chat) {
            self.ask_bot(&bot.id, Verb::Stop { thread_id }, cx);
        }
    }

    /// Ends the dictation of the chat being typed in without its words, else stops its turn; false when it has neither.
    pub(in crate::bots) fn leave_typed_talk(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let typed = self.bots.talks.iter().find(|(_, t)| t.input.read(cx).focus_handle(cx).is_focused(window));
        let Some((chat, input)) = typed.map(|(chat, t)| (chat.clone(), t.input.clone())) else { return false };
        if self.leave_dictation_in(&input, false, window, cx) {
            return true;
        }
        let busy = self.talk_busy(&chat);
        if busy {
            self.stop_talk(&chat, cx);
        }
        busy
    }
}
