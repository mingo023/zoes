//! A bot's row (face and mark, name, age, second line, fold), the rows its fold holds, and a group's row.

use super::{BotList, BotListEvent, Menu};
use crate::bots::roster::{Chat, Entry, GroupRow};
use crate::desktop::chrome::state;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// The bot's face with its mark on the corner: how many asks wait on the owner, else its status glyph.
fn face(e: &Entry) -> Div {
    let mark = if e.asks.is_empty() {
        ui::indicator(SharedString::from(format!("bot-mark-{}", e.id)), e.status.map(|s| state(s, 0, 0)))
            .map(|glyph| div().absolute().bottom(px(-3.)).right(px(-3.)).child(glyph).into_any_element())
    } else {
        Some(ui::count_badge(e.asks.len()).top(px(-5.)).right(px(-6.)).into_any_element())
    };
    div().relative().flex_none().child(ui::avatar(&e.face, 18.)).children(mark)
}

/// `rename` is the field while the bot's name is being edited in place.
pub(super) fn bot_row(e: &Entry, selected: bool, open: bool, now: i64, rename: Option<&Entity<InputState>>, cx: &mut Context<BotList>) -> Stateful<Div> {
    let (id, fold, hover, menu) = (e.id.clone(), e.id.clone(), e.id.clone(), e.id.clone());
    let renaming = rename.is_some();
    let chevron = ui::chevron(SharedString::from(format!("bot-fold-{}", e.id)), open).on_click(cx.listener(move |list, _: &ClickEvent, _, cx| {
        cx.stop_propagation();
        list.toggle_fold(&fold, cx);
    }));
    let name = match rename {
        Some(input) => Input::new(input).appearance(false).p_0().text_size(px(13.)).into_any_element(),
        None => div().min_w_0().truncate().text_color(TEXT).font_weight(FontWeight::MEDIUM).child(e.name.clone()).into_any_element(),
    };
    let lead = div().min_w_0().flex().items_center().gap(px(6.)).child(chevron).child(face(e)).child(name);
    let when = crate::util::ago(e.since, now);
    ui::session_row(SharedString::from(format!("bot-row-{}", e.id)), selected, lead, when, e.line.clone(), None, None, e.status.map(|s| state(s, 0, 0)), false)
        .on_hover(cx.listener(move |list, over: &bool, _, cx| list.hover_row(&hover, *over, cx)))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |list, ev: &MouseDownEvent, _, cx| {
                list.press_hover(cx);
                cx.emit(BotListEvent::ToggleMenu(Menu::Bot { id: menu.clone(), at: ev.position }));
            }),
        )
        .on_click(cx.listener(move |list, _: &ClickEvent, _, cx| {
            list.press_hover(cx);
            if !renaming {
                cx.emit(BotListEvent::Open(id.clone()));
            }
        }))
}

/// A row in a bot's fold: its Home row selects the bot; any other opens that session.
pub(super) fn chat_row(bot: &str, c: &Chat, home: bool, cx: &mut Context<BotList>) -> Stateful<Div> {
    let ev = if home { BotListEvent::Open(bot.to_string()) } else { BotListEvent::OpenChat(c.agent.clone()) };
    let mark = ui::indicator(SharedString::from(format!("bot-chat-mark-{}", c.agent)), c.status.map(|s| state(s, 0, 0)));
    ui::tree_row(SharedString::from(format!("bot-chat-{}", c.agent)), c.title.clone(), false, false, c.depth + 1, false, false, None)
        .children(mark)
        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(ev.clone())))
}

/// A group's row; `open` while a group with no lead shows its members under it, `rename` the field while its name is
/// being edited in place.
pub(super) fn group_row(g: &GroupRow, open: bool, rename: Option<&Entity<InputState>>, cx: &mut Context<BotList>) -> Stateful<Div> {
    let (id, menu) = (g.id.clone(), g.id.clone());
    let row_id = SharedString::from(format!("bot-group-{}", g.id));
    let row = match rename {
        Some(input) => ui::nav_row_with(row_id, "people", Input::new(input).appearance(false).p_0().text_size(px(13.)).into_any_element(), false),
        None => {
            let faces = div().flex().items_center().children(g.faces.iter().enumerate().map(|(i, f)| ui::avatar(f, 16.).when(i > 0, |d| d.ml(px(-5.)))));
            let chevron = g.lead.is_none().then(|| ui::chevron(SharedString::from(format!("bot-group-fold-{}", g.id)), open));
            ui::nav_row(row_id, "people", &g.name, false)
                .child(div().ml_auto().flex().items_center().gap(px(6.)).child(faces).child(ui::group_count(g.members)).children(chevron))
        }
    };
    let renaming = rename.is_some();
    row.on_mouse_down(
        MouseButton::Right,
        cx.listener(move |_, ev: &MouseDownEvent, _, cx| cx.emit(BotListEvent::ToggleMenu(Menu::Group { id: menu.clone(), at: ev.position }))),
    )
    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
        if !renaming {
            cx.emit(BotListEvent::OpenGroup(id.clone()));
        }
    }))
}

/// A member under an unfolded group with no lead: picking it selects that bot.
pub(super) fn member_row(group: &str, bot: &str, name: &str, cx: &mut Context<BotList>) -> Stateful<Div> {
    let ev = BotListEvent::Open(bot.to_string());
    ui::tree_row(SharedString::from(format!("bot-group-member-{group}-{bot}")), name.to_string(), false, false, 1, false, false, None)
        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(ev.clone())))
}
