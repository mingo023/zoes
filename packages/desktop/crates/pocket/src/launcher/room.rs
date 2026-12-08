use crate::desktop::shell::{DOCKED_MIN, GAP, PAGE_MIN};
use crate::glide::spring;
use gpui_kit::SpringConfig;
use std::collections::VecDeque;
use std::time::Instant;
use store::prefs::panels::Side;

pub(crate) const MIN: f32 = 260.;
const MAIN_MIN: f32 = 380.;
const CHAT_MIN: f32 = 420.;
const DRAG_MAX: f32 = 560.;
const SHUT_BELOW: f32 = 180.;
/// At or under this the card shows only the active tab's label.
pub(crate) const NARROW: f32 = 380.;
pub(crate) const OPEN_RESPONSE: f32 = 0.38;
pub(crate) const FIRST_RESPONSE: f32 = 0.42;
/// From this wide a preview sits beside the list rather than over it.
pub(crate) const WIDE: f32 = 620.;
/// The list's width beside a preview.
pub(crate) const PEEK_LIST: f32 = 260.;
const PREVIEW: f32 = 720.;

/// The span the card fits in beside a docked panel: the page and the docked panel at their narrowest stand in for the chat's minimum.
pub(crate) fn docked_span(span: f32) -> f32 {
    span - (PAGE_MIN + GAP + DOCKED_MIN - MAIN_MIN)
}

/// What a panel that wants `want` asks for while it previews a file.
pub(crate) fn asks(want: f32, previewing: bool) -> f32 {
    if previewing { want.max(PREVIEW) } else { want }
}

/// The width a panel opens at before the user drags it: what its content needs.
pub(crate) fn opens_at(side: Side) -> f32 {
    match side {
        Side::Sessions => 320.,
        Side::Files => 300.,
        Side::Changes => 340.,
        Side::PullRequest => 360.,
        Side::Browser => 600.,
        Side::Terminal => 520.,
    }
}

/// The widest the card may be with `span` px for the page and the card, so the page keeps `MAIN_MIN`.
fn room(span: f32) -> f32 {
    span - GAP - MAIN_MIN
}

/// The card's width when it asks for `want` in `span`, expanded or not: `None` when even the narrowest would squeeze the page.
pub(crate) fn fit(want: f32, expanded: bool, span: f32) -> Option<f32> {
    let want = if expanded { want.max(span - GAP - CHAT_MIN) } else { want };
    (room(span) >= MIN).then(|| want.clamp(MIN, room(span)))
}

fn rubber(over: f32, dim: f32) -> f32 {
    const C: f32 = 0.55;
    over * dim * C / (dim + C * over.abs())
}

/// How far a throw at `v` px a second carries once let go.
fn project(v: f32) -> f32 {
    const DECAY: f32 = 0.99;
    v / 1000. * DECAY / (1. - DECAY)
}

/// The card's edge held by the pointer: it tracks 1:1, gives past the widest, and remembers the last moves for the throw.
#[derive(Clone, Debug)]
pub(crate) struct EdgeDrag {
    from: f32,
    width: f32,
    max: f32,
    moves: VecDeque<(Instant, f32)>,
}

/// Where a let-go edge lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Landing {
    /// Pressed and let go without a move: the width stays the panel's own.
    Still,
    Shut {
        velocity: f32,
    },
    At {
        width: f32,
        velocity: f32,
    },
}

impl EdgeDrag {
    /// Grabbed at window x `from` with the card `width` wide, in `span`. A card opened wider than a drag reaches keeps its width.
    pub(crate) fn new(from: f32, width: f32, span: f32) -> Self {
        Self { from, width, max: room(span).clamp(MIN, DRAG_MAX.max(width)), moves: VecDeque::new() }
    }

    /// The card's drawn width with the pointer at window x `x`.
    pub(crate) fn shown(&self, x: f32) -> f32 {
        let w = self.width - (x - self.from);
        if w > self.max { self.max + rubber(w - self.max, 300.) } else { w }
    }

    pub(crate) fn moved(&mut self, x: f32, at: Instant) -> f32 {
        let shown = self.shown(x);
        self.moves.push_back((at, shown));
        if self.moves.len() > 6 {
            self.moves.pop_front();
        }
        shown
    }

    fn velocity(&self) -> f32 {
        match (self.moves.front(), self.moves.back()) {
            (Some(&(t0, a)), Some(&(t1, b))) if t1 > t0 => (b - a) / t1.duration_since(t0).as_secs_f32(),
            _ => 0.,
        }
    }

    /// Lets go with the card drawn `at` wide: it shuts when the throw lands it under `SHUT_BELOW`.
    pub(crate) fn release(&self, at: f32) -> Landing {
        if self.moves.iter().all(|&(_, w)| w == self.width) {
            return Landing::Still;
        }
        let velocity = self.velocity();
        let landing = at + project(velocity);
        if landing < SHUT_BELOW { Landing::Shut { velocity } } else { Landing::At { width: landing.clamp(MIN, self.max), velocity } }
    }
}

/// The spring a let-go edge settles on: a fast throw overshoots a little.
pub(crate) fn settle(velocity: f32) -> SpringConfig {
    spring(if velocity.abs() > 300. { 0.82 } else { 1. }, 0.36)
}

#[cfg(test)]
mod tests {
    use super::{DOCKED_MIN, EdgeDrag, GAP, Landing, MIN, PAGE_MIN, asks, docked_span, fit, opens_at};
    use std::time::{Duration, Instant};
    use store::prefs::panels::Side;

    #[test]
    fn beside_a_docked_panel_the_card_leaves_the_page_and_that_panel_their_narrowest() {
        let span = 1000.;
        let card = fit(1000., false, docked_span(span)).unwrap();
        assert_eq!(span - card - GAP, PAGE_MIN + GAP + DOCKED_MIN);
        assert_eq!(fit(320., false, docked_span(span)), Some(320.));
    }

    #[test]
    fn a_previewing_panel_asks_for_720_unless_it_is_wider() {
        assert_eq!([asks(340., true), asks(800., true), asks(340., false)], [720., 800., 340.]);
    }

    #[test]
    fn a_panel_opens_at_its_own_width() {
        let span = 2000.;
        assert_eq!(Side::ALL.map(|s| fit(opens_at(s), false, span)), [320., 300., 340., 360., 600., 520.].map(Some));
    }

    #[test]
    fn the_main_area_keeps_380_before_the_panel_closes() {
        let span = |main: f32, card: f32| main + GAP + card;
        assert_eq!(fit(600., false, span(380., 400.)), Some(400.));
        assert_eq!(fit(300., false, span(380., MIN)), Some(MIN));
        assert_eq!(fit(300., false, span(379., MIN)), None);
    }

    #[test]
    fn expand_leaves_the_chat_420() {
        let span = 1400.;
        assert_eq!(fit(340., true, span), Some(span - GAP - 420.));
        assert_eq!(fit(1200., true, span), Some(span - GAP - 380.), "a wider ask still leaves the main area 380");
    }

    #[test]
    fn a_dragged_edge_tracks_the_pointer_and_gives_past_the_widest() {
        let drag = EdgeDrag::new(1000., 340., 2000.);
        assert_eq!([drag.shown(1000.), drag.shown(900.), drag.shown(1100.)], [340., 440., 240.]);
        let past = drag.shown(1000. - 400.);
        assert!(past > 560. && past < 740., "rubber-banded, {past}");
    }

    #[test]
    fn a_press_on_the_edge_without_a_move_changes_no_width() {
        let t = Instant::now();
        let mut browser = EdgeDrag::new(1000., 600., 2000.);
        let at = browser.moved(1000., t);
        assert!(matches!(browser.release(at), Landing::Still));
        assert!(matches!(EdgeDrag::new(1000., 340., 2000.).release(340.), Landing::Still));
    }

    #[test]
    fn a_slow_release_keeps_its_width_and_a_throw_toward_the_edge_shuts_the_panel() {
        let t = Instant::now();
        let mut slow = EdgeDrag::new(1000., 340., 2000.);
        slow.moved(1000., t);
        let at = slow.moved(1010., t + Duration::from_millis(500));
        assert!(matches!(slow.release(at), Landing::At { width, .. } if (width - 328.).abs() < 1.));
        let mut thrown = EdgeDrag::new(1000., 340., 2000.);
        thrown.moved(1000., t);
        let at = thrown.moved(1060., t + Duration::from_millis(40));
        assert!(matches!(thrown.release(at), Landing::Shut { velocity } if velocity < 0.));
    }
}
