//! Keeps all of an ask in reach where the chat is too small for it: its text scrolls, by wheel or key, over a footer
//! that stays.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::*;
use ui::nested_scroll::Wheeled;

const STEP: f32 = 40.;

/// The scroll of an ask's text, and of the area inside it.
#[derive(Clone, Default)]
pub(super) struct AskScroll {
    pub(super) all: ScrollHandle,
    pub(super) wheeled: Wheeled,
    pub(super) inner: ScrollHandle,
    pub(super) inner_wheeled: Wheeled,
}

impl AskScroll {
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
        let scroll = self.all.clone();
        canvas(
            |_, _, _| {},
            move |part, _, window, _| {
                let view = scroll.bounds();
                let by = nudge((f32::from(part.top()), f32::from(part.bottom())), (f32::from(view.top()), f32::from(view.bottom())));
                if by != 0. {
                    scroll.set_offset(scroll.offset() + point(px(0.), px(by)));
                    window.refresh();
                }
            },
        )
        .absolute()
        .size_full()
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

/// How far to move `part` so that it is in `view`, its top first where it is the higher of the two.
fn nudge(part: (f32, f32), view: (f32, f32)) -> f32 {
    if part.0 < view.0 { view.0 - part.0 } else { (view.1 - part.1).min(0.).max(view.0 - part.0) }
}

#[cfg(test)]
mod tests {
    use super::{nudge, scrolled};

    #[test]
    fn keys_reach_both_ends_of_an_asks_text() {
        assert_eq!([scrolled("down", 0., 120., 100.), scrolled("down", 80., 120., 100.)], [Some(40.), Some(100.)]);
        assert_eq!([scrolled("up", 100., 120., 100.), scrolled("up", 20., 120., 100.)], [Some(60.), Some(0.)]);
        assert_eq!([scrolled("pagedown", 0., 120., 300.), scrolled("pageup", 100., 120., 300.)], [Some(80.), Some(20.)]);
        assert_eq!([scrolled("end", 0., 120., 100.), scrolled("home", 100., 120., 100.)], [Some(100.), Some(0.)]);
        assert_eq!([scrolled("end", 0., 120., 0.), scrolled("enter", 0., 120., 100.)], [None, None], "nothing to scroll, and no key of its own");
    }

    #[test]
    fn a_picked_choice_comes_into_view() {
        let view = (100., 300.);
        assert_eq!([nudge((120., 200.), view), nudge((260., 340.), view), nudge((60., 90.), view)], [0., -40., 40.]);
        assert_eq!(nudge((250., 600.), view), -150., "one higher than the view shows its start");
    }
}
