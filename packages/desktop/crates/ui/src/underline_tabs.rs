use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// A row of `underline_tab`s over a hairline.
pub fn underline_tabs(tabs: impl IntoIterator<Item = Stateful<Div>>) -> Div {
    div().flex().items_center().gap(px(6.)).border_b(px(0.5)).border_color(HAIRLINE).children(tabs)
}

/// A count in a small pill; `on_primary` flips it to the primary fill.
pub fn count_chip(n: usize, on_primary: bool) -> Div {
    let (fill, ink) = if on_primary { (PRIMARY, ON_PRIMARY) } else { (FILL_4, TEXT_2) };
    div()
        .h(px(18.))
        .min_w(px(18.))
        .px(px(4.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(9.))
        .bg(fill)
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink)
        .child(n.to_string())
}

/// A text tab whose chosen state is a 2px line under it; `count` shows as a chip beside the label.
pub fn underline_tab(id: impl Into<ElementId>, label: &str, selected: bool, count: Option<usize>) -> Stateful<Div> {
    let chip = count.map(|n| count_chip(n, selected));
    super::control(div().id(id))
        .relative()
        .h(px(32.))
        .px(px(6.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if selected { TEXT } else { TEXT_3 })
        .when(!selected, |d| d.hover(|s| s.text_color(TEXT)))
        .child(label.to_string())
        .children(chip)
        .when(selected, |d| d.child(div().absolute().left_0().right_0().bottom_0().h(px(2.)).rounded_full().bg(PRIMARY)))
}
