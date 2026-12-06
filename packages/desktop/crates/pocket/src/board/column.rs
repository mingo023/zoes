use super::card::DragTicket;
use super::logic::{Col, Slot, busy, col_note, drag_moved, drop_note, set_away};
use super::parts::col_heading;
use super::{Board, BoardEvent};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::empty_hint;

const COL_RADIUS: f32 = 14.;

impl Board {
    pub(super) fn add_ticket_button(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        ui::icon_button_sized(id, "plus", 28., TEXT_2).on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.focus_composer(window, cx)))
    }

    fn column_head(&self, col: Col, cx: &mut Context<Self>) -> Div {
        let taken = if col == Col::Queued { busy(&self.tickets.tickets) } else { 0 };
        let note = col_note(col, false, taken, self.tickets.limit);
        let hide = ui::icon_button_sized(("board-hide", col as usize), "minus", 28., TEXT_2).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            set_away(col, true, &mut this.tucked, &mut this.show_closed);
            cx.emit(BoardEvent::Changed);
            cx.notify();
        }));
        let add = (col == Col::Todo).then(|| self.add_ticket_button("board-todo-add", cx));
        div()
            .h(px(40.))
            .flex_none()
            .pl(px(12.))
            .pr(px(6.))
            .flex()
            .items_center()
            .child(col_heading(col, self.columns[col as usize].len(), note))
            .child(div().flex_1())
            .children(add)
            .child(hide)
    }

    pub(super) fn board_column(&mut self, col: Col, cx: &mut Context<Self>) -> Stateful<Div> {
        if !cx.has_active_drag() {
            self.drag = None;
        }
        let drag = self.drag;
        let lifted = drag.map(|d| d.from);
        let message = drag.filter(|d| d.over == Some(col)).and_then(|d| drop_note(d.from, col)).map(|(ok, text)| drop_message(ok, text));
        let empty = self.columns[col as usize].is_empty().then(|| empty_hint(col.hint()));
        let cards = list(
            self.lists[col as usize].clone(),
            cx.processor(move |this, ix, window, cx| {
                let index = this.columns[col as usize].get(ix).copied();
                index.map_or_else(|| div().into_any_element(), |index| this.ticket_card(Slot { col, pos: ix, index }, window, cx))
            }),
        )
        .flex_1()
        .w_full();
        div()
            .id(("board-col", col as usize))
            .w(px(292.))
            .h_full()
            .flex()
            .flex_none()
            .flex_col()
            .rounded(px(COL_RADIUS))
            .bg(FILL_1)
            .when_some(lifted, |d, from| match drop_note(from, col) {
                Some((true, _)) => d.shadow(vec![ui::ring(ACCENT_RING, 1.)]),
                Some((false, _)) => d.opacity(0.55),
                None => d,
            })
            .drag_over::<DragTicket>(move |s, d, _, _| match drop_note(d.from, col) {
                Some((true, _)) => s.bg(ACCENT_TINT).shadow(vec![ui::ring(TEXT_3, 1.5)]),
                Some((false, _)) => s.opacity(1.).bg(Hsla::from(FAILED).opacity(0.1)).shadow(vec![ui::ring(Hsla::from(FAILED).opacity(0.45), 1.)]),
                None => s,
            })
            .on_drag_move(cx.listener(move |this, e: &DragMoveEvent<DragTicket>, _, cx| {
                if let Some(drag) = drag_moved(this.drag, e.drag(cx).from, col, e.bounds.contains(&e.event.position)) {
                    this.drag = Some(drag);
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(move |this, d: &DragTicket, _, cx| {
                this.drag = None;
                this.drop_ticket(&d.id, d.from, col, None, cx)
            }))
            .relative()
            .child(self.column_head(col, cx))
            .children(empty)
            .child(cards)
            .children(message)
    }
}

/// Said at a column's foot while a ticket hovers it.
fn drop_message(ok: bool, text: &'static str) -> Div {
    let body = div()
        .absolute()
        .left(px(8.))
        .right(px(8.))
        .bottom(px(8.))
        .px(px(10.))
        .py(px(8.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(10.))
        .bg(POPOVER)
        .shadow(vec![ui::ring(SEPARATOR_STRONG, 0.5), ui::shadow(SHADOW, 4., 12.)])
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if ok { TEXT } else { FAILED_TEXT });
    if ok { body.child(text) } else { body.child(icon("x", 12., FAILED_TEXT)).child(format!("Can’t drop here · {text}")) }
}
