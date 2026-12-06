//! A bot's row (face and mark, name, age, second line, fold), the rows its fold holds, and a group's row.

use super::{BotList, BotListEvent, Menu};
use crate::bots::roster::{Chat, Entry, GroupRow};
use crate::desktop::chrome::state;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// Whether a bot's face is initials, drawn on a disc, rather than an emoji drawn as its picture.
fn is_initials(face: &str) -> bool {
    face.chars().all(char::is_alphanumeric)
}

/// A bot's face `size` px across: its initials on a disc that `disc` styles, else its emoji's picture (as the new
/// group's chips draw it) centred in a slot as wide, so every face takes the same room.
fn picture(face: &str, size: f32, disc: impl FnOnce(Div) -> Div) -> AnyElement {
    if is_initials(face) {
        disc(ui::avatar(face, size)).into_any_element()
    } else {
        div().size(px(size)).flex_none().flex().items_center().justify_center().child(ui::emoji(face, 16.)).into_any_element()
    }
}

/// Bot `bot`'s face among the list's `entries`; none while it is missing.
pub(super) fn face_of<'a>(entries: &'a [Entry], bot: &str) -> &'a str {
    entries.iter().find(|e| e.id == bot).map_or("", |e| e.face.as_str())
}

/// The bot's face with its mark on the corner: how many asks wait on the owner, else its status glyph on a disc of
/// the sidebar's fill.
fn face(e: &Entry) -> Div {
    let mark = if e.asks.is_empty() {
        ui::indicator(SharedString::from(format!("bot-mark-{}", e.id)), e.status.map(|s| state(s, 0, 0)))
            .map(|glyph| div().absolute().bottom(px(-5.)).right(px(-9.)).p(px(1.)).rounded_full().bg(SIDE).child(glyph).into_any_element())
    } else {
        Some(ui::count_badge(e.asks.len()).top(px(-6.)).right(px(-9.)).min_w(px(14.)).h(px(14.)).px(px(3.)).text_size(px(9.)).into_any_element())
    };
    div().relative().flex_none().mr(px(6.)).child(picture(&e.face, 20., |d| d)).children(mark)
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
        Some(input) => Input::new(input).appearance(false).p_0().text_size(px(14.)).into_any_element(),
        None => e.name.clone().into_any_element(),
    };
    // A session title's face; while renamed the box stretches, as the sidebar's rename row does, so the field shows.
    let name = div().min_w_0().truncate().when(renaming, |d| d.flex_1()).text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(name);
    let lead = div().flex_1().min_w_0().flex().items_center().gap(px(6.)).child(chevron).child(face(e)).child(name);
    let when = crate::util::ago(e.since, now);
    ui::bot_row(SharedString::from(format!("bot-row-{}", e.id)), selected, lead, when, e.line.clone(), e.status.map(|s| state(s, 0, 0)))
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
    let glyph = if home { "bot" } else { "conversation" };
    ui::worktree_row(SharedString::from(format!("bot-chat-{}", c.agent)), glyph, c.title.clone(), false, mark)
        .pl(px(16. + c.depth as f32 * 16.))
        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(ev.clone())))
}

/// A group's row; `open` while it shows its members under it, `rename` the field while its name is being edited in
/// place.
pub(super) fn group_row(g: &GroupRow, open: bool, rename: Option<&Entity<InputState>>, cx: &mut Context<BotList>) -> Stateful<Div> {
    let (id, fold, menu) = (g.id.clone(), g.id.clone(), g.id.clone());
    let row_id = SharedString::from(format!("bot-group-{}", g.id));
    let row = match rename {
        Some(input) => ui::nav_row_with(row_id, "people", Input::new(input).appearance(false).p_0().text_size(px(13.)).into_any_element(), false),
        None => {
            // The app's stack of faces (the delegated capsule's): each overlaps the last, cut out of the group box's fill,
            // and an initials face shows its first letter only, so neighbours never read as one word.
            let faces = div().flex().items_center().children(g.faces.iter().enumerate().map(|(i, f)| {
                let face = if is_initials(f) { f.chars().take(1).collect::<String>() } else { f.clone() };
                div().flex_none().when(i > 0, |d| d.ml(px(-5.))).child(picture(&face, 20., |d| d.text_size(px(10.)).border_2().border_color(FILL_1)))
            }));
            // The fold's chevron leads the row, in the slot and size a bot row's takes; its own click folds the group
            // without opening it as well.
            let chevron =
                ui::chevron(SharedString::from(format!("bot-group-fold-{}", g.id)), open).on_click(cx.listener(move |list, _: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    list.toggle_fold(&fold, cx);
                }));
            ui::nav_row_led(row_id, Some(chevron.into_any_element()), "people", g.name.clone(), false)
                .child(div().ml_auto().flex().items_center().gap(px(6.)).child(faces).child(ui::group_count(g.members)))
        }
    };
    let renaming = rename.is_some();
    // A sidebar row pads its left less than a session card does, so the row takes the card's padding instead: the
    // group's chevron then sits in the same column as the bot rows' chevrons under it.
    let row = row.pl(px(10.));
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

/// A member under an unfolded group, marked with its `face`: picking it selects that bot.
pub(super) fn member_row(group: &str, bot: &str, name: &str, face: &str, cx: &mut Context<BotList>) -> Stateful<Div> {
    let ev = BotListEvent::Open(bot.to_string());
    // The group's own face stack's rule: an initials face shows its first letter only, at the text size a face this
    // small takes elsewhere (the new group's chips), so two letters never spill out of the disc. An emoji is left alone.
    let face = if is_initials(face) { face.chars().take(1).collect::<String>() } else { face.to_string() };
    let mark = picture(&face, 16., |d| d.text_size(px(8.)));
    ui::worktree_row(SharedString::from(format!("bot-group-member-{group}-{bot}")), "bot", name.to_string(), false, Some(mark))
        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(ev.clone())))
}

#[cfg(test)]
mod tests {
    use super::{face_of, is_initials};
    use crate::bots::roster::Entry;

    fn bot(id: &str, face: &str) -> Entry {
        Entry {
            id: id.into(),
            name: id.into(),
            face: face.into(),
            paused: false,
            status: None,
            line: String::new(),
            since: 0,
            asks: Vec::new(),
            home: None,
            chats: Vec::new(),
        }
    }

    #[test]
    fn a_face_of_letters_is_drawn_as_initials_and_an_emoji_as_its_picture() {
        assert!(is_initials("CD"));
        assert!(is_initials("Q2"));
        assert!(!is_initials("🤖"));
    }
    #[test]
    fn a_member_row_finds_its_bot_face_and_none_for_a_bot_gone_from_the_list() {
        let entries = [bot("qa", "QA"), bot("dev", "🤖")];
        assert_eq!(face_of(&entries, "dev"), "🤖");
        assert_eq!(face_of(&entries, "gone"), "");
    }
}
