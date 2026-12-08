use gpui_kit::component::input::{Input, InputState};
use gpui_kit::*;
use theme::*;

/// A 32px pill holding a magnifier and a text field.
pub fn search_pill(input: &Entity<InputState>) -> Div {
    div()
        .h(px(32.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(16.))
        .bg(FILL_2)
        .hover(|s| s.bg(FILL_3))
        .child(icon("search", 16., TEXT_3))
        .child(div().flex_1().min_w_0().text_size(px(14.)).child(Input::new(input).appearance(false).p_0()))
}
