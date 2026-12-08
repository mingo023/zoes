use gpui_kit::*;
use theme::*;

/// A round button in the primary fill, `size` px across, with one glyph.
pub fn round_primary_button(id: impl Into<ElementId>, glyph: &str, size: f32) -> Stateful<Div> {
    super::control(div().id(id))
        .size(px(size))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .bg(PRIMARY)
        .hover(|s| s.opacity(0.88))
        .active(|s| s.opacity(0.75))
        .child(icon(glyph, size * 0.56, ON_PRIMARY))
}
