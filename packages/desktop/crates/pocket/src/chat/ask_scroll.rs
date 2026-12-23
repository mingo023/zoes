//! Keeps all of an ask in reach: its text scrolls, by wheel or key, over a footer that stays.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::*;

const STEP: f32 = 40.;

/// The scroll of an ask's text.
#[derive(Clone, Default)]
pub(super) struct AskScroll {
    all: ScrollHandle,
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

#[cfg(test)]
mod tests {
    use super::scrolled;

    #[test]
    fn keys_reach_both_ends_of_an_asks_text() {
        assert_eq!([scrolled("down", 0., 120., 100.), scrolled("down", 80., 120., 100.)], [Some(40.), Some(100.)]);
        assert_eq!([scrolled("up", 100., 120., 100.), scrolled("up", 20., 120., 100.)], [Some(60.), Some(0.)]);
        assert_eq!([scrolled("pagedown", 0., 120., 300.), scrolled("pageup", 100., 120., 300.)], [Some(80.), Some(20.)]);
        assert_eq!([scrolled("end", 0., 120., 100.), scrolled("home", 100., 120., 100.)], [Some(100.), Some(0.)]);
        assert_eq!([scrolled("end", 0., 120., 0.), scrolled("enter", 0., 120., 100.)], [None, None], "nothing to scroll, and no key of its own");
    }
}
