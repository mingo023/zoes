use gpui_kit::*;
use theme::*;

/// A small tag beside a title naming what its owner is; it truncates before it hides.
pub fn role_chip(label: impl Into<SharedString>) -> Div {
    div()
        .h(px(18.))
        .min_w(px(28.))
        .px(px(4.))
        .flex()
        .flex_shrink(1.)
        .items_center()
        .rounded(px(4.))
        .bg(FILL_2)
        .shadow(vec![super::ring(HAIRLINE, 0.5)])
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(TEXT_3)
        .overflow_hidden()
        .child(div().min_w_0().truncate().child(label.into()))
}
