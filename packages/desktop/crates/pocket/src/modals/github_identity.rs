//! The GitHub identity block the New bot and New group forms and the bot settings share: one choice per identity, a
//! hint, and with the owner's own login the warning box with its "I understand" tick.

use crate::modals::add_project::{heading, note};
use crate::modals::new_bot::draft::OWN_LOGIN_WARNING;
use gpui_kit::*;
use theme::*;

/// What the block shows, for an identity type `T` (the forms' App / My login; settings adds the group's default).
pub(crate) struct GithubIdentity<T> {
    /// The field label over it.
    pub label: &'static str,
    /// The choices in order, with their labels.
    pub choices: Vec<(T, SharedString)>,
    pub chosen: T,
    /// The chosen identity is the owner's own login: the warning shows.
    pub own_login: bool,
    /// The hint for the chosen identity.
    pub hint: &'static str,
    /// The tick's element id and state; `None` shows the warning alone (already acknowledged).
    pub tick: Option<(&'static str, bool)>,
    /// A send was refused for want of the tick: it shows red.
    pub missing: bool,
}

/// The block inside entity `V`: `pick` takes a new choice, `toggle` flips the tick.
pub(crate) fn github_identity<V: 'static, T: Copy + PartialEq + 'static>(
    block: GithubIdentity<T>,
    pick: impl Fn(&mut V, T, &mut Context<V>) + 'static,
    toggle: impl Fn(&mut V, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> Div {
    let GithubIdentity { label, choices, chosen, own_login, hint, tick, missing } = block;
    let items = choices.into_iter().map(|(value, label)| ui::Segment { icon: None, value, label, badge: None }).collect();
    let segments = ui::segmented(items, chosen, true, false, pick, cx);
    let warning = own_login.then(|| own_login_warning(tick, missing, toggle, cx));
    div()
        .flex()
        .flex_col()
        .child(heading(label))
        .child(div().mt(px(7.)).flex().flex_col().items_start().gap(px(6.)).child(segments).child(note(hint)))
        .children(warning.map(|w| w.mt(px(6.))))
}

/// The warning box for an identity that is the owner's own login, with its "I understand" tick when `tick` is set
/// (its element id and state); `missing` shows the tick red, and `toggle` flips it inside entity `V`.
pub(crate) fn own_login_warning<V: 'static>(
    tick: Option<(&'static str, bool)>,
    missing: bool,
    toggle: impl Fn(&mut V, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> Div {
    let tick = tick.map(|(id, ticked)| {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(if missing { FAILED_TEXT } else { TEXT })
            .child(ui::checkbox(ticked))
            .child("I understand")
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| toggle(this, cx)))
    });
    div()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .rounded(px(11.))
        .bg(WAITING_BG)
        .child(
            div()
                .w_full()
                .flex()
                .items_start()
                .gap(px(8.))
                .child(icon("warning", 14., WAITING_TEXT))
                .child(div().flex_1().min_w_0().text_size(px(12.5)).line_height(px(18.)).text_color(TEXT_2).child(OWN_LOGIN_WARNING)),
        )
        .children(tick)
}
