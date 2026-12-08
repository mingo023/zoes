//! The collapsed sidebar as a drawer: resting the pointer on the rail's right edge floats the sidebar in over the page,
//! and it leaves again once the pointer does.

use crate::desktop::Desktop;
use crate::desktop::chrome::{LIGHTS_AT, LIGHTS_TOP, Layout, RAIL, Screen};
use crate::region;
use gpui_kit::*;
use std::time::{Duration, Instant};
use theme::*;

/// How long the pointer rests on the edge before the drawer comes out, so passing over it does nothing.
const DWELL: Duration = Duration::from_millis(300);
/// How long the drawer stays after the pointer leaves, so a slip past its edge doesn't shut it.
const LINGER: Duration = Duration::from_millis(280);
const EDGE: f32 = 8.;
const INSET: f32 = 6.;
const SLIDE: Duration = Duration::from_millis(220);

#[derive(Clone, Copy)]
pub(crate) enum Spot {
    Edge,
    Drawer,
    /// The title strip, which paints over the drawer's top and so takes the pointer from it.
    Strip,
}

#[derive(Default)]
pub(crate) struct Drawer {
    pub(crate) open: bool,
    edge: bool,
    over: bool,
    strip: bool,
    /// Bumped by each move on or off the edge or the drawer; a wait settles only if none came after it.
    turn: u64,
    /// How many times it has come out, keying its slide so each opening plays it.
    opened: u64,
    wait: Option<Task<()>>,
    /// A wait is pending, so nothing else need settle it.
    waiting: bool,
    /// When it last came out or went back in.
    moved_at: Option<Instant>,
    /// The zoom the window's traffic lights were last placed for.
    lights: Option<f32>,
}

impl Drawer {
    /// Notes the pointer on or off `spot`, returning the turn the wait it starts settles.
    fn point(&mut self, spot: Spot, on: bool) -> u64 {
        match spot {
            Spot::Edge => self.edge = on,
            Spot::Drawer => self.over = on,
            Spot::Strip => self.strip = on,
        }
        self.turn += 1;
        self.waiting = true;
        self.turn
    }

    /// Whether it is out with nothing holding it and no wait pending, as once a menu it opened shuts with the pointer
    /// already gone: nothing moves, so only another wait puts it away.
    fn unheld(&self, menu: bool) -> bool {
        self.open && !self.waiting && !self.wanted(menu)
    }

    /// Starts another wait on the current turn, returning it.
    fn recheck(&mut self) -> u64 {
        self.waiting = true;
        self.turn
    }

    /// Whether the drawer should be out: the pointer on the edge, or on the open drawer or a menu it opened.
    fn wanted(&self, menu: bool) -> bool {
        self.edge || (self.open && (self.over || self.strip || menu))
    }

    /// Opens or shuts the drawer `now` as the pointer wants, if nothing moved since `turn`; returns whether it changed.
    fn settle(&mut self, turn: u64, menu: bool, now: Instant) -> bool {
        if turn != self.turn {
            return false;
        }
        self.waiting = false;
        if self.open == self.wanted(menu) {
            return false;
        }
        self.open = !self.open;
        self.opened += self.open as u64;
        self.moved_at = Some(now);
        true
    }

    /// Whether it is still sliding back in, `now`.
    fn leaving(&self, now: Instant) -> bool {
        !self.open && self.moved_at.is_some_and(|t| now.duration_since(t) < SLIDE)
    }

    /// Shuts it at once, with no slide back in.
    pub(crate) fn shut(&mut self) {
        (self.open, self.edge, self.over, self.strip, self.wait, self.waiting, self.moved_at) = (false, false, false, false, None, false, None);
    }
}

impl Desktop {
    fn drawer_shown(&self, cx: &App) -> bool {
        self.layout == Layout::Focus && self.screen != Screen::Settings && self.sidebar.read(cx).lead.at() == 0.
    }

    /// A menu opened from the drawer, which holds it out while the pointer is on the menu.
    fn drawer_menu(&self, cx: &App) -> bool {
        self.row_menu.is_some() || self.sidebar.read(cx).menu_open(cx)
    }

    pub(super) fn point_drawer(&mut self, spot: Spot, on: bool, cx: &mut Context<Self>) {
        let turn = self.sidebar.update(cx, |s, _| s.drawer.point(spot, on));
        self.wait_drawer(turn, cx);
    }

    fn wait_drawer(&mut self, turn: u64, cx: &mut Context<Self>) {
        let open = self.sidebar.read(cx).drawer.open;
        let wait = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(if open { LINGER } else { DWELL }).await;
            this.update(cx, |d, cx| {
                let menu = d.drawer_menu(cx);
                if d.sidebar.update(cx, |s, _| s.drawer.settle(turn, menu, Instant::now())) {
                    cx.notify();
                }
            })
            .ok();
        });
        self.sidebar.update(cx, |s, _| s.drawer.wait = Some(wait));
    }

    /// Shuts a drawer that can no longer show, as when Settings opens from it, and puts away one nothing holds.
    pub(crate) fn sync_drawer(&mut self, cx: &mut Context<Self>) {
        if self.sidebar.read(cx).drawer.open && !self.drawer_shown(cx) {
            self.sidebar.update(cx, |s, _| s.drawer.shut());
        }
        let menu = self.drawer_menu(cx);
        if self.sidebar.read(cx).drawer.unheld(menu) {
            let turn = self.sidebar.update(cx, |s, _| s.drawer.recheck());
            self.wait_drawer(turn, cx);
        }
    }

    /// Places the traffic lights in the title strip for the window's zoom: AppKit zooms where they sit.
    #[cfg_attr(not(target_os = "macos"), expect(unused_variables, reason = "only macOS has traffic lights"))]
    pub(crate) fn sync_lights(&mut self, window: &mut Window, cx: &mut App) {
        let zoom = self.store.appearance.zoom_factor();
        if self.sidebar.read(cx).drawer.lights != Some(zoom) {
            self.sidebar.update(cx, |s, _| s.drawer.lights = Some(zoom));
            #[cfg(target_os = "macos")]
            window.set_traffic_light_position(point(px(LIGHTS_AT * zoom), px(LIGHTS_TOP * zoom)));
        }
    }

    /// The left edge that brings the drawer out, and the drawer while it's out or sliding back in.
    pub(crate) fn drawer(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        if !self.drawer_shown(cx) {
            return None;
        }
        let edge = div()
            .id("drawer-edge")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(RAIL))
            .w(px(EDGE))
            .on_hover(cx.listener(|this, on: &bool, _, cx| this.point_drawer(Spot::Edge, *on, cx)));
        let drawer = &self.sidebar.read(cx).drawer;
        let (open, opened) = (drawer.open, drawer.opened);
        let panel = (open || drawer.leaving(Instant::now())).then(|| {
            self.sync_aside(cx);
            let width = self.aside_width();
            div()
                .id("drawer")
                .occlude()
                .absolute()
                .top(px(INSET))
                .bottom(px(INSET))
                .w(px(width))
                .flex()
                .rounded(px(12.))
                .overflow_hidden()
                .bg(crate::spaces::wash::card_fill())
                .children(self.wash_layer(window))
                .shadow(vec![ui::ring(SEPARATOR_STRONG, 0.5), ui::shadow(rgba(0x00000014), 2., 8.), ui::shadow(rgba(0x0000002e), 12., 40.)])
                // Typing in its filter would otherwise read as the pointer leaving.
                .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                .on_hover(cx.listener(|this, on: &bool, _, cx| this.point_drawer(Spot::Drawer, *on, cx)))
                .child(div().flex_none().h_full().child(region::cached(&self.sidebar, region::column(width))))
                .with_animation(
                    (if open { "drawer-in" } else { "drawer-out" }, opened as usize),
                    Animation::new(SLIDE).with_easing(ease_out_quint()),
                    move |d, t| d.left(px(RAIL + INSET - (RAIL + width + INSET) * if open { 1. - t } else { t })),
                )
        });
        Some(div().absolute().inset_0().child(edge).children(panel))
    }
}

#[cfg(test)]
mod tests {
    use super::{Drawer, SLIDE, Spot};
    use std::time::Instant;

    #[test]
    fn the_drawer_comes_out_only_if_the_pointer_is_still_on_the_edge_when_the_wait_ends() {
        let now = Instant::now();
        let mut d = Drawer::default();
        let turn = d.point(Spot::Edge, true);
        assert!(d.settle(turn, false, now));
        assert!(d.open);

        let mut d = Drawer::default();
        let turn = d.point(Spot::Edge, true);
        d.point(Spot::Edge, false);
        assert!(!d.settle(turn, false, now), "a wait a later move overtook settles nothing");
        assert!(!d.open);
    }

    #[test]
    fn the_open_drawer_stays_while_the_pointer_is_on_the_title_strip_over_it() {
        let now = Instant::now();
        let mut d = Drawer::default();
        let turn = d.point(Spot::Edge, true);
        d.settle(turn, false, now);
        d.point(Spot::Strip, true);
        let turn = d.point(Spot::Edge, false);
        assert!(!d.settle(turn, false, now));
        let turn = d.point(Spot::Strip, false);
        assert!(d.settle(turn, false, now));
        assert!(!d.open);
    }

    #[test]
    fn the_title_strip_alone_does_not_bring_the_drawer_out() {
        let mut d = Drawer::default();
        let turn = d.point(Spot::Strip, true);
        assert!(!d.settle(turn, false, Instant::now()));
        assert!(!d.open);
    }

    #[test]
    fn the_open_drawer_stays_while_the_pointer_is_on_it_or_a_menu_it_opened() {
        let now = Instant::now();
        let mut d = Drawer::default();
        let turn = d.point(Spot::Edge, true);
        d.settle(turn, false, now);
        d.point(Spot::Drawer, true);
        let turn = d.point(Spot::Edge, false);
        assert!(!d.settle(turn, false, now));
        let turn = d.point(Spot::Drawer, false);
        assert!(!d.settle(turn, true, now), "a menu still open holds it");
        assert!(d.settle(turn, false, now));
        assert!(!d.open);
    }

    #[test]
    fn the_pointer_resting_in_the_drawer_alone_never_brings_it_out() {
        let now = Instant::now();
        let mut d = Drawer::default();
        let turn = d.point(Spot::Drawer, true);
        assert!(!d.settle(turn, false, now));
    }

    #[test]
    fn the_drawer_slides_back_in_when_the_pointer_leaves_but_not_when_it_is_pinned() {
        let now = Instant::now();
        let mut d = Drawer::default();
        let turn = d.point(Spot::Edge, true);
        d.settle(turn, false, now);
        let turn = d.point(Spot::Edge, false);
        d.settle(turn, false, now);
        assert!(d.leaving(now + SLIDE / 2));
        assert!(!d.leaving(now + SLIDE), "gone once the slide ends");

        let mut d = Drawer::default();
        let turn = d.point(Spot::Edge, true);
        d.settle(turn, false, now);
        d.shut();
        assert!(!d.leaving(now));
    }

    #[test]
    fn a_drawer_a_closed_menu_no_longer_holds_waits_to_go_again() {
        let now = Instant::now();
        let mut d = Drawer::default();
        let turn = d.point(Spot::Edge, true);
        d.settle(turn, false, now);
        d.point(Spot::Drawer, true);
        d.point(Spot::Edge, false);
        let turn = d.point(Spot::Drawer, false);
        assert!(!d.unheld(true), "a wait is still pending");
        assert!(!d.settle(turn, true, now), "the menu holds it");
        assert!(!d.unheld(true));
        assert!(d.unheld(false), "the menu shut with the pointer gone");
        let turn = d.recheck();
        assert!(!d.unheld(false));
        assert!(d.settle(turn, false, now));
        assert!(!d.open);
    }
}
