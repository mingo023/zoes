//! The row and section Bot Home's panel bodies share.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// A panel row: a lead mark, a title over a detail line, and whatever trails it.
pub(super) fn row(id: impl Into<ElementId>, lead: AnyElement, title: &str, detail: &str) -> Stateful<Div> {
    div()
        .id(id)
        .min_h(px(44.))
        .px(px(10.))
        .py(px(6.))
        .rounded(px(8.))
        .flex()
        .items_center()
        .gap(px(10.))
        .hover(|s| s.bg(FILL_3))
        .child(div().flex_none().child(lead))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(13.)).text_color(TEXT).truncate().child(title.to_string()))
                .when(!detail.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(TEXT_3).truncate().child(detail.to_string()))),
        )
}

/// A titled group with its count, its rows, and a line in their place when it has none.
pub(super) fn section(title: &'static str, count: usize, rows: Vec<AnyElement>, empty: Option<String>) -> Div {
    let head = ui::group_head().child(title).child(ui::group_count(count));
    let empty = empty.filter(|_| rows.is_empty()).map(|e| div().px(px(10.)).py(px(8.)).text_size(px(12.5)).text_color(TEXT_3).child(e));
    ui::group_box().child(head).children(rows).children(empty)
}

/// The scrolling column a body's sections sit in.
pub(super) fn column(id: &'static str) -> Stateful<Div> {
    div().id(id).size_full().overflow_y_scroll().p(px(8.)).flex().flex_col()
}
