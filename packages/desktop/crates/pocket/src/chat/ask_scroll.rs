//! Keeps all of an ask in reach where the chat is too small for it: its text scrolls, by wheel or key, over a footer
//! that stays, and what is typed into it grows only as far as they leave room for.

use super::composer::MAX_ROWS;
use gpui_kit::component::input::TextareaState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use ui::nested_scroll::Wheeled;

const STEP: f32 = 40.;
/// What a reply under an ask's text leaves of it.
const TEXT_MIN: f32 = 68.;
/// A textarea's line, and its padding above and below.
const LINE: f32 = 18.;
const PADDING: f32 = 16.;
const HAIRLINES: f32 = 2.;

/// The scroll of an ask's text, and of the area inside it.
#[derive(Clone, Default)]
pub(super) struct AskScroll {
    /// How much higher the ask can grow over the chat above it.
    above: Rc<Cell<f32>>,
    rows: Rc<Cell<Option<usize>>>,
    seen: Rc<Cell<Option<Seen>>>,
    pub(super) all: ScrollHandle,
    pub(super) wheeled: Wheeled,
    pub(super) inner: ScrollHandle,
    pub(super) inner_wheeled: Wheeled,
}

/// What moves the caret, or where it shows.
#[derive(Clone, Copy, PartialEq)]
struct Seen {
    cursor: usize,
    len: usize,
    editor: Size<Pixels>,
    view: Size<Pixels>,
}

impl AskScroll {
    pub(super) fn over(self, above: Rc<Cell<f32>>) -> Self {
        Self { above, ..self }
    }

    /// The rows the editor may grow to before its own text scrolls.
    pub(super) fn rows(&self) -> usize {
        self.rows.get().unwrap_or(MAX_ROWS)
    }

    fn fit(&self, free: f32, window: &mut Window) {
        let rows = Some(rows_in(free));
        if self.rows.replace(rows) != rows {
            window.refresh();
        }
    }

    /// Laid over an editor under the text, keeps it to the height the text can give.
    pub(super) fn fit_under(&self) -> impl IntoElement {
        let scroll = self.clone();
        canvas(
            |_, _, _| {},
            move |editor, _, window, _| {
                let view = f32::from(scroll.all.bounds().size.height);
                let whole = view + f32::from(scroll.all.max_offset().y);
                scroll.fit(scroll.above.get() + view + f32::from(editor.size.height) - whole.min(TEXT_MIN), window);
            },
        )
        .absolute()
        .size_full()
    }

    /// Laid over the row of an editor in the text, keeps it to the text's view, and in view as it is typed into.
    pub(super) fn fit_within(&self, editor: &Entity<TextareaState>) -> impl IntoElement {
        let (scroll, editor) = (self.clone(), editor.clone());
        canvas(
            |_, _, _| {},
            move |row, _, window, cx| {
                let view = scroll.all.bounds();
                scroll.fit(scroll.above.get() + f32::from(view.size.height) - HAIRLINES, window);
                let state = editor.read(cx);
                let seen = state.focus_handle(cx).is_focused(window).then(|| Seen {
                    cursor: state.cursor(),
                    len: state.value().len(),
                    editor: row.size,
                    view: view.size,
                });
                if scroll.seen.replace(seen) != seen && seen.is_some() {
                    scroll.bring(row, window);
                }
            },
        )
        .absolute()
        .size_full()
    }

    /// `text` as high as it is, or as there is room for with the rest of the card.
    pub(super) fn area(&self, text: Stateful<Div>) -> Div {
        div().relative().min_h_0().flex().flex_col().child(text.min_h_0().overflow_y_scroll().track_scroll(&self.all)).vertical_scrollbar(&self.all)
    }

    /// Whether `key` moved the text.
    pub(super) fn key(&self, key: &Keystroke) -> bool {
        if key.modifiers.modified() {
            return false;
        }
        let (view, max) = (f32::from(self.all.bounds().size.height), f32::from(self.all.max_offset().y));
        let to = scrolled(&key.key, -f32::from(self.all.offset().y), view, max);
        if let Some(to) = to {
            self.all.set_offset(point(px(0.), px(-to)));
        }
        to.is_some()
    }

    /// Laid over a part of the text, brings it into view.
    pub(super) fn reveal(&self) -> impl IntoElement {
        let scroll = self.clone();
        canvas(|_, _, _| {}, move |part, _, window, _| scroll.bring(part, window)).absolute().size_full()
    }

    /// `part` lies inside its border, which comes into view with it.
    fn bring(&self, part: Bounds<Pixels>, window: &mut Window) {
        let (part, view) = (part.dilate(px(HAIRLINES / 2.)), self.all.bounds());
        let by = nudge((f32::from(part.top()), f32::from(part.bottom())), (f32::from(view.top()), f32::from(view.bottom())));
        if by != 0. {
            self.all.set_offset(self.all.offset() + point(px(0.), px(by)));
            window.refresh();
        }
    }
}

/// How far down `key` takes a text scrolled by `at`, shown `view` high with `max` more; `None` for a key or a text that
/// doesn't scroll.
fn scrolled(key: &str, at: f32, view: f32, max: f32) -> Option<f32> {
    let to = match key {
        "up" => at - STEP,
        "down" => at + STEP,
        "pageup" => at - (view - STEP).max(STEP),
        "pagedown" => at + (view - STEP).max(STEP),
        "home" => 0.,
        "end" => max,
        _ => return None,
    };
    (max > 0.).then(|| to.clamp(0., max))
}

/// The whole rows an editor `free` high shows.
fn rows_in(free: f32) -> usize {
    (((free - PADDING) / LINE).max(1.) as usize).min(MAX_ROWS)
}

/// How far to move `part` so that it is in `view`, its top first where it is the higher of the two.
fn nudge(part: (f32, f32), view: (f32, f32)) -> f32 {
    if part.0 < view.0 { view.0 - part.0 } else { (view.1 - part.1).min(0.).max(view.0 - part.0) }
}

#[cfg(test)]
mod tests {
    use super::{MAX_ROWS, nudge, rows_in, scrolled};

    #[test]
    fn keys_reach_both_ends_of_an_asks_text() {
        assert_eq!([scrolled("down", 0., 120., 100.), scrolled("down", 80., 120., 100.)], [Some(40.), Some(100.)]);
        assert_eq!([scrolled("up", 100., 120., 100.), scrolled("up", 20., 120., 100.)], [Some(60.), Some(0.)]);
        assert_eq!([scrolled("pagedown", 0., 120., 300.), scrolled("pageup", 100., 120., 300.)], [Some(80.), Some(20.)]);
        assert_eq!([scrolled("end", 0., 120., 100.), scrolled("home", 100., 120., 100.)], [Some(100.), Some(0.)]);
        assert_eq!([scrolled("end", 0., 120., 0.), scrolled("enter", 0., 120., 100.)], [None, None], "nothing to scroll, and no key of its own");
    }

    #[test]
    fn an_editor_grows_by_whole_rows_to_the_room_there_is() {
        assert_eq!([rows_in(69.), rows_in(70.), rows_in(87.)], [2, 3, 3]);
        assert_eq!([rows_in(0.), rows_in(-40.)], [1, 1], "the caret's row stays");
        assert_eq!(rows_in(2000.), MAX_ROWS);
    }

    #[test]
    fn a_picked_choice_comes_into_view() {
        let view = (100., 300.);
        assert_eq!([nudge((120., 200.), view), nudge((260., 340.), view), nudge((60., 90.), view)], [0., -40., 40.]);
        assert_eq!(nudge((250., 600.), view), -150., "one higher than the view shows its start");
    }
}
