use crate::desktop::chrome::RAIL;
use gpui_kit::*;
use theme::*;

pub(crate) const GAP: f32 = 8.;
const CARD_RADIUS: f32 = 12.;

/// GPUI paints a shadow under a translucent fill too, so a hairline stands in for the ring and shadow there.
fn card(fill: Hsla) -> Div {
    let card = div().h_full().flex().rounded(px(CARD_RADIUS)).bg(fill);
    if fill.a < 1. {
        card.border(px(0.5)).border_color(HAIRLINE)
    } else {
        card.shadow(vec![ui::ring(SEPARATOR, 0.5), ui::shadow(rgba(0x0000000d), 1., 2.), ui::shadow(rgba(0x00000014), 6., 20.)])
    }
}

/// `SURFACE` turns to a faint tint over glass; a wash keeps the page's solid colour.
pub(crate) fn fill(washed: bool) -> Hsla {
    if is_dark() && !washed { SURFACE.into() } else { crate::spaces::wash::card_fill() }
}

fn left_inset(beside: f32) -> f32 {
    GAP * (1. - (beside / RAIL).clamp(0., 1.))
}

/// How wide a page card is in a window `viewport` px wide, with `beside` px of the lead column out and no panel.
pub(crate) fn page_width(viewport: f32, beside: f32) -> f32 {
    viewport - beside - left_inset(beside) - GAP
}

fn panel_gap(width: f32) -> f32 {
    GAP.min(width.max(0.))
}

pub(crate) fn cards(page: Option<AnyElement>, panel: Option<(Div, f32)>, beside: f32, fill: Hsla) -> Div {
    let page = page.map(|p| card(fill).flex_1().min_w_0().child(p));
    // A shut panel stays drawn, as its edge's drag listener is what opens it again.
    let panel = panel.map(|(p, w)| if w > 0. { card(fill).flex_none().ml(px(panel_gap(w))).child(p) } else { div().flex_none().child(p) });
    div().flex_1().min_w_0().h_full().p(px(GAP)).pl(px(left_inset(beside))).flex().children(page).children(panel)
}

/// A fill painted to a card's edges would square off its corners.
pub(crate) fn corners<E: Styled>(e: E) -> E {
    e.rounded(px(CARD_RADIUS))
}

#[cfg(test)]
mod tests {
    use super::{GAP, left_inset, page_width, panel_gap};
    use crate::desktop::chrome::RAIL;

    #[test]
    fn the_cards_sit_a_gap_from_the_window_edge_and_meet_the_sidebar() {
        assert_eq!([0., RAIL / 2., RAIL, 300.].map(left_inset), [GAP, GAP / 2., 0., 0.]);
    }

    #[test]
    fn a_page_card_loses_its_gaps_from_the_window_width() {
        assert_eq!([page_width(1000., 0.), page_width(1000., 320.)], [1000. - 2. * GAP, 680. - GAP]);
    }

    #[test]
    fn a_shut_panel_leaves_no_gap_and_an_open_one_a_whole_gap() {
        assert_eq!([0., 3., 334.].map(panel_gap), [0., 3., GAP]);
    }
}
