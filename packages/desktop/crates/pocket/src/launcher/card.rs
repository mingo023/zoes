use crate::panels::drop::top_index;
use crate::panels::rect;
use crate::sidebar::rail::tipped;
use crate::slide::{Slide, slots};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::{Duration, Instant};
use store::prefs::panels::Side;
use theme::*;

pub(crate) const STRIP: f32 = 40.;
const RISE: Duration = Duration::from_millis(220);
const STAGGER: f32 = 18.;
const GAP: f32 = 2.;

/// How a panel names itself in its tab and on the launcher.
pub(crate) fn face(side: Side) -> (&'static str, &'static str, usize) {
    match side {
        Side::Sessions => ("Sessions", "sessions", 1),
        Side::Files => ("Files", "explorer", 2),
        Side::Changes => ("Changes", "branch", 3),
        Side::PullRequest => ("Pull request", "github", 4),
        Side::Browser => ("Browser", "globe", 5),
        Side::Terminal => ("Terminal", "terminal", 6),
    }
}

pub(crate) fn keys(n: usize) -> String {
    let shift = if crate::actions::PANEL_SHIFT.is_empty() { "" } else { "⇧" };
    ui::os_keys(&format!("{shift}⌥⌘{n}"))
}

#[derive(PartialEq, Clone, Copy)]
pub(crate) struct TabFace {
    pub(crate) side: Side,
    pub(crate) count: usize,
    /// The panel wants the user: a pull request with a failed check, a conflict or a review to answer.
    pub(crate) alert: bool,
}

#[derive(PartialEq)]
pub(crate) struct CardFrame {
    pub(crate) tabs: Vec<TabFace>,
    /// The panel whose body shows; `None` shows the launcher.
    pub(crate) shown: Option<Side>,
    /// The width the card is laid out at, its target, so its rows don't reflow while it slides.
    pub(crate) width: f32,
    pub(crate) expanded: bool,
    /// Bumped each time the launcher shows, so its rows rise in again.
    pub(crate) launches: usize,
}

#[derive(Clone, Copy)]
pub(crate) enum CardEvent {
    Pick(Side),
    Close(Side),
    Plus,
    Cancel,
    Toggle(Side),
    Expand,
    Hide,
    /// Puts `side` at this index of the strip.
    Place(Side, usize),
}

impl EventEmitter<CardEvent> for Card {}

/// The design's lift for what the pointer holds: a hairline ring over a soft drop.
pub(crate) fn lifted() -> Vec<BoxShadow> {
    vec![ui::ring(rgba(0xffffff1a), 0.5), ui::shadow(rgba(0x00000066), 8., 24.)]
}

/// What a panel drag carries, from a tab, a launcher row or the docked panel's tab.
pub(crate) struct PanelDrag(pub(crate) Side);

/// The pill under the pointer while a panel is dragged off the strip.
pub(crate) struct Chip {
    side: Side,
    grab: Point<Pixels>,
    pub(crate) shown: bool,
}

impl Chip {
    pub(crate) fn new(side: Side, grab: Point<Pixels>, shown: bool) -> Self {
        Self { side, grab, shown }
    }
}

impl Render for Chip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.shown {
            return div().into_any_element();
        }
        let (label, glyph, _) = face(self.side);
        let chip = div()
            .relative()
            // gpui draws the view where its source sat under the pointer; this moves it so the pointer holds its icon.
            .left(self.grab.x - px(18.))
            .top(self.grab.y - px(17.))
            .h(px(34.))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .rounded(px(10.))
            .bg(POPOVER)
            .shadow(lifted())
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(13.))
            .text_color(TEXT)
            .child(icon(glyph, 15., TEXT_2))
            .child(label);
        if cx.reduce_motion() {
            return chip.into_any_element();
        }
        chip.with_animation("panel-chip-in", Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()), |d, t| d.opacity(t)).into_any_element()
    }
}

/// The right-hand card's tab strip, and the launcher under it when that shows; `Desktop` draws a panel's body.
pub(crate) struct Card {
    drawn: Option<CardFrame>,
    scroll: ScrollHandle,
    /// The tab held on the strip, and the others sliding out of its way.
    drag: Option<Slide>,
    /// The chip that stands in for the held tab once it leaves the strip.
    chip: Option<WeakEntity<Chip>>,
    /// A panel dragged in from outside the strip, and where it would land, while it is over the strip.
    pull: Option<(Side, usize)>,
    /// A drag began on the card, so Esc can call it off.
    lifted: bool,
    bounds: workspace::tree::Rect,
    focus: FocusHandle,
}

impl Card {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            drawn: None,
            scroll: ScrollHandle::new(),
            drag: None,
            chip: None,
            pull: None,
            lifted: false,
            bounds: Default::default(),
            focus: cx.focus_handle(),
        }
    }

    pub(crate) fn set(&mut self, frame: CardFrame, cx: &mut Context<Self>) {
        if self.drawn.as_ref() != Some(&frame) {
            self.drawn = Some(frame);
            crate::region::notify_after_draw(cx);
        }
    }

    /// Lets go of a held tab, or a panel over the strip, without moving it; true if one was held.
    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let held = std::mem::take(&mut self.lifted) | self.drag.take_if(|d| !d.released).is_some() | self.pull.take().is_some();
        if held {
            cx.notify();
        }
        held
    }

    /// A panel is held, from the card or over it.
    pub(crate) fn holding(&self) -> bool {
        self.lifted || self.drag.is_some() || self.pull.is_some()
    }

    fn over(&self, x: f32, y: f32) -> bool {
        let b = self.bounds;
        b.x <= x && x < b.x + b.w && b.y <= y && y < b.y + b.h
    }

    fn hold(&mut self, e: &DragMoveEvent<PanelDrag>, cx: &mut Context<Self>) {
        let (x, y) = (f32::from(e.event.position.x), f32::from(e.event.position.y));
        let over = self.over(x, y);
        if let Some(d) = self.drag.as_mut() {
            // A drag move comes every frame, moved or not; notifying on each would redraw forever.
            if d.away == over || (over && d.pointer != x) {
                cx.notify();
            }
            (d.pointer, d.away) = (x, !over);
            if let Some(chip) = self.chip.as_ref().and_then(WeakEntity::upgrade) {
                chip.update(cx, |c, cx| {
                    if c.shown == over {
                        c.shown = !over;
                        cx.notify();
                    }
                });
            }
            return;
        }
        let side = e.drag(cx).0;
        let n = self.drawn.as_ref().map_or(0, |f| f.tabs.iter().filter(|t| t.side != side).count());
        let pull = over.then(|| (side, top_index(&slots(&self.scroll, n), x)));
        if self.pull != pull {
            self.pull = pull;
            cx.notify();
        }
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.drag.as_mut() else { return };
        let side = self.drawn.as_ref().and_then(|f| f.tabs.get(d.from)).map(|t| t.side);
        if let (Some((from, to)), Some(side)) = (d.release(), side)
            && from != to
        {
            cx.emit(CardEvent::Place(side, to));
        }
        cx.notify();
    }

    fn drop_in(&mut self, cx: &mut Context<Self>) {
        if let Some((side, to)) = self.pull.take() {
            cx.emit(CardEvent::Place(side, to));
            cx.notify();
        }
    }

    /// ⌥← and ⌥→ move the shown tab a place along the strip.
    fn nudge(&mut self, key: &Keystroke, cx: &mut Context<Self>) {
        let step = match key.key.as_str() {
            "left" => -1,
            "right" => 1,
            _ => return,
        };
        let alt = Modifiers { alt: true, ..Modifiers::none() };
        let Some(f) = self.drawn.as_ref().filter(|_| key.modifiers == alt) else { return };
        let Some(i) = f.tabs.iter().position(|t| Some(t.side) == f.shown) else { return };
        let to = i.saturating_add_signed(step).min(f.tabs.len() - 1);
        if to != i {
            cx.emit(CardEvent::Place(f.tabs[i].side, to));
        }
        cx.stop_propagation();
    }
}

fn button(id: impl Into<ElementId>, name: &str, side: f32, glyph: f32) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(side))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .text_color(TEXT_2)
        .hover(|s| s.bg(FILL_2).text_color(TEXT))
        .active(|s| s.bg(FILL_3))
        .child(svg().path(format!("icons/{name}.svg")).size(px(glyph)).text_color(TEXT_2))
}

fn emit(ev: CardEvent) -> impl Fn(&mut Card, &ClickEvent, &mut Window, &mut Context<Card>) {
    move |_, _, _, cx| cx.emit(ev)
}

fn tab(f: &CardFrame, i: usize, t: TabFace, cx: &mut Context<Card>) -> Stateful<Div> {
    let (label, glyph, n) = face(t.side);
    let on = f.shown == Some(t.side);
    let bare = f.width <= super::room::NARROW && !on;
    let close = div()
        .id(("panel-tab-close", n))
        .size(px(18.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .when(!on, |d| d.invisible().group_hover("panel-tab", |s| s.visible()))
        .hover(|s| s.bg(FILL_3))
        .child(icon("x", 11., TEXT_3))
        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            cx.emit(CardEvent::Close(t.side));
        }));
    let tab = div()
        .id(("panel-tab", n))
        .group("panel-tab")
        .relative()
        .h(px(28.))
        .min_w_0()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(6.))
        .rounded(px(7.))
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(13.))
        .text_color(if on { TEXT } else { TEXT_2 })
        .when(on, |d| d.bg(FILL_3))
        .when(!on, |d| d.hover(|s| s.bg(FILL_1).text_color(TEXT_BODY)))
        .child(icon(glyph, 14., if on { TEXT } else { TEXT_2 }))
        // Else the strip's drag_area takes the press and moves the window.
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _: &MouseDownEvent, window, cx| {
                window.focus(&this.focus, cx);
                cx.stop_propagation();
            }),
        )
        .on_click(cx.listener(move |_, e: &ClickEvent, _, cx| cx.emit(if e.click_count() == 2 { CardEvent::Expand } else { CardEvent::Pick(t.side) })))
        .on_drag(PanelDrag(t.side), {
            let this = cx.weak_entity();
            move |_, grab, window, cx| {
                let pointer = f32::from(window.mouse_position().x);
                let chip = cx.new(|_| Chip::new(t.side, grab, false));
                this.update(cx, |this, _| {
                    this.drag = Some(Slide::new(i, grab.x.into(), pointer, GAP));
                    this.chip = Some(chip.downgrade());
                    this.lifted = true;
                })
                .ok();
                chip
            }
        });
    let tab = if bare {
        tab.px(px(8.))
    } else {
        tab.pl(px(8.))
            .pr(px(6.))
            .child(div().min_w_0().truncate().child(label))
            .when(t.count > 0, |d| d.child(div().text_size(px(11.)).text_color(TEXT_3).child(t.count.to_string())))
            .when(t.alert, |d| d.child(ui::dot(6., FAILED)))
            .child(close)
    };
    tipped(tab, format!("{label}  {}", keys(n)))
}

/// A panel dragged over the strip, drawn faint where it would land.
fn landing(side: Side) -> Div {
    let (label, glyph, _) = face(side);
    div()
        .h(px(28.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .px(px(8.))
        .rounded(px(7.))
        .bg(FILL_2)
        .opacity(0.6)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(13.))
        .child(icon(glyph, 14., TEXT_2))
        .child(label)
}

fn strip(card: &Card, f: &CardFrame, cx: &mut Context<Card>) -> Div {
    let ghost = f.shown.is_none().then(|| {
        div()
            .h(px(28.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .pl(px(8.))
            .pr(px(6.))
            .rounded(px(7.))
            .bg(FILL_3)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(13.))
            .child(icon("layout-grid", 13., TEXT))
            .child("New panel")
            .when(!f.tabs.is_empty(), |d| {
                d.child(
                    div()
                        .id("panel-ghost-close")
                        .size(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(5.))
                        .hover(|s| s.bg(FILL_3))
                        .child(icon("x", 11., TEXT_3))
                        .on_click(cx.listener(emit(CardEvent::Cancel))),
                )
            })
    });
    let plus = tipped(button("panel-plus", "plus", 24., 14.).ml(px(2.)).on_click(cx.listener(emit(CardEvent::Plus))), "Open a panel");
    let expand = f.shown.is_some().then(|| {
        let (glyph, tip) = if f.expanded { ("shrink", "Restore size") } else { ("expand", "Expand") };
        tipped(button("panel-expand", glyph, 20., 12.).on_click(cx.listener(emit(CardEvent::Expand))), format!("{tip}  {}", ui::os_keys("⌥⌘↩")))
    });
    let hide =
        tipped(button("panel-hide", "panel-right", 24., 14.).on_click(cx.listener(emit(CardEvent::Hide))), format!("Hide panels  {}", ui::os_keys("⌥⌘B")));
    let held = card.drag.as_ref().and_then(Slide::held);
    let offsets = card.drag.as_ref().map(|d| d.offsets.clone()).unwrap_or_default();
    let pull = card.pull;
    let mut tabs: Vec<AnyElement> = f
        .tabs
        .iter()
        .enumerate()
        .filter(|(_, t)| pull.is_none_or(|(side, _)| side != t.side))
        .map(|(i, t)| {
            let tab = tab(f, i, *t, cx).left(px(offsets.get(i).copied().unwrap_or(0.)));
            if held == Some(i) { deferred(tab.bg(FILL_3).shadow(lifted())).into_any_element() } else { tab.into_any_element() }
        })
        .collect();
    if let Some((side, at)) = pull {
        tabs.insert(at.min(tabs.len()), landing(side).into_any_element());
    }
    let row = div().id("panel-tabs").track_scroll(&card.scroll).overflow_x_scroll().min_w_0().flex().items_center().gap(px(GAP)).children(tabs);
    let this = cx.weak_entity();
    let measure = canvas(
        move |b, _, cx| {
            this.update(cx, |this, _| this.bounds = rect(b)).ok();
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0();
    crate::desktop::chrome::drag_area(div())
        .relative()
        .track_focus(&card.focus)
        .h(px(STRIP))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(2.))
        .px(px(6.))
        .overflow_hidden()
        .child(row)
        .children(ghost)
        .child(plus)
        .child(div().flex_1())
        .children(expand)
        .child(hide)
        .child(measure)
        .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| this.nudge(&e.keystroke, cx)))
}

/// Eases out like the design's cubic-bezier(.23, 1, .32, 1), starting `delay` of `total` in.
fn risen(delay: f32, total: f32) -> impl Fn(f32) -> f32 {
    move |t| {
        let t = ((t * total - delay) / (total - delay)).clamp(0., 1.);
        1. - (1. - t).powi(5)
    }
}

fn launcher(f: &CardFrame, cx: &mut Context<Card>) -> Div {
    let open: Vec<Side> = f.tabs.iter().map(|t| t.side).collect();
    let reduce = cx.reduce_motion();
    let rows = Side::ALL.into_iter().enumerate().map(|(i, side)| {
        let (label, glyph, n) = face(side);
        let delay = i as f32 * STAGGER;
        let total = RISE.as_millis() as f32 + delay;
        let row = div()
            .id(("panel-launch", n))
            .h(px(38.))
            .w_full()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .px(px(14.))
            .mb(px(6.))
            .rounded(px(9.))
            .bg(FILL_1)
            .hover(|s| s.bg(FILL_2))
            .active(|s| s.bg(FILL_3))
            .text_size(px(13.5))
            .child(icon(glyph, 16., TEXT_2))
            .child(label)
            .child(div().flex_1())
            .when(open.contains(&side), |d| {
                d.child(
                    div().flex().items_center().gap(px(6.)).mr(px(8.)).text_size(px(11.5)).text_color(TEXT_3).child(ui::dot(6., SUCCESS_TEXT)).child("Open"),
                )
            })
            .child(div().text_size(px(11.)).text_color(TEXT_4).child(keys(n)))
            .on_click(cx.listener(emit(CardEvent::Toggle(side))))
            .on_drag(PanelDrag(side), {
                let this = cx.weak_entity();
                move |_, grab, _, cx| {
                    this.update(cx, |this, _| this.lifted = true).ok();
                    cx.new(|_| Chip::new(side, grab, true))
                }
            });
        if reduce {
            return row.into_any_element();
        }
        row.with_animation(
            ("panel-launch-rise", f.launches * Side::ALL.len() + i),
            Animation::new(Duration::from_millis(total as u64)).with_easing(risen(delay, total)),
            |d, t| d.opacity(t).mt(px(6. * (1. - t))),
        )
        .into_any_element()
    });
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .justify_center()
        .w_full()
        .max_w(px(380.))
        .mx_auto()
        .pt(px(24.))
        .px(px(16.))
        .pb(relative(0.1))
        .child(div().mb(px(8.)).ml(px(4.)).text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(TEXT_3).child("Open a panel"))
        .children(rows)
        .child(
            div().mt(px(10.)).mx(px(4.)).text_size(px(11.5)).line_height(px(17.)).text_color(TEXT_4).child("Drag a panel onto the chat to dock it beside it."),
        )
}

impl Render for Card {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.drawn.as_ref().map_or(0, |f| f.tabs.len());
        if let Some(d) = self.drag.as_mut() {
            // gpui ends a drag on any mouse up, even one the card never sees; a hold outliving it would keep its tab lifted.
            if !d.lay(slots(&self.scroll, n)) || !(d.released || cx.has_active_drag()) {
                self.drag = None;
                window.request_animation_frame();
            } else if d.ease(Instant::now(), cx.reduce_motion()) {
                window.request_animation_frame();
            } else if d.released {
                self.drag = None;
                window.request_animation_frame();
            }
        }
        if !cx.has_active_drag() {
            (self.pull, self.lifted) = (None, false);
        }
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<PanelDrag>, _, cx| this.hold(e, cx)))
            .capture_any_mouse_up(cx.listener(|this, e: &MouseUpEvent, _, cx| {
                if e.button == MouseButton::Left {
                    this.release(cx);
                }
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.release(cx)))
            .on_drop(cx.listener(|this, _: &PanelDrag, _, cx| this.drop_in(cx)));
        let Some(f) = self.drawn.as_ref() else { return root };
        let launcher = f.shown.is_none().then(|| launcher(f, cx));
        root.child(strip(self, f, cx)).children(launcher)
    }
}

#[cfg(test)]
mod tests {
    use super::risen;

    #[test]
    fn a_later_launcher_row_waits_its_turn_then_rises_to_rest() {
        let (late, first) = (risen(90., 310.), risen(0., 220.));
        assert_eq!(late(0.2), 0.);
        assert!(late(0.6) > 0. && late(0.6) < 1.);
        assert_eq!([late(1.), first(1.)], [1., 1.]);
        assert!(first(0.2) > late(0.4));
    }
}
