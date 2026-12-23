use super::card::{CAPTION_GAP, CAPTION_H};
use super::library::{Empty, Grid, Scope, grid};
use super::states::empty_state;
use super::{Design, DesignEvent, Menu, Start};
use crate::board::parts::bar_button;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::ops::Range;
use theme::*;

/// Room under the last row for the floating bulk bar.
const BAR_ROOM: f32 = 72.;
const ROW_GAP: f32 = 18.;
const HEAD_GAP: f32 = 10.;
pub(super) const HEAD_CONTROL_H: f32 = 26.;

/// Every line of the `uniform_list` must be this tall.
fn row_height(g: &Grid) -> f32 {
    g.preview_height + CAPTION_GAP + CAPTION_H + ROW_GAP
}

pub(super) fn head_control(id: &'static str, pad: f32) -> Stateful<Div> {
    ui::text_control(id, HEAD_CONTROL_H, pad).gap(px(4.)).rounded(px(7.)).text_size(px(12.)).font_weight(FontWeight::NORMAL).active(|s| s.bg(FILL_4))
}

/// Between the Folders section and the results' header: under its tiles, or with it folded, under its own header.
fn over_results(folders_open: bool) -> f32 {
    if folders_open { 24. } else { 12. }
}

/// `label` at the right of a box as wide as the wider of it and `other`, which takes its place, so what is beside it stays put.
fn steady(label: &'static str, other: &'static str) -> Div {
    div().flex().flex_col().items_end().child(label).child(div().h(px(0.)).overflow_hidden().invisible().child(other))
}

/// A button an empty library offers: its label, its weight, and what it does to the page.
type Offer = (&'static str, ui::Variant, fn(&mut Design, &mut Window, &mut Context<Design>));

impl Design {
    pub(super) fn dims(&self) -> Grid {
        grid(self.width)
    }

    pub(super) fn inset(&self) -> f32 {
        self.dims().inset
    }

    pub(super) fn results_header(&self, cx: &mut Context<Self>) -> Div {
        let total = self.view.cards.len();
        let folder = match &self.filters.scope {
            Scope::All => None,
            Scope::Unfiled => Some(agents::design::UNFILED.to_string()),
            Scope::Folder(id) => self.folder_name(id).map(str::to_string),
        };
        let all = div()
            .id("design-all")
            .h_full()
            .flex()
            .flex_none()
            .items_center()
            .cursor_pointer()
            .text_color(if folder.is_some() { TEXT_3 } else { TEXT })
            .hover(|s| s.text_color(TEXT))
            .child("All designs")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.refilter(|f| f.scope = Scope::All, cx);
            }));
        let sort_open = self.menu == Some(Menu::Sort);
        let sort = ui::popover_trigger(
            head_control("design-sort", 6.)
                .text_color(TEXT_3)
                .when(sort_open, |d| d.bg(FILL_3).text_color(TEXT))
                .hover(|s| s.bg(FILL_3).text_color(TEXT))
                .child(icon("arrow-down-wide-narrow", 14., TEXT_3))
                .child(self.filters.sort.label())
                .child(icon("chevron-down", 12., TEXT_3)),
            sort_open,
            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.menu = Some(Menu::Sort);
                cx.notify();
            }),
        );
        let (label, other) = if self.picks.active() { ("Done", "Select") } else { ("Select", "Done") };
        let select = head_control("design-select", 5.).text_color(TEXT).hover(|s| s.bg(FILL_3)).child(steady(label, other)).on_click(cx.listener(
            |this, _: &ClickEvent, _, cx| {
                this.picks.press_select();
                cx.notify();
            },
        ));
        div()
            .flex_none()
            .h(px(28.))
            .px(px(self.inset()))
            .mt(px(over_results(self.folders_open)))
            .mb(px(HEAD_GAP))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(all)
            .children(folder.map(|name| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w_0()
                    .child(icon("chevron-right", 13., TEXT_3))
                    .child(div().min_w_0().truncate().text_color(TEXT).child(name))
            }))
            .child(div().flex_none().text_size(px(12.)).font_weight(FontWeight::NORMAL).text_color(TEXT_3).child(total.to_string()))
            .child(div().flex_1())
            .child(div().relative().flex_none().child(sort).children(sort_open.then(|| self.sort_menu(cx))))
            .child(div().flex_none().w(px(1.)).h(px(15.)).bg(SEPARATOR))
            .child(select)
    }

    /// The cards, a row of them to each line of a virtualized list so a library of thousands draws what is on screen.
    pub(super) fn design_grid(&self, cx: &mut Context<Self>) -> AnyElement {
        let g = self.dims();
        let rows = self.view.cards.len().div_ceil(g.columns);
        let row_h = row_height(&g);
        let list = uniform_list(
            "design-grid",
            rows,
            cx.processor(move |this, range: Range<usize>, window, cx| {
                this.want_pictures(&range, g.columns, cx);
                range.map(|r| this.grid_row(r, &g, row_h, window, cx)).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full()
        .pb(px(BAR_ROOM));
        div()
            .id("design-cards")
            .on_scroll(cx.listener(Self::scrolled))
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }

    /// Notes which designs the rows on screen hold, so their pictures are made; the desktop is told only when that changed.
    fn want_pictures(&mut self, rows: &Range<usize>, columns: usize, cx: &mut Context<Self>) {
        let wanted: Vec<super::thumbs::Key> =
            self.view.cards.iter().skip(rows.start * columns).take(rows.len() * columns).map(super::thumbs::Key::from).collect();
        if wanted != self.wanted {
            self.wanted = wanted;
            cx.emit(DesignEvent::Pictures);
        }
    }

    fn grid_row(&self, row: usize, g: &Grid, row_h: f32, window: &Window, cx: &mut Context<Self>) -> Div {
        let start = row * g.columns;
        let cards: Vec<_> = self.view.cards.iter().skip(start).take(g.columns).map(|c| self.design_card(c, g, window, cx)).collect();
        div().w_full().h(px(row_h)).px(px(g.inset)).flex().items_start().gap(px(g.gap)).children(cards)
    }

    pub(super) fn nothing_to_show(&self, empty: Empty, cx: &mut Context<Self>) -> Div {
        let (glyph, title, line, action): (&'static str, &str, &str, Option<Offer>) = match empty {
            Empty::Library => (
                "pen-tool",
                "No designs yet",
                self.start.unwrap_or(Start::Design).invitation(),
                // Beside folders the header has the button.
                self.start.filter(|_| !self.holds_anything()).map(|s| -> Offer { (s.label(), ui::Variant::Primary, |_, _, cx| cx.emit(DesignEvent::New)) }),
            ),
            Empty::Folder => (
                "folder",
                "This folder is empty",
                "Drag designs here, or move them from a card.",
                Some(("Show all designs", ui::Variant::Secondary, |d, _, cx| d.pick_scope(Scope::All, cx))),
            ),
            Empty::Query => (
                "search",
                "Nothing matches your search",
                "Try another word, or a project or folder name.",
                Some(("Clear search", ui::Variant::Secondary, |d, w, cx| d.clear_search(w, cx))),
            ),
            Empty::Projects => (
                "filter",
                "No designs in these projects",
                "Pick another project, or clear the filter.",
                Some(("Clear project filter", ui::Variant::Secondary, |d, _, cx| d.clear_projects(cx))),
            ),
            Empty::None => return div(),
        };
        let button = action.map(|(label, weight, run)| {
            bar_button("design-empty-action", weight, None, label).on_click(cx.listener(move |this, _: &ClickEvent, window, cx| run(this, window, cx)))
        });
        empty_state(icon(glyph, 16., TEXT_2), title, Some(line), button)
    }
}

#[cfg(test)]
mod tests {
    use super::{grid, row_height};

    #[test]
    fn a_row_holds_the_preview_its_caption_and_the_18_px_gap_under_it() {
        let g = grid(1014.);
        assert!((row_height(&g) - (g.preview_height + 45. + 18.)).abs() < 0.001);
    }
}
