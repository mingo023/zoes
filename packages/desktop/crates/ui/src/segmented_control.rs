use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::rc::Rc;
use theme::*;

/// The design's segmented control: a pill track whose chosen segment is a raised surface. `mini` is the 22px row size.
/// `on` gets the value of the segment pressed.
pub fn segmented_control<T: Copy + PartialEq + 'static>(
    id: impl Into<SharedString>,
    items: &[(T, &str)],
    active: T,
    mini: bool,
    on: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> Div {
    let id: SharedString = id.into();
    let on = Rc::new(on);
    let (h, r, px_, fs) = if mini { (22., 11., 8., 12.) } else { (28., 14., 10., 13.) };
    div().p(px(2.)).flex().gap(px(2.)).rounded(px(r + 2.)).bg(FILL_2).children(items.iter().enumerate().map(|(i, (value, label))| {
        let (on, value) = (on.clone(), *value);
        let chosen = value == active;
        crate::control(div().id((id.clone(), i)))
            .flex_1()
            .h(px(h))
            .px(px(px_))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(r))
            .cursor_pointer()
            .text_size(px(fs))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .when(chosen, |d| d.bg(SURFACE_SOLID).text_color(TEXT).shadow(vec![crate::ring(SEPARATOR_STRONG, 0.5)]))
            .when(!chosen, |d| d.text_color(TEXT_2).hover(|s| s.bg(FILL_2).text_color(TEXT)))
            .child(label.to_string())
            .on_click(move |_, window, cx| on(&value, window, cx))
    }))
}
