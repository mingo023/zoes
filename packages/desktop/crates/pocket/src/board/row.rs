use super::logic::{Action, Col, Row, Slot, action_field, activity, busy, change_reaches, col_note, column, opens, stuck_head};
use super::parts::{agent_mark, col_heading, note_kind, project_mark};
use super::{Board, BoardEvent};
use crate::util::{ago, now_ms};
use agents::tickets::Ticket;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

impl Board {
    fn section_bar(&self, col: Col, cx: &mut Context<Self>) -> Div {
        let n = self.columns[col as usize].len();
        let add = (col == Col::Todo).then(|| self.add_ticket_button("board-list-add", cx));
        let glyph = if self.folded[col as usize] { "chevron-right" } else { "chevron-down" };
        let fold = ui::icon_button_sized(("board-fold", col as usize), glyph, 18., TEXT_4).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.folded[col as usize] = !this.folded[col as usize];
            cx.emit(BoardEvent::Changed);
            cx.notify();
        }));
        let taken = if col == Col::Queued { busy(&self.tickets.tickets) } else { 0 };
        let note = col_note(col, true, taken, self.tickets.limit);
        div()
            .h(px(36.))
            .pl(px(10.))
            .pr(px(16.))
            .flex()
            .items_center()
            .gap(px(8.))
            .bg(FILL_1)
            .border_b_1()
            .border_color(HAIRLINE)
            .child(fold)
            .child(col_heading(col, n, note))
            .child(div().flex_1())
            .children(add)
    }

    fn section_head(&self, col: Col, cx: &mut Context<Self>) -> AnyElement {
        div().w_full().child(self.section_bar(col, cx)).into_any_element()
    }

    /// `CANVAS` is clear in dark mode, so a head stuck over rows needs a solid fill or they show through it.
    fn stuck_section(&self, col: Col, cx: &mut Context<Self>) -> Div {
        div().absolute().top_0().left_0().right_0().bg(WINDOW_SOLID).occlude().child(self.section_bar(col, cx))
    }

    /// `face`, opening `action`'s choices on a click while the ticket still takes them.
    fn row_prop(&self, t: &Ticket, action: Action, face: impl IntoElement, cx: &mut Context<Self>) -> AnyElement {
        let Some(field) = action_field(action).filter(|_| change_reaches(column(t), action)) else {
            return face.into_any_element();
        };
        let id = t.id.clone();
        div()
            .id(SharedString::from(format!("ticket-row-{field:?}-{id}")))
            .flex_none()
            .rounded(px(11.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_2))
            .child(face)
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.open_card_menu(&id, e.position(), Some(field), cx);
            }))
            .into_any_element()
    }

    fn ticket_check(&self, t: &Ticket, picked: bool, at_cursor: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = t.id.clone();
        div()
            .id(SharedString::from(format!("ticket-check-{id}")))
            .absolute()
            .left(px(12.))
            .top(px(12.))
            .size(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .cursor_pointer()
            .when(!picked && !at_cursor, |d| d.opacity(0.).group_hover("ticket-row", |s| s.opacity(1.)))
            .when(picked, |d| d.bg(TEXT).child(icon("check", 10., ON_TEXT)))
            .when(!picked, |d| d.border_1().border_color(SEPARATOR_STRONG))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.selection.toggle(&id);
                cx.notify();
            }))
    }

    fn ticket_row(&self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(t) = self.shown_ticket(slot.col, slot.index) else { return div().into_any_element() };
        if !self.has_extra(t, window) {
            return div().into_any_element();
        }
        let col = slot.col;
        let props = self.props;
        let title = div()
            .min_w_0()
            .flex_shrink(1.)
            .truncate()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if col.finished() { TEXT_3 } else { TEXT })
            .child(t.title.clone());
        let note = self.ticket_note(t, slot).map(|(text, tone)| {
            let kind = note_kind(tone).map(|(_, k, ink)| div().flex_none().font_weight(FontWeight::MEDIUM).text_color(ink).child(k));
            div()
                .ml(px(2.))
                .flex_1()
                .min_w(px(120.))
                .flex()
                .gap(px(5.))
                .text_size(px(12.))
                .text_color(if col == Col::NeedsYou { TEXT_BODY } else { TEXT_2 })
                .children(kind)
                .child(div().min_w_0().truncate().child(text))
        });
        let has_note = note.is_some();
        let quick = self.ticket_quick(t, slot, cx);
        let labels = self.ticket_labels(t);
        let labels = (!labels.is_empty()).then(|| self.row_prop(t, Action::Labels, div().flex().items_center().gap(px(8.)).children(labels), cx));
        let (picked, at_cursor) = (self.selection.picked.contains(&t.id), self.selection.cursor.as_ref() == Some(&t.id));
        let quick = quick.map(|q| if at_cursor { q } else { q.opacity(0.).group_hover("ticket-row", |s| s.opacity(1.)) });
        let project = props.project.then(|| self.row_prop(t, Action::Project, cell().child(project_mark(self.repo_name(&t.folder))), cx));
        let agent =
            props.agent.then(|| self.row_prop(t, Action::Agent, cell().min_w(px(72.)).child(agent_mark(&t.provider, self.agent_name(&t.provider))), cx));
        let row = div()
            .id(SharedString::from(format!("ticket-row-{}", t.id)))
            .group("ticket-row")
            .relative()
            .h(px(38.))
            .pl(px(36.))
            .pr(px(16.))
            .flex()
            .items_center()
            .gap(px(10.))
            .border_b_1()
            .border_color(HAIRLINE)
            .when(opens(t, self.extra(t).reach).is_some(), |d| d.hover(|s| s.bg(FILL_1)))
            .when(at_cursor, |d| d.bg(FILL_2))
            .when(picked, |d| d.bg(ACCENT_TINT))
            .children((!col.finished()).then(|| self.ticket_check(t, picked, at_cursor, cx)))
            .children(props.priority.then(|| self.ticket_priority(t, cx)))
            .children(
                self.extra(t)
                    .key
                    .clone()
                    .filter(|_| props.id)
                    .map(|k| div().flex_none().min_w(px(52.)).font_family(MONO).text_size(px(11.5)).text_color(TEXT_3).child(k)),
            )
            .child(self.ticket_status(t, slot, cx))
            .child(title)
            .children(note)
            .when(!has_note, |d| d.child(div().flex_1()))
            .children(quick)
            .children(self.ticket_pills(t, slot))
            .children(self.extra(t).diff.map(|(added, removed)| div().flex_none().font_family(MONO).child(ui::meta_diff(added, removed, 11.5))))
            .children(labels)
            .children(project)
            .children(agent)
            .children(
                props.updated.then(|| div().flex_none().min_w(px(30.)).text_right().text_size(px(11.5)).text_color(TEXT_3).child(ago(activity(t), now_ms()))),
            );
        div().w_full().child(self.ticket_shell(row, t, cx)).into_any_element()
    }

    pub(super) fn board_list(&mut self, cx: &mut Context<Self>) -> Div {
        let rows = list(
            self.rows_list.clone(),
            cx.processor(|this, ix, window, cx| match this.rows.get(ix).copied() {
                Some(Row::Head(col)) => this.section_head(col, cx),
                Some(Row::Ticket(slot)) => this.ticket_row(slot, window, cx),
                None => div().into_any_element(),
            }),
        )
        .size_full();
        let top = self.rows_list.logical_scroll_top();
        let stuck = stuck_head(&self.rows, top.item_ix, top.offset_in_item > px(0.)).map(|col| self.stuck_section(col, cx));
        div().relative().flex_1().min_h_0().child(rows).children(stuck)
    }
}

/// A list cell that can open its field's choices.
fn cell() -> Div {
    div().h(px(26.)).px(px(4.)).flex().items_center().rounded(px(8.))
}
