use super::logic::busy;
use super::parts::{kbd, slot_meter};
use super::{Board, BoardEvent};
use gpui_kit::component::input::Input;
use gpui_kit::*;
use theme::*;

impl Board {
    pub(super) fn board_bar(&self, cx: &mut Context<Self>) -> (Div, Div) {
        let has = !self.filters.query.is_empty();
        let field = div()
            .id("board-search-field")
            .w(px(300.))
            .h(px(32.))
            .pl(px(11.))
            .pr(px(8.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(7.))
            .rounded(px(16.))
            .cursor_text()
            .bg(if self.searching { SURFACE } else { FILL_2 })
            .border_1()
            .border_color(if self.searching { ACCENT_RING } else { SEPARATOR })
            .child(icon("search", 13., if has { TEXT_2 } else { TEXT_3 }))
            .child(div().flex_1().min_w_0().text_size(px(13.)).child(Input::new(&self.search).appearance(false).p_0()))
            .child(kbd("/"))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                if !this.searching {
                    this.set_search(true, window, cx);
                }
            }));
        let title = div()
            .ml(px(6.))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(div().flex_none().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child("Board"))
            .child(field);
        let right = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(slot_meter(busy(&self.tickets.tickets), self.tickets.limit))
            .child(self.board_tools(cx))
            .child(self.new_button(cx));
        (title, right)
    }

    pub(super) fn set_search(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.searching = open;
        if open {
            self.search.update(cx, |s, cx| s.focus(window, cx));
        } else {
            self.filters.query.clear();
            self.search.update(cx, |s, cx| s.set_value("", window, cx));
            cx.emit(BoardEvent::Changed);
            cx.emit(BoardEvent::FocusRoot);
        }
        cx.notify();
    }
}
