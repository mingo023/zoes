use super::logic::{Col, Filters, Tab, column, needs_only, toggle_needs};
use super::{Board, BoardEvent};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

fn tab_chip(id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(28.))
        .px(px(11.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .rounded(px(14.))
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .text_color(if on { TEXT } else { TEXT_2 })
        .when(on, |d| d.bg(FILL_3).border_1().border_color(SEPARATOR))
        .when(!on, |d| d.hover(|s| s.bg(FILL_2).text_color(TEXT)))
}

impl Board {
    pub(super) fn board_tabs(&self, cx: &mut Context<Self>) -> Div {
        let view_on = self.side.view_on;
        let tabs: Vec<_> = Tab::ALL
            .into_iter()
            .enumerate()
            .map(|(i, tab)| {
                tab_chip(("board-tab", i), self.tab == tab && view_on.is_none())
                    .child(tab.name())
                    .child(div().font_weight(FontWeight::NORMAL).text_size(px(12.)).text_color(TEXT_3).child(self.counts[i].to_string()))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if view_on.is_some() {
                            this.filters = Filters { query: std::mem::take(&mut this.filters.query), ..Default::default() };
                        }
                        this.tab = tab;
                        cx.emit(BoardEvent::Changed);
                        cx.notify();
                    }))
            })
            .collect();
        let views: Vec<_> = self
            .side
            .views
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let on = view_on == Some(i);
                let remove = on.then(|| {
                    ui::icon_button_sized(("board-view-x", i), "x", 16., TEXT_3).on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        cx.emit(BoardEvent::RemoveView(i));
                    }))
                });
                tab_chip(("board-view", i), on)
                    .child(icon("list", 12., TEXT_3))
                    .child(div().max_w(px(160.)).truncate().child(name.clone()))
                    .children(remove)
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(BoardEvent::ApplyView(i))))
            })
            .collect();
        let row = div().id("board-tab-row").flex_1().min_w_0().overflow_x_scroll().flex().items_center().gap(px(4.)).children(tabs).children(views);
        div().h(px(48.)).flex_none().px(px(16.)).flex().items_center().gap(px(8.)).child(row).children(self.needs_pill(cx))
    }

    /// How many tickets wait on you; pressing it shows only those.
    fn needs_pill(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let asking = self.tickets.tickets.iter().filter(|t| column(t) == Col::NeedsYou).count();
        let on = needs_only(&self.filters.status);
        (asking > 0 || on).then(|| {
            div()
                .id("board-needs-pill")
                .h(px(28.))
                .pl(px(9.))
                .pr(px(12.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(7.))
                .rounded(px(14.))
                .cursor_pointer()
                .bg(TEXT)
                .text_color(ON_TEXT)
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .shadow(vec![ui::shadow(rgba(0x0000002e), 4., 12.)])
                .when(on, |d| d.border_2().border_color(ACCENT_RING))
                .child(icon("status-needs", 14., ON_TEXT))
                .child(format!("{asking} need you"))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    toggle_needs(&mut this.filters.status);
                    if needs_only(&this.filters.status) {
                        this.tab = Tab::All;
                    }
                    cx.emit(BoardEvent::Changed);
                    cx.notify();
                }))
        })
    }
}
