use gpui_kit::*;
use std::time::{Duration, Instant};

/// The list's padding over and under its rows.
pub(super) const TOP: f32 = 8.;
pub(super) const BOTTOM: f32 = 24.;
const TIME: Duration = Duration::from_millis(280);
/// How far under its place a new row starts.
const RISE: f32 = 12.;

fn ease(t: f32) -> f32 {
    ui::ease::cubic_bezier(0.23, 1., 0.32, 1.)(t)
}

/// A chat's move to its end once rows were added there: it scrolls up by their height as they rise into place.
#[derive(Debug, PartialEq)]
pub(super) struct Glide {
    /// The first of the new rows, by its id.
    pub(super) row: String,
    /// Where the scroll began and when; `None` until the new rows are measured.
    from: Option<(f32, Instant)>,
}

impl Glide {
    pub(super) fn new(row: String) -> Self {
        Self { row, from: None }
    }

    /// Where the chat, scrolled to `at`, is to be scrolled now that its end is at `end`; `None` once it is there, or
    /// where that is too far to follow by eye.
    fn step(&mut self, at: f32, end: f32, viewport: f32, now: Instant) -> Option<f32> {
        let (from, began) = *self.from.get_or_insert((at, now));
        let t = now.saturating_duration_since(began).as_secs_f32() / TIME.as_secs_f32();
        (t < 1. && end - from <= viewport * 1.5).then(|| from + (end - from).max(0.) * ease(t))
    }

    /// How far under their place the new rows still are.
    pub(super) fn rise(&self, now: Instant) -> f32 {
        let t = self.from.map_or(0., |(_, began)| now.saturating_duration_since(began).as_secs_f32() / TIME.as_secs_f32());
        RISE * (1. - ease(t.min(1.)))
    }
}

/// Moves `list` on by a frame of `held`, whose first new row is the row `ix`.
pub(super) fn follow(held: &mut Option<Glide>, ix: usize, list: &ListState, window: &mut Window) {
    let Some(glide) = held else { return };
    // A row is measured by the frame after the one it came in.
    if glide.from.is_none() && !list.laid_out(ix) {
        return window.request_animation_frame();
    }
    let viewport = f32::from(list.viewport_bounds().size.height);
    let at = -f32::from(list.scroll_px_offset_for_scrollbar().y);
    let end = (f32::from(list.laid_out_height_from(0)) + TOP + BOTTOM - viewport).max(0.);
    match glide.step(at, end, viewport, Instant::now()) {
        Some(to) => {
            list.scroll_by(px((to - at).max(0.)));
            window.request_animation_frame();
        }
        None => {
            *held = None;
            list.set_follow_mode(FollowMode::Tail);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Glide, RISE, TIME};
    use std::time::Instant;

    #[test]
    fn a_chat_scrolls_to_its_new_end_as_what_is_new_rises_into_place() {
        let (mut glide, t0) = (Glide::new("a".into()), Instant::now());
        assert_eq!(glide.rise(t0), RISE);
        assert_eq!(glide.step(100., 190., 600., t0), Some(100.));
        let half = glide.step(100., 190., 600., t0 + TIME / 2).unwrap_or_default();
        assert!(half > 145. && half < 190., "eases out: {half}");
        assert!(glide.rise(t0 + TIME / 2) < RISE / 2.);
        assert_eq!((glide.step(half, 190., 600., t0 + TIME), glide.rise(t0 + TIME)), (None, 0.));
    }

    #[test]
    fn a_chat_too_short_to_scroll_stays_put_and_one_read_far_up_jumps() {
        let t0 = Instant::now();
        assert_eq!(Glide::new("a".into()).step(0., 0., 600., t0), Some(0.));
        assert_eq!(Glide::new("a".into()).step(0., 5000., 600., t0), None);
    }
}
