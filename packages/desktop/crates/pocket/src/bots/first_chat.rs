//! A new bot's first chat screen: shown where its Home chat's transcript is while it sets itself up.

pub(crate) mod progress;

use self::progress::{Facts, Step, labels, progress, shows};
use crate::desktop::Desktop;
use crate::util::initials;
use agents::bots::BotError;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;
use theme::*;

const AVATAR: f32 = 72.;

fn step_row(i: usize, label: String, step: Step, moving: bool) -> Div {
    let glyph = match step {
        Step::Waiting => None,
        Step::Busy => ui::indicator(("first-chat-step", i), Some(ui::State::Working)),
        Step::Done => ui::indicator(("first-chat-step", i), Some(ui::State::Done(0, 0))),
        Step::Failed => ui::indicator(("first-chat-step", i), Some(ui::State::Failed)),
    }
    .unwrap_or_else(|| ui::dot(6., TEXT_4).into_any_element());
    let text: AnyElement = match step {
        Step::Busy if moving => ui::sweep(("first-chat-sweep", i), label.into(), TEXT).into_any_element(),
        Step::Busy => div().text_color(TEXT).child(label).into_any_element(),
        Step::Done => div().text_color(TEXT_2).child(label).into_any_element(),
        Step::Waiting => div().text_color(TEXT_4).child(label).into_any_element(),
        Step::Failed => div().text_color(FAILED_TEXT).child(label).into_any_element(),
    };
    div().h(px(28.)).flex().items_center().gap(px(10.)).text_size(px(13.5)).child(div().w(px(14.)).flex().justify_center().child(glyph)).child(text)
}

impl Desktop {
    /// The first chat screen for `bot_id`'s Home tab, shown where the transcript is, or `None` once its first turn has ended (or it is past first run).
    pub(crate) fn first_chat_view(&mut self, bot_id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bot = self.agents.bots.bot(bot_id)?.clone();
        let session = Some(&bot.terminal_id).filter(|t| !t.is_empty()).and_then(|t| self.agents.list.iter().find(|a| &a.terminal_id == t)).cloned();
        let facts = Facts { first_run: bot.first_run, session: session.as_ref(), open_error: self.bot_screens.first_chats.open_error(bot_id) };
        if !shows(&facts) {
            return None;
        }
        let p = progress(&facts);
        let agent = self.agent_name(session.as_ref().map_or("claude", |s| s.provider.as_str()));
        let moving = !(cx.reduce_motion() || self.capturing);
        let busy = p.start == Step::Busy || p.first == Step::Busy;

        let tile = match Some(&bot.avatar).filter(|e| !e.is_empty()) {
            Some(e) => div().size(px(AVATAR)).flex().items_center().justify_center().child(ui::emoji(e, 64.)),
            None => ui::repo_tile(&ui::Mark::Letters(initials(&bot.name)), AVATAR, false),
        };
        let avatar: AnyElement = if busy && moving {
            tile.with_animation(
                "first-chat-pulse",
                Animation::new(Duration::from_millis(1400)).repeat().with_max_fps(20.).with_easing(pulsating_between(0.55, 1.)),
                |d, t| d.opacity(t),
            )
            .into_any_element()
        } else {
            tile.into_any_element()
        };
        let [create, start, first] = labels(&agent);
        let steps = div()
            .flex()
            .flex_col()
            .child(step_row(0, create, p.create, moving))
            .child(step_row(1, start, p.start, moving))
            .child(step_row(2, first, p.first, moving));

        let failure = p.failure.clone().map(|why| {
            let open = self.bot_screens.first_chats.details.contains(bot_id);
            let (toggle_id, retry_id) = (bot.id.clone(), bot.id.clone());
            let details =
                ui::link("first-chat-details", if open { "Hide details" } else { "Details" }).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let d = &mut this.bot_screens.first_chats.details;
                    if !d.remove(&toggle_id) {
                        d.insert(toggle_id.clone());
                    }
                    cx.notify();
                }));
            let retry = ui::button("first-chat-retry", ui::Variant::Primary, None, "Try again")
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.retry_first_chat(&retry_id, cx)));
            div()
                .w_full()
                .p(px(14.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .rounded(px(12.))
                .bg(FAILED_BG)
                .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(FAILED_TEXT).child("Couldn\u{2019}t finish setting up"))
                .when(open, |d| d.child(div().text_size(px(12.)).font_family(MONO).text_color(TEXT_2).child(why)))
                .child(div().flex().items_center().gap(px(12.)).child(retry).child(details))
        });

        Some(
            div()
                .id("first-chat")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(72.))
                .px(px(24.))
                .child(
                    div()
                        .w_full()
                        .max_w(px(420.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(14.))
                        .child(avatar)
                        .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).child(bot.name.clone()))
                        .child(div().text_size(px(13.)).text_color(TEXT_3).child(format!("Your new bot \u{b7} runs your {agent}")))
                        .child(div().mt(px(8.)).child(steps))
                        .children(failure),
                )
                .into_any_element(),
        )
    }

    /// Try again: opens the bot's Home chat once more.
    pub(crate) fn retry_first_chat(&mut self, bot_id: &str, cx: &mut Context<Self>) {
        let request = self.outbox.local.bot_open(bot_id);
        self.bot_screens.first_chats.sent(request, bot_id);
        cx.notify();
    }

    /// Takes pocketd's reply to a Try again; false when it answers something else.
    pub(crate) fn first_chat_reply(&mut self, request: &str, error: Option<&BotError>, cx: &mut Context<Self>) -> bool {
        let taken = self.bot_screens.first_chats.answered(request, error);
        if taken {
            cx.notify();
        }
        taken
    }
}
