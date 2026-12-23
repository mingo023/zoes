//! A permission the bot or one of its workers asks for: the exact command, then Allow, Always for the bot, and Deny.
//! Once answered, the card keeps the command and says what was chosen.

use super::answers::Reply;
use super::cards::{actions, shell, small};
use crate::bots::colors::*;
use crate::bots::tasks::off;
use crate::desktop::Desktop;
use crate::modals::focus::stop;
use agents::Decision;
use agents::bots::BotInfo;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::{MONO, icon};
use ui::Variant;

/// The allow variant pocketd offers on a bot's ask that saves the command to the bot's settings.
const BOT_ALWAYS: &str = "bot-always";

/// What an answered ask says: "once", "always", "denied", or "gone" for one nobody answered in time; an answer not
/// recorded yet reads plainly as answered.
pub(crate) fn chose(answer: &str, bot: &str) -> String {
    match answer {
        "once" => "Allowed once".into(),
        "always" => format!("Always allowed for {bot}"),
        "denied" => "Denied".into(),
        "gone" => "Not answered in time".into(),
        _ => "Answered".into(),
    }
}

fn command(text: &str) -> Div {
    div()
        .w_full()
        .p(px(12.))
        .rounded(px(8.))
        .bg(theme::FILL_2)
        .font_family(MONO)
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(TEXT)
        .child(text.to_string())
}

/// Whether buttons with labels this wide fit side by side in `room`, as `small` and `actions` draw them.
fn fits(room: f32, labels: &[f32]) -> bool {
    labels.iter().map(|w| w + 24.).sum::<f32>() + 6. * labels.len().saturating_sub(1) as f32 <= room
}

/// Measures the room the answers of `request` have, and says so when `labels` don't fit it.
fn fit_probe(request: String, labels: Vec<SharedString>, cx: &mut Context<Desktop>) -> impl IntoElement {
    let this = cx.weak_entity();
    canvas(
        move |bounds, window, cx| {
            let mut style = window.text_style();
            style.font_weight = FontWeight::SEMIBOLD;
            let width = |l: &SharedString| window.text_system().shape_line(l.clone(), px(12.5), &[style.to_run(l.len())], None).width.as_f32();
            let stack = !fits(bounds.size.width.as_f32(), &labels.iter().map(width).collect::<Vec<_>>());
            this.update(cx, |d, cx| {
                let stacked = &mut d.bot_screens.chat.stacked;
                if if stack { stacked.insert(request.clone()) } else { stacked.remove(&request) } {
                    crate::region::notify_after_draw(cx);
                }
            })
            .ok();
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

impl Desktop {
    /// The command and its buttons while the ask is open; Always shows only where pocketd offers it, which it doesn't
    /// for a bot on a linked host or a command no rule can name.
    pub(crate) fn bot_ask_body(&mut self, bot: &BotInfo, key: &str, request: &str, cmd: &str, cx: &mut Context<Self>) -> Div {
        if !self.agents.pending.iter().any(|p| p.request_id == request) {
            return self.bot_receipt(key, &bot.name, cmd, "gone", cx);
        }
        self.permission_form(bot, request, cmd, cx)
    }

    /// The command an open ask would run and the answers to it.
    pub(crate) fn permission_form(&mut self, bot: &BotInfo, request: &str, cmd: &str, cx: &mut Context<Self>) -> Div {
        let form = div().relative().flex().flex_col().gap(px(10.));
        if let Some(said) = self.answer_on_its_way(request) {
            return form.child(command(cmd)).child(said);
        }
        let always = self.agents.pending.iter().find(|p| p.request_id == request).is_some_and(|p| p.options.iter().any(|o| o.id == BOT_ALWAYS));
        let here = self.answerable(request) && self.bot_reachable(bot);
        let answer = |button: Stateful<Div>, reply: Reply| {
            if !here {
                return off(button);
            }
            let request = request.to_string();
            button.on_click(cx.listener(move |this: &mut Desktop, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.bot_reply_to(&request, reply.clone(), cx);
            }))
        };
        let choice = |what: &str, variant, label: String| small(format!("{request}-{what}"), variant, None, label).h(px(32.)).px(px(12.)).rounded(px(16.));
        let allow = answer(choice("allow", Variant::Primary, "Allow".into()), Reply::Decide(Decision::Allow));
        let kept = format!("Always allow for {}", bot.name);
        let labels: Vec<SharedString> = ["Allow".into(), kept.clone().into(), "Deny".into()].into();
        // Its own box, so a long name can wrap once the button has the whole width.
        let saved = always.then(|| {
            let button = crate::bots::tasks::small(SharedString::from(format!("{request}-always")), Variant::Secondary, None, div().min_w_0().child(kept));
            answer(button.h(px(32.)).px(px(12.)).rounded(px(16.)).text_size(px(12.5)), Reply::Option(BOT_ALWAYS))
        });
        let deny = answer(choice("deny", Variant::Ghost, "Deny".into()), Reply::Decide(Decision::Deny));
        let stacked = saved.is_some() && self.bot_screens.chat.stacked.contains(request);
        let answers = match saved {
            // The two answers for this once stay together, and the lasting one goes under them.
            Some(saved) if stacked => {
                let saved = saved.max_w_full().min_w_0().h_auto().min_h(px(32.)).py(px(6.)).whitespace_normal();
                div().flex().flex_col().items_start().gap(px(8.)).child(actions().gap(px(8.)).child(allow).child(deny)).child(saved)
            }
            saved => actions().child(allow).children(saved).child(deny),
        };
        let probe = always.then(|| fit_probe(request.to_string(), labels, cx));
        form.children(probe).child(command(cmd)).children(self.answer_failure(request, cx)).child(answers)
    }

    /// The bot's own ask in its chat: open while pocketd still waits on it, else what was chosen.
    #[expect(clippy::too_many_arguments, reason = "an ask's fields, each drawn once")]
    pub(super) fn bot_ask(&mut self, bot: &BotInfo, id: &str, request: &str, cmd: &str, answer: &str, of: Option<(u32, u32)>, cx: &mut Context<Self>) -> Div {
        let open = answer.is_empty() && self.agents.pending.iter().any(|p| p.request_id == request);
        if !open {
            return self.bot_receipt(id, &bot.name, cmd, if answer.is_empty() { "gone" } else { answer }, cx);
        }
        let count = of.map(|(n, total)| {
            div().h(px(18.)).px(px(7.)).flex().items_center().rounded(px(9.)).bg(FILL_3).text_size(px(11.)).text_color(TEXT_2).child(format!("{n} of {total}"))
        });
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(12.5))
            .text_color(TEXT_2)
            .child(super::pixels::PixelMark::Green.render(SharedString::from(format!("ask-grid-{id}")), true, cx))
            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(bot.name.clone()))
            .child("wants to run")
            .children(count);
        shell().bg(SURFACE_SOLID).child(head).child(self.bot_ask_body(bot, id, request, cmd, cx))
    }

    pub(crate) fn bot_receipt(&self, id: &str, name: &str, cmd: &str, answer: &str, cx: &mut Context<Self>) -> Div {
        let open = self.bot_screens.chat.open.contains(id);
        let key = id.to_owned();
        let (glyph, tint) = match answer {
            "once" | "always" => ("check", SUCCESS_TEXT),
            "denied" => ("x", FAILED_TEXT),
            _ => ("clock", TEXT_2),
        };
        let row = stop(div().id(SharedString::from(format!("receipt-{id}"))))
            .h(px(44.))
            .px(px(14.))
            .rounded(px(11.))
            .flex()
            .items_center()
            .gap(px(10.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_1))
            .child(super::pixels::PixelMark::Green.render("answered-grid", false, cx))
            .child(div().flex_1().min_w_0().truncate().font_family(MONO).text_size(px(12.5)).text_color(TEXT_BODY).child(cmd.to_owned()))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tint)
                    .child(icon(glyph, 14., tint))
                    .child(chose(answer, name)),
            )
            .child(icon(if open { "chevron-up" } else { "chevron-down" }, 13., TEXT_3))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let expanded = &mut this.bot_screens.chat.open;
                if !expanded.remove(&key) {
                    expanded.insert(key.clone());
                }
                cx.notify();
            }));
        div().w_full().border_1().border_color(SEPARATOR).rounded(px(12.)).bg(CARD).child(row).when(open, |d| {
            d.child(
                div()
                    .px(px(10.))
                    .pb(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().px(px(4.)).text_size(px(12.)).text_color(TEXT_2).child(name.to_owned()))
                    .child(command(cmd)),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{chose, fits};

    #[test]
    fn answers_stack_once_they_cannot_share_a_line() {
        let wide = [30., 110., 28.];
        assert!(fits(252., &wide));
        assert!(!fits(251., &wide));
    }

    #[test]
    fn an_answered_ask_says_what_was_chosen() {
        let said: Vec<String> = ["once", "always", "denied", "gone", ""].iter().map(|a| chose(a, "Scout")).collect();
        assert_eq!(said, ["Allowed once", "Always allowed for Scout", "Denied", "Not answered in time", "Answered"]);
    }
}
