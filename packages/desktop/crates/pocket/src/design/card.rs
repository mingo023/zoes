use super::library::{Card, Grid};
use super::menus::{Side, hung};
use super::{Design, DesignEvent, DragDesigns, Menu};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

/// Room under a preview for its title and its line of details.
pub(super) const CAPTION_H: f32 = 37.;
pub(super) const CAPTION_GAP: f32 = 8.;
const RADIUS: f32 = 10.;
/// The side of a card's or tile's menu button, and the room it takes from the words beside it.
pub(super) const MORE: f32 = 24.;
pub(super) const MORE_ROOM: f32 = 28.;
const CAPTION_PAD: f32 = 2.;
const CARD: &str = "design-card";

/// On white the usual separator is lost beside a pale page.
pub(super) fn edge() -> Token {
    if is_dark() { SEPARATOR } else { SEPARATOR_STRONG }
}

pub(super) fn tick(on: bool, size: f32) -> Div {
    div()
        .size(px(size))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(size * 0.28))
        .when(on, |d| d.bg(INDIGO).child(icon("check", size * 0.67, ON_INDIGO)))
}

/// Legible on any picture.
fn pick_mark(on: bool) -> Div {
    tick(on, 18.).border_1().border_color(rgba(0xffffffcc)).when(!on, |d| d.bg(rgba(0x16161688)))
}

/// A page's outline drawn as grey bars, in the preview's place: no web view is made for a card.
fn placeholder(width: f32, height: f32) -> Div {
    let bar = |w: f32, h: f32| div().w(relative(w)).h(px(h)).rounded(px(3.)).bg(FILL_3);
    let pad = (width * 0.1).max(8.);
    div()
        .size_full()
        .p(px(pad))
        .flex()
        .flex_col()
        .gap(px((height * 0.045).max(3.)))
        .child(bar(0.45, (height * 0.07).max(4.)))
        .child(bar(0.9, (height * 0.035).max(3.)))
        .child(bar(0.78, (height * 0.035).max(3.)))
        .child(div().flex_1().w_full().rounded(px(4.)).bg(FILL_2))
}

impl Design {
    pub(super) fn design_card(&self, c: &Card, g: &Grid, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let picked = self.picks.contains(&c.id);
        let id = c.id.clone();
        let open = c.id.clone();
        let title = c.title.clone();
        let details = c.details();
        let wash = |a: f32| Hsla::from(TEXT).opacity(a);
        let frame = div().id("design-card-frame").absolute().inset_0().rounded(px(RADIUS)).map(|d| {
            if picked {
                return d.border_2().border_color(INDIGO);
            }
            d.border_1()
                .border_color(edge())
                .group_hover(CARD, move |s| s.border_color(TEXT_3).bg(wash(0.04)))
                .group_active(CARD, move |s| s.border_color(TEXT_3).bg(wash(0.08)))
        });
        let preview = div()
            .relative()
            .w(px(g.cell))
            .h(px(g.preview_height))
            .flex_none()
            .overflow_hidden()
            .rounded(px(RADIUS))
            .bg(FILL_2)
            .child(match self.thumbs.get(&c.into()) {
                Some(shot) => img(shot).size_full().rounded(px(RADIUS)).into_any_element(),
                None => placeholder(g.cell, g.preview_height).into_any_element(),
            })
            .child(frame)
            .when(self.picks.active(), |d| d.child(div().absolute().top(px(8.)).left(px(8.)).child(pick_mark(picked))));
        let menu = Menu::Move(id.clone());
        let moving = self.menu.as_ref() == Some(&menu);
        let button = ui::glyph_frame(SharedString::from(format!("design-move-{id}")), MORE, MORE, 7.)
            .when(moving, |d| d.bg(FILL_3))
            .child(icon("more", 14., TEXT_2))
            .when(!moving, |d| d.tooltip(|window, cx| Tooltip::new("Move to…").build(window, cx)));
        let more = div()
            .absolute()
            .top(px(-3.))
            .right_0()
            .child(self.menu_trigger(button, menu, cx))
            .children(moving.then(|| hung(Side::Below, MORE, self.move_menu(std::slice::from_ref(&c.id), window, cx))));
        let ago = crate::util::ago_long(c.updated_at, self.now_ms);
        let room = g.cell - 2. * CAPTION_PAD;
        let more_room = if self.picks.active() { 0. } else { MORE_ROOM };
        let details_room = room - 6. - width(window, &ago, 11.5, FontWeight::NORMAL);
        let cut = is_cut(window, &title, 13., FontWeight::SEMIBOLD, room - more_room) || is_cut(window, &details, 11.5, FontWeight::NORMAL, details_room);
        let tip = tip_for_cut(c.tip(), cut, moving);
        let caption = div()
            .relative()
            .w_full()
            .h(px(CAPTION_H))
            .px(px(CAPTION_PAD))
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(div().pr(px(more_room)).truncate().text_size(px(13.)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(title))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(11.5))
                    .line_height(px(16.))
                    .text_color(TEXT_3)
                    .child(div().flex_1().min_w_0().truncate().child(details))
                    .child(div().flex_none().child(ago)),
            )
            .children((!self.picks.active()).then_some(more));
        tipped(div().id(SharedString::from(format!("design-card-{id}"))), tip)
            .group(CARD)
            .w(px(g.cell))
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(CAPTION_GAP))
            .cursor_pointer()
            .child(preview)
            .child(caption)
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| this.click_card(&open, &e.modifiers(), cx)))
            .on_drag(DragDesigns { id: c.id.clone(), title: c.title.clone(), count: 1 }, {
                let this = cx.entity().downgrade();
                move |drag, _, _, cx| {
                    let count = this.upgrade().map_or(1, |d| d.read(cx).drag_count(&drag.id));
                    cx.new(|_| DragDesigns { count, ..drag.clone() })
                }
            })
    }

    /// What a press on a card does: open it, pick it, or pick up to it.
    fn click_card(&mut self, id: &str, modifiers: &Modifiers, cx: &mut Context<Self>) {
        let visible: Vec<String> = self.view.visible_ids().into_iter().map(str::to_string).collect();
        let visible: Vec<&str> = visible.iter().map(String::as_str).collect();
        if modifiers.shift {
            self.picks.range_to(&visible, id);
        } else if modifiers.secondary(cx) || self.picks.active() {
            self.picks.toggle(id);
        } else {
            return cx.emit(DesignEvent::Open(id.to_string()));
        }
        cx.notify();
    }

    /// How many designs a drag of `id` takes along: the whole pick when `id` is in it.
    fn drag_count(&self, id: &str) -> usize {
        self.picks.drag_set(&self.view.visible_ids(), id).len()
    }
}

/// How wide `text` is drawn on one line, uncut.
pub(super) fn width(window: &Window, text: &str, size: f32, weight: FontWeight) -> f32 {
    let line = SharedString::from(text.replace(['\n', '\r'], " "));
    let mut run = window.text_style().to_run(line.len());
    run.font.weight = weight;
    window.text_system().shape_line(line, px(size), &[run], None).width.as_f32()
}

/// Whether `truncate` cuts `text` in `room`, which layout can round down by half a point.
pub(super) fn is_cut(window: &Window, text: &str, size: f32, weight: FontWeight, room: f32) -> bool {
    width(window, text, size, weight) > room - 0.5
}

pub(super) fn tipped(e: Stateful<Div>, tip: Option<String>) -> Stateful<Div> {
    e.when_some(tip, |e, tip| e.tooltip(move |window, cx| Tooltip::new(tip.clone()).max_w(px(320.)).build(window, cx)))
}

/// What to say on hover: `full`, when what is drawn is cut short and no menu is open over it.
pub(super) fn tip_for_cut(full: String, cut: bool, menu: bool) -> Option<String> {
    (cut && !menu).then_some(full)
}

#[cfg(test)]
mod tests {
    use super::tip_for_cut;

    #[test]
    fn only_text_cut_short_is_said_in_full_and_not_beside_an_open_menu() {
        let tip = |cut, menu| tip_for_cut("Kyoto".into(), cut, menu);
        assert_eq!(tip(false, false), None);
        assert_eq!(tip(true, false), Some("Kyoto".into()));
        assert_eq!(tip(true, true), None);
    }
}
