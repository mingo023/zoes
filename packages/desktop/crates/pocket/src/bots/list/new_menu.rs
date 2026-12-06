//! The list header's + button and its menu: New bot, Browse templates, and New group once there are two bots.

use super::{BotList, BotListEvent, Menu};
use crate::bots::roster::{NewItem, new_items};
use crate::desktop::chrome::popup_closing;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub(super) fn button(open: bool, bots: usize, cx: &mut Context<BotList>) -> Div {
    let trigger = ui::popover_trigger(
        ui::icon_button("bot-list-new", "plus"),
        open,
        cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(BotListEvent::ToggleMenu(Menu::New))),
    );
    let trigger = crate::sidebar::rail::tipped(trigger, "New bot or group");
    div().relative().child(trigger).when(open, |d| d.child(ui::dropdown_right(30., ui::menu_in("bot-list-new-menu", menu(bots, cx)))))
}

fn menu(bots: usize, cx: &mut Context<BotList>) -> Stateful<Div> {
    let rows: Vec<AnyElement> = new_items(bots)
        .into_iter()
        .flat_map(|item| {
            let id = SharedString::from(format!("bot-list-new-{}", item.label().to_lowercase().replace(' ', "-")));
            let row = ui::menu_row(id, item.icon(), item.label(), None).on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                cx.emit(BotListEvent::New(item));
            }));
            let divider = (item == NewItem::Group).then(|| ui::menu_divider().into_any_element());
            divider.into_iter().chain([row.into_any_element()])
        })
        .collect();
    popup_closing("bot-list-new-popup", 200., cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(BotListEvent::CloseMenus))).children(rows)
}
