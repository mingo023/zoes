use gpui_kit::*;
use std::path::PathBuf;
use theme::*;

/// A light tint over the prompt page's wallpaper, where only the prompt sits above it.
pub(crate) const PROMPT_PAGE_TINT: f32 = 0.25;

pub(crate) fn veil() -> Hsla {
    page_fill().opacity(if is_dark() { 0.6 } else { 0.7 })
}

/// The page's own colour, which the backdrops dissolve into: dark pages are glass, so the solid window colour stands in.
fn page_fill() -> Hsla {
    if is_dark() { WINDOW_SOLID.into() } else { PAGE.into() }
}

fn backdrop_image(path: String) -> Img {
    img(PathBuf::from(path)).size_full().object_fit(ObjectFit::Cover).dithered()
}

pub(crate) fn backdrop(path: String, tint: f32) -> impl IntoElement {
    let page = page_fill();
    div()
        .absolute()
        .inset_0()
        .child(backdrop_image(path))
        .child(div().absolute().inset_0().bg(page.opacity(tint)))
        .child(div().absolute().inset_0().bg(linear_gradient(180., linear_color_stop(page.opacity(0.), 0.45), linear_color_stop(page, 1.))))
}

/// A chat's backdrop: the page's colour lies `dim` thick over a `band` wide strip under the text, and eases out to clear at both sides.
pub(crate) fn chat_backdrop(path: String, band: f32, dim: f32) -> impl IntoElement {
    let page = page_fill();
    div()
        .absolute()
        .inset_0()
        .child(backdrop_image(path))
        .child(div().absolute().inset_0().flex().child(side(page, dim, false)).child(div().w(px(band)).bg(page.opacity(dim))).child(side(page, dim, true)))
}

/// Strips a side's fade is drawn in: a GPUI gradient holds two stops, so the curve is laid down piece by piece.
const FADE_STRIPS: usize = 8;

/// The share of the dim `t` of the way from a side's outer edge (0) to the text (1). Flat at both ends, so the fade meets
/// the clear picture and the band with no edge to see, where a straight ramp shows a line at each end.
fn fade(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// One side of the band; `right` mirrors it.
fn side(page: Hsla, dim: f32, right: bool) -> Div {
    let at = |i: usize| page.opacity(dim * fade(i as f32 / FADE_STRIPS as f32));
    let strips = (0..FADE_STRIPS).map(move |i| {
        let (from, to) = if right { (at(FADE_STRIPS - i), at(FADE_STRIPS - i - 1)) } else { (at(i), at(i + 1)) };
        div().flex_1().bg(linear_gradient(90., linear_color_stop(from, 0.), linear_color_stop(to, 1.)))
    });
    div().flex_1().flex().children(strips)
}

/// A prompt page: a centred column, over the wallpaper when there is one.
pub(crate) fn prompt_page(background: Option<String>, id: &'static str, content: Div) -> Div {
    let body = div().id(id).relative().flex_1().flex().flex_col().items_center().justify_center().pt(px(72.)).px(px(24.)).pb(px(56.));
    let content = content.relative().w_full().max_w(px(600.));
    div().flex_1().flex().flex_col().child(body.children(background.map(|path| backdrop(path, PROMPT_PAGE_TINT))).child(content))
}

#[cfg(test)]
mod tests {
    use super::fade;

    #[test]
    fn the_fade_rises_from_clear_to_the_full_dim_and_lies_flat_at_both_ends() {
        let steps: Vec<f32> = (0..=100).map(|i| fade(i as f32 / 100.)).collect();
        assert_eq!((steps[0], steps[100]), (0., 1.));
        assert!(steps.windows(2).all(|w| w[1] >= w[0]));
        assert!(steps[1] < 0.001 && 1. - steps[99] < 0.001);
    }
}
