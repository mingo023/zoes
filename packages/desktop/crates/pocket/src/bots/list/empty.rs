//! The list with no bot yet: "Your AI teammate", New bot and Browse templates.

use super::{BotList, BotListEvent};
use crate::bots::roster::NewItem;
use gpui_kit::*;

pub(super) fn card(cx: &mut Context<BotList>) -> Div {
    let new = ui::button("bot-list-empty-new", ui::Variant::Primary, Some("plus"), "New bot")
        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BotListEvent::New(NewItem::Bot))));
    let templates = ui::button("bot-list-empty-templates", ui::Variant::Ghost, Some("layout-grid"), "Browse templates")
        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BotListEvent::New(NewItem::Templates))));
    ui::group_box().child(ui::empty_hint("Your AI teammate")).child(div().px(px(8.)).pb(px(8.)).flex().flex_wrap().gap(px(6.)).child(new).child(templates))
}
