use super::card::{Card, CardEvent, CardFrame, PanelDrag, STRIP, TabFace, face, lifted};
use super::room::{EdgeDrag, Landing, OPEN_RESPONSE, docked_span, settle};
use super::set::Set;
use crate::actions::{ExpandPanel, TogglePanel};
use crate::desktop::Desktop;
use crate::desktop::chrome::Screen;
use crate::desktop::chrome::{SEAM, seam_handle_in};
use crate::desktop::shell::{CARD_RADIUS, GAP, page_width};
use crate::git_ui::pull_request::pr_wants_you;
use crate::git_ui::pull_requests::glyph;
use crate::glide::spring;
use crate::region;
use crate::sidebar::rail::tipped;
use crate::status::Status;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::{Duration, Instant};
use store::prefs::panels::Side;
use theme::*;
use workspace::tree::Axis;

/// The payload of a drag on the card's edge; its own type, so the left column's resize doesn't follow it.
struct Edge;

impl Desktop {
    /// How wide the page and the card can be together.
    fn panel_span(&self, window: &Window, cx: &App) -> f32 {
        let span = page_width(f32::from(window.viewport_size().width), self.lead_width(cx));
        if self.launcher.set.saved.docked.is_some() { docked_span(span) } else { span }
    }

    /// Steps the card's width; true while it still moves.
    pub(crate) fn tick_launcher(&mut self, now: Instant, reduce_motion: bool, window: &Window, cx: &App) -> bool {
        let span = self.panel_span(window, cx);
        self.launcher.tick(span, now, reduce_motion)
    }

    /// Changes the card's panels, or whether it shows, and keeps what changed.
    pub(crate) fn change_panels(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Set, &mut bool)) {
        let changes = self.panel_visible(Side::Changes);
        let (was, was_launcher, was_docked, l) =
            (self.launcher.set.shown(), self.launcher.set.launcher_shown(), self.launcher.set.saved.docked, &mut self.launcher);
        change(&mut l.set, &mut l.shown);
        l.set.saved.expanded &= l.shown;
        l.retarget(was_launcher, was_docked);
        l.let_go_of_shut();
        self.store.panels = self.launcher.set.saved.clone();
        if self.launcher.set.shown() != was || self.panel_visible(Side::Changes) != changes {
            self.refresh_graph(cx);
            if self.panel_visible(Side::Changes) {
                self.load_compare(cx);
            }
        }
        self.save_soon(cx);
        cx.notify();
    }

    /// `side` is on screen: in the card as it shows, or docked beside the chat.
    pub(crate) fn panel_visible(&self, side: Side) -> bool {
        self.launcher.set.visible(side, self.launcher.shown)
    }

    /// Brings `side` to the front of the card, unless it shows beside the chat already.
    pub(crate) fn reveal_panel(&mut self, side: Side, cx: &mut Context<Self>) {
        if self.launcher.set.saved.docked != Some(side) {
            self.change_panels(cx, |s, shown| {
                s.reveal(side);
                *shown = true;
            });
        }
    }

    pub(crate) fn toggle_panel(&mut self, a: &TogglePanel, _: &mut Window, cx: &mut Context<Self>) {
        if self.screen != Screen::Sessions {
            return;
        }
        if let Some(&side) = Side::ALL.get(a.0.wrapping_sub(1)) {
            self.change_panels(cx, |s, shown| {
                s.toggle(side, *shown);
                *shown = true;
            });
        }
    }

    pub(crate) fn toggle_panels(&mut self, cx: &mut Context<Self>) {
        self.change_panels(cx, |_, shown| *shown = !*shown);
    }

    pub(crate) fn expand_panel(&mut self, _: &ExpandPanel, _: &mut Window, cx: &mut Context<Self>) {
        if self.screen != Screen::Sessions {
            return;
        }
        self.change_panels(cx, |s, shown| {
            if s.shown().is_some() {
                s.saved.expanded = !s.saved.expanded;
                *shown = true;
            }
        });
    }

    /// Esc puts an expanded card back to its width.
    pub(crate) fn escape_expanded(&mut self, key: &Keystroke, cx: &mut Context<Self>) -> bool {
        let expanded = self.launcher.set.saved.expanded && self.launcher.shown && self.overlay.is_none() && self.screen == Screen::Sessions;
        let esc = key.key == "escape" && key.modifiers == Modifiers::none();
        if esc && expanded {
            self.change_panels(cx, |s, _| s.saved.expanded = false);
        }
        esc && expanded
    }

    pub(crate) fn on_card_event(&mut self, _: &Entity<Card>, ev: &CardEvent, window: &mut Window, cx: &mut Context<Self>) {
        match *ev {
            CardEvent::Pick(side) => self.change_panels(cx, |s, _| s.pick(side)),
            CardEvent::Close(side) => self.change_panels(cx, |s, _| s.close(side)),
            CardEvent::Plus => self.change_panels(cx, |s, _| s.plus()),
            CardEvent::Cancel => self.change_panels(cx, |s, _| s.cancel()),
            CardEvent::Toggle(side) => self.change_panels(cx, |s, shown| s.toggle(side, *shown)),
            CardEvent::Expand => self.expand_panel(&ExpandPanel, window, cx),
            CardEvent::Hide => self.change_panels(cx, |_, shown| *shown = false),
            CardEvent::Place(side, at) => self.change_panels(cx, |s, _| s.place(side, at)),
        }
    }

    /// Esc lets go of a panel held on the card, or over the chat, without moving it.
    pub(crate) fn cancel_panel_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let held = self.launcher.card.update(cx, |c, cx| c.cancel(cx)) | (self.launcher.over != [None; 2]);
        if held {
            self.launcher.over = [None; 2];
            cx.stop_active_drag(window);
            cx.notify();
        }
        held
    }

    /// Wraps the chat (`slot` 0) or the docked panel (1) so a panel dropped there docks beside the chat.
    pub(crate) fn dock_target(&self, slot: usize, content: impl IntoElement, cx: &mut Context<Self>) -> Div {
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(content)
            .children(self.dock_hint(slot, cx))
            .when(slot == 1, |d| {
                let this = cx.weak_entity();
                d.child(
                    canvas(
                        move |b, _, cx| {
                            this.update(cx, |d, _| d.launcher.docked_width = b.size.width.into()).ok();
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .on_drag_move(cx.listener(move |this, e: &DragMoveEvent<PanelDrag>, _, cx| this.aim_dock(slot, e, cx)))
            .on_drop(cx.listener(|this, d: &PanelDrag, _, cx| this.drop_dock(d.0, cx)))
    }

    fn aim_dock(&mut self, slot: usize, e: &DragMoveEvent<PanelDrag>, cx: &mut Context<Self>) {
        let side = e.drag(cx).0;
        let at = (e.bounds.contains(&e.event.position) && self.launcher.set.saved.docked != Some(side)).then_some(side);
        let l = &mut self.launcher;
        // A drag move comes every frame, moved or not; notifying on each would redraw forever.
        if l.over[slot] != at {
            if l.over == [None; 2] {
                l.aims += 1;
            }
            l.over[slot] = at;
            cx.notify();
        }
    }

    fn drop_dock(&mut self, side: Side, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.launcher.over) != [None; 2] {
            self.change_panels(cx, |s, _| s.dock(side));
        }
    }

    /// Where a drop would dock the panel held over the chat: the chat's right part, or the panel docked there already.
    fn dock_hint(&self, slot: usize, cx: &App) -> Option<AnyElement> {
        let side = self.launcher.over[0].or(self.launcher.over[1])?;
        let docked = self.launcher.set.saved.docked.is_some();
        if (slot == 1) != docked {
            return None;
        }
        let (label, glyph, _) = face(side);
        let pill = div()
            .h(px(30.))
            .flex()
            .items_center()
            .gap(px(7.))
            .px(px(12.))
            .rounded(px(15.))
            .bg(POPOVER)
            .shadow(lifted())
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(12.5))
            .text_color(TEXT)
            .child(icon(glyph, 14., TEXT_2))
            .child(if docked { format!("Open {label} here") } else { format!("Dock {label} beside the chat") });
        let accent = Hsla::from(ACCENT);
        let area = div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .rounded(px(CARD_RADIUS))
            .bg(accent.opacity(0.09))
            .shadow(vec![BoxShadow { inset: true, ..ui::ring(accent.opacity(0.6), 1.5) }])
            .flex()
            .justify_center()
            .items_start()
            .pt(px(56.))
            .child(pill);
        let area = if docked { area.left_0() } else { area.w(relative(0.55)) };
        if cx.reduce_motion() {
            return Some(area.into_any_element());
        }
        Some(area.with_animation(("dock-hint", self.launcher.aims), Animation::new(Duration::from_millis(140)), |d, t| d.opacity(t)).into_any_element())
    }

    fn grab_edge(&mut self, x: f32, window: &Window, cx: &App) {
        let span = self.panel_span(window, cx);
        let l = &mut self.launcher;
        l.width.hold(l.width.at());
        l.edge = Some(EdgeDrag::new(x, l.width.at(), span));
    }

    fn move_edge(&mut self, x: f32, cx: &mut Context<Self>) {
        let l = &mut self.launcher;
        let Some(edge) = l.edge.as_mut() else { return };
        let to = edge.moved(x, Instant::now()).max(0.);
        // A drag move comes every frame, moved or not; notifying on each would redraw forever.
        if to != l.width.at() {
            l.width.hold(to);
            cx.notify();
        }
    }

    fn let_go_edge(&mut self, cx: &mut Context<Self>) {
        let Some(edge) = self.launcher.edge.take() else { return };
        let (velocity, settle) = match edge.release(self.launcher.at()) {
            Landing::Still => (0., spring(1., OPEN_RESPONSE)),
            Landing::Shut { velocity } => {
                self.change_panels(cx, |_, shown| *shown = false);
                (velocity, spring(1., OPEN_RESPONSE))
            }
            Landing::At { width, velocity } => {
                self.change_panels(cx, |s, _| s.resized(width));
                (velocity, settle(velocity))
            }
        };
        self.launcher.width.fling(velocity);
        self.launcher.settle = settle;
    }

    fn card_frame(&self, width: f32, cx: &App) -> CardFrame {
        let set = &self.launcher.set;
        let count = |side: Side| match side {
            Side::Sessions => self.sessions_matching("", cx).iter().filter(|c| c.status == Status::NeedsYou).count(),
            Side::Changes => self.repo(cx).map_or(0, |r| r.files.len()),
            _ => 0,
        };
        let pr_wants_you = self.shown_pr(cx).is_some_and(|(_, pr)| pr_wants_you(pr));
        CardFrame {
            tabs: set.saved.open.iter().map(|&side| TabFace { side, count: count(side), alert: side == Side::PullRequest && pr_wants_you }).collect(),
            shown: set.shown(),
            width,
            expanded: set.saved.expanded,
            launches: self.launcher.launches,
        }
    }

    /// The right-hand card's content, and how wide it is drawn now.
    pub(crate) fn launcher_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> (Div, f32) {
        if !cx.has_active_drag() {
            self.launcher.over = [None; 2];
        }
        let at = self.launcher.at();
        let laid = at.max(self.launcher.target(self.panel_span(window, cx)));
        let shown = self.launcher.set.shown();
        if at > 0. {
            let frame = self.card_frame(laid, cx);
            self.launcher.card.clone().update(cx, |c, cx| c.set(frame, cx));
        }
        let strip = match shown {
            Some(_) => StyleRefinement::default().h(px(STRIP)).w_full().flex_none(),
            None => StyleRefinement::default().flex_1().w_full().min_h_0(),
        };
        let body = shown.filter(|_| at > 0.).map(|side| self.panel_body(side, laid, window, cx));
        let edge = (at > 0. && self.launcher.shown && !self.launcher.set.saved.expanded && self.overlay.is_none()).then(|| {
            seam_handle_in(
                "panel-edge",
                Axis::Row,
                |this: &mut Self, _, cx| this.change_panels(cx, |s, _| _ = s.shown().map(|side| s.saved.widths.remove(&side))),
                cx,
            )
            .left(px(-(SEAM + GAP) / 2.))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, window, cx| this.grab_edge(e.position.x.into(), window, cx)))
            .on_drag(Edge, |_, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| EmptyView)
            })
        });
        let inner = div()
            .relative()
            .h_full()
            .w(px(laid))
            .flex_none()
            .flex()
            .flex_col()
            .child(region::cached(&self.launcher.card, strip))
            .children(body.map(|b| div().flex_1().min_h_0().flex().flex_col().overflow_hidden().child(b)))
            // Deferred so the handle paints over the page it straddles.
            .children(edge.map(deferred))
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<Edge>, _, cx| this.move_edge(e.event.position.x.into(), cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.let_go_edge(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.let_go_edge(cx)));
        (div().flex().flex_none().justify_end().h_full().w(px(at)).overflow_hidden().child(inner), at)
    }

    /// The title bar's end: the worktree's branch, its pull request, and the card's toggle.
    pub(crate) fn title_chips(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let chip = |id: &'static str| {
            div()
                .id(id)
                .h(px(26.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .px(px(9.))
                .rounded(px(8.))
                .bg(FILL_1)
                .hover(|s| s.bg(FILL_2))
                .text_size(px(12.))
                .text_color(TEXT_2)
        };
        let branch = self.repo(cx).map(|r| r.branch.clone()).filter(|b| !b.is_empty()).map(|b| {
            chip("title-branch")
                .max_w(px(220.))
                .child(icon("branch", 13., TEXT_2))
                .child(div().min_w_0().truncate().child(b))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.reveal_panel(Side::Changes, cx)))
                .into_any_element()
        });
        let pr = self.shown_pr(cx).map(|(_, pr)| {
            chip("title-pr")
                .child(ui::dot(7., glyph(pr).1))
                .child(format!("#{}", pr.number))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.reveal_panel(Side::PullRequest, cx)))
                .into_any_element()
        });
        let toggle = tipped(
            div()
                .id("title-panels")
                .size(px(28.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(7.))
                .hover(|s| s.bg(FILL_2))
                .when(self.launcher.shown, |d| d.bg(FILL_3))
                .child(icon("panel-right", 16., if self.launcher.shown { TEXT } else { TEXT_2 }))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_panels(cx))),
            format!("Panels  {}", ui::os_keys("⌥⌘B")),
        );
        branch.into_iter().chain(pr).chain([toggle.into_any_element()]).collect()
    }
}
