use super::{Menu, NewBotForm};
use crate::util::initials;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

const MARK: f32 = 56.;
const MARK_RADIUS: f32 = 15.;
const CELL: f32 = 30.;

impl NewBotForm {
    /// The bot's picture, which opens the emoji menu: its emoji as a pixel picture, else its initials on a plain tile.
    pub(super) fn avatar_picker(&self, name: &str, cx: &mut Context<Self>) -> Div {
        let mark = match &self.draft.avatar {
            Some(e) => div().child(ui::emoji(e, 48.)),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(MARK_RADIUS))
                .bg(FILL_3)
                .shadow(vec![ui::ring(SEPARATOR, 0.5)])
                .text_size(px(21.))
                .font_weight(FontWeight::BOLD)
                .text_color(TEXT_2)
                .child(initials(if name.trim().is_empty() { "?" } else { name })),
        };
        let badge = div()
            .absolute()
            .right(px(-4.))
            .bottom(px(-4.))
            .size(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .bg(POPOVER)
            .shadow(vec![ui::ring(SEPARATOR_STRONG, 0.5), ui::shadow(rgba(0x00000040), 2., 6.)])
            .child(icon("pencil", 10., TEXT));
        let open = self.menu == Some(Menu::Avatar);
        let button = ui::popover_trigger(
            div()
                .id("new-bot-avatar")
                .relative()
                .size(px(MARK))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .active(|s| s.opacity(0.85))
                .child(mark)
                .child(badge),
            open,
            cx.listener(|this, _: &MouseDownEvent, _, cx| this.set_menu(Some(Menu::Avatar), cx)),
        );
        div().relative().child(button).children(open.then(|| self.avatar_menu(cx)))
    }

    /// Emoji to pick from, then back to initials. Choosing the chosen emoji again clears it.
    fn avatar_menu(&self, cx: &mut Context<Self>) -> Div {
        let chosen = self.draft.avatar.clone();
        let close = cx.listener(|this, _: &MouseDownEvent, _, cx| this.set_menu(None, cx));
        let cells = PIXEL_PACK.iter().enumerate().map(|(i, &(e, _))| {
            let on = chosen.as_deref() == Some(e);
            div()
                .id(("new-bot-emoji", i))
                .size(px(CELL))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .cursor_pointer()
                .when(on, |d| d.bg(FILL_3))
                .hover(|d| d.bg(FILL_2))
                .child(ui::emoji(e, 26.))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.draft.avatar = (this.draft.avatar.as_deref() != Some(e)).then(|| e.to_string());
                    this.set_menu(None, cx);
                }))
        });
        let letters = chosen.is_some().then(|| {
            ui::menu_row("new-bot-initials", "x", "Use initials", None).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.draft.avatar = None;
                this.set_menu(None, cx);
            }))
        });
        let width = 8. * CELL + 8.;
        let menu = ui::pop(div())
            .w(px(width))
            .p(px(4.))
            .flex()
            .flex_col()
            .child(div().flex().flex_wrap().children(cells))
            .when(letters.is_some(), |m| m.child(ui::menu_divider()))
            .children(letters)
            .occlude()
            .on_mouse_down_out(close);
        div()
            .absolute()
            .top(px(MARK + 10.))
            .left(px(0.))
            .child(deferred(anchored().snap_to_window_with_margin(px(8.)).child(ui::menu_in("new-bot-emoji-in", menu))).with_priority(1))
    }
}
