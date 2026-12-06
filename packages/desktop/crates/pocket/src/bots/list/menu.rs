//! The right-click menus of a bot's row (Rename…, Bot settings…, Pause/Resume, Delete bot) and a group's row
//! (Rename…, Save as template…, Delete group), opened at the pointer as the Projects sidebar's row menus are.

use super::{BotList, BotListEvent};
use crate::bots::roster::{BotAction, GroupAction, bot_actions, group_actions};
use gpui_kit::*;

/// `rows` in a menu at `at`, shut by a press outside it.
fn at_pointer(id: &'static str, at: Point<Pixels>, rows: Vec<AnyElement>, cx: &mut Context<BotList>) -> AnyElement {
    let pop = ui::menu_in(
        "bot-list-menu-in",
        ui::pop(div().id(id))
            .w(px(210.))
            .p(px(6.))
            .flex()
            .flex_col()
            .occlude()
            .on_mouse_down_out(cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(BotListEvent::CloseMenus)))
            .children(rows),
    );
    deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(pop)).with_priority(1).into_any_element()
}

pub(super) fn bot_menu(bot: &str, at: Point<Pixels>, paused: bool, cx: &mut Context<BotList>) -> AnyElement {
    let rows = bot_actions(paused)
        .into_iter()
        .enumerate()
        .flat_map(|(i, action)| {
            let row = if action == BotAction::Delete {
                ui::danger_row(("bot-menu", i), action.icon(), action.label())
            } else {
                ui::menu_row(("bot-menu", i), action.icon(), action.label(), None)
            };
            let bot = bot.to_string();
            let row = row.on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                cx.emit(BotListEvent::Act(bot.clone(), action));
            }));
            let divider = (action == BotAction::Delete).then(|| ui::menu_divider().into_any_element());
            divider.into_iter().chain([row.into_any_element()])
        })
        .collect();
    at_pointer("bot-menu", at, rows, cx)
}

pub(super) fn group_menu(group: &str, at: Point<Pixels>, cx: &mut Context<BotList>) -> AnyElement {
    let rows = group_actions()
        .into_iter()
        .enumerate()
        .flat_map(|(i, action)| {
            let row = if action == GroupAction::Delete {
                ui::danger_row(("bot-group-menu", i), action.icon(), action.label())
            } else {
                ui::menu_row(("bot-group-menu", i), action.icon(), action.label(), None)
            };
            let group = group.to_string();
            let row = row.on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                cx.emit(BotListEvent::GroupAct(group.clone(), action));
            }));
            let divider = (action == GroupAction::Delete).then(|| ui::menu_divider().into_any_element());
            divider.into_iter().chain([row.into_any_element()])
        })
        .collect();
    at_pointer("bot-group-menu", at, rows, cx)
}
