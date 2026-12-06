//! A bot row's hover card, hung right of the list: its face, name and what it is doing, the asks waiting on the
//! owner with Review, and Open {name}'s Home.

use super::{BotList, BotListEvent};
use crate::bots::roster::{BotAction, CLOSE, Entry, WAIT, more_asks, needs_heading, shown_asks};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Instant;
use theme::*;

impl BotList {
    /// The pointer entered or left bot `id`'s row.
    pub(super) fn hover_row(&mut self, id: &str, over: bool, cx: &mut Context<Self>) {
        let now = Instant::now();
        if !over {
            self.hover.leave_row(id, now);
            return self.close_later(cx);
        }
        if self.hover.enter_row(id, now) {
            return cx.notify();
        }
        let id = id.to_string();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WAIT).await;
            this.update(cx, |l, cx| {
                if l.hover.waited(&id, Instant::now()) {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The pointer entered or left the shown card.
    fn hover_card(&mut self, over: bool, cx: &mut Context<Self>) {
        self.hover.card(over, Instant::now());
        if !over {
            self.close_later(cx);
        }
    }

    fn close_later(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CLOSE).await;
            this.update(cx, |l, cx| {
                if l.hover.closed(Instant::now()) {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// A press on a row, a card button or a right-click hides the card.
    pub(super) fn press_hover(&mut self, cx: &mut Context<Self>) {
        if self.hover.press() {
            cx.notify();
        }
    }

    /// Shows bot `id`'s card at once, as if the pointer had rested on its row (capture).
    pub(crate) fn show_card(&mut self, id: &str, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.hover.enter_row(id, now);
        self.hover.waited(id, now + WAIT);
        cx.notify();
    }
}

/// The card hung right of its `relative` row, past the list's edge, painted above the panes and kept in the window.
pub(super) fn hung(e: &Entry, cx: &mut Context<BotList>) -> Div {
    let card = card(e, cx).on_hover(cx.listener(|l, over: &bool, _, cx| l.hover_card(*over, cx)));
    div().absolute().top(px(-6.)).right(px(-16.)).child(deferred(anchored().snap_to_window_with_margin(px(8.)).child(card)).with_priority(1))
}

fn card(e: &Entry, cx: &mut Context<BotList>) -> Stateful<Div> {
    let (id, open_id) = (e.id.clone(), SharedString::from(format!("bot-card-open-{}", e.id)));
    let open = ui::button(open_id, ui::Variant::Secondary, Some(BotAction::Open.icon()), format!("Open {}'s Home", e.name)).on_click(cx.listener(
        move |l, _: &ClickEvent, _, cx| {
            l.press_hover(cx);
            cx.emit(BotListEvent::Act(id.clone(), BotAction::Open));
        },
    ));
    let head = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(ui::avatar(&e.face, 22.))
        .child(div().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(e.name.clone()));
    ui::pop(div().id(SharedString::from(format!("bot-card-{}", e.id))))
        .w(px(260.))
        .pt(px(12.))
        .px(px(14.))
        .pb(px(12.))
        .flex()
        .flex_col()
        .text_size(px(12.))
        .text_color(TEXT_2)
        .child(head)
        .child(div().mt(px(4.)).text_color(TEXT_3).child(e.line.clone()))
        .when(!e.asks.is_empty(), |d| d.child(needs(e, cx)))
        .child(div().mt(px(12.)).flex().child(open))
}

/// "N things need you", the first asks, "+N more asks", and Review.
fn needs(e: &Entry, cx: &mut Context<BotList>) -> Div {
    let (shown, more) = shown_asks(&e.asks);
    let asks = shown.iter().map(|a| {
        div()
            .mt(px(6.))
            .flex()
            .flex_col()
            .child(div().text_color(TEXT).child(a.kind.label()))
            .when(!a.text.is_empty(), |d| d.child(div().truncate().text_color(TEXT_3).child(a.text.clone())))
    });
    let id = e.id.clone();
    let review = ui::button(SharedString::from(format!("bot-card-review-{}", e.id)), ui::Variant::Primary, None, "Review").on_click(cx.listener(
        move |l, _: &ClickEvent, _, cx| {
            l.press_hover(cx);
            cx.emit(BotListEvent::Review(id.clone()));
        },
    ));
    div()
        .flex()
        .flex_col()
        .child(div().h(px(0.5)).my(px(10.)).bg(SEPARATOR))
        .child(div().font_weight(FontWeight::MEDIUM).text_color(TEXT).child(needs_heading(e.asks.len())))
        .children(asks)
        .when(more > 0, |d| d.child(div().mt(px(6.)).text_color(TEXT_4).child(more_asks(more))))
        .child(div().mt(px(10.)).flex().child(review))
}
