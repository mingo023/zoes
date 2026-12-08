use crate::accounts::Key;
use crate::actions::{ResetZoom, ToggleFocus, ToggleSidebar, ZoomIn, ZoomOut};
use crate::desktop::Desktop;
use crate::removal::{Inspection, Removal};
use crate::settings::Section;
use crate::status::Status;
use crate::terminals::close::Busy;
use gpui_kit::*;
use theme::*;
use ui::{self, State};
use workspace::tree::Axis;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Sessions,
    Activity,
    Automations,
    Board,
    Bots,
    Settings,
}

pub use store::Layout;

pub(crate) const SEAM: f32 = 20.;

/// Where content starts to clear the window's traffic lights, at 100%.
pub(crate) const LIGHTS: f32 = 84.;

/// The traffic lights' offset from the window's left edge, at 100%.
pub(crate) const LIGHTS_AT: f32 = 14.;

/// The traffic lights' offset from the window's top, at 100%: centred on the title strip.
pub(crate) const LIGHTS_TOP: f32 = 16.;

/// Whether the window has traffic lights: AppKit draws them on macOS, and no other OS has them to hide or stand in for.
pub(crate) const HAS_LIGHTS: bool = cfg!(target_os = "macos");

pub(crate) const RAIL: f32 = 48.;

/// A sidebar column's title bar.
pub(crate) const HEADER: f32 = 44.;

/// A sidebar column whose right edge the user drags.
#[derive(Clone, Copy, PartialEq)]
pub enum Column {
    Projects,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Overlay {
    Palette,
    AddRepo,
    Clone,
    More,
    Confirm,
    PairPhone,
    Handoff,
}

#[derive(Clone)]
pub enum Confirm {
    RemoveProject(String),
    /// `takes` is what its pocketd says goes with it, the worktrees its sessions' subagents worked in too.
    DeleteWorktree {
        removal: Removal,
        takes: Inspection,
    },
    DeleteLocal(String),
    DeleteScratch {
        path: String,
        dirty: usize,
        lost: usize,
    },
    /// `failed`'s teardown failed, so nothing went; deleting anyway deletes `removal` again without teardowns.
    TeardownFailed {
        removal: Removal,
        failed: String,
        tail: String,
    },
    Discard(Vec<String>),
    CloseSession(String),
    CloseTerminals {
        ids: Vec<String>,
        busy: Busy,
        worktree: String,
    },
    Paste {
        pane: String,
        text: String,
    },
    CloseFile(String),
    Quit(usize),
    Relaunch(usize),
    OpenExternal(String),
    DeleteAutomation(String),
    /// A Software house team, by its id.
    DeleteTeam(String),
    DeleteTicket(String),
    ResetSection(Section),
    RevokeDevice {
        id: String,
        name: String,
    },
    /// Deletes the Zoes Cloud account signed in as this login.
    DeleteCloudAccount(String),
    /// Another device, `by`, signed this Mac, `device`, out of Zoes Cloud at `at` (Unix ms); OK closes it, the other
    /// button signs in again.
    CloudSignedOut {
        by: String,
        device: String,
        at: i64,
    },
    /// `uninstall` also stops pocketd on it, as its box is ticked.
    RemoveHost {
        id: String,
        name: String,
        uninstall: bool,
    },
    /// Windows' pocketd restarts to update, closing its terminals.
    UpdateHost {
        id: String,
        name: String,
        windows: bool,
    },
    RemoveAccount {
        key: Key,
        name: String,
    },
    SignOutAccount {
        key: Key,
        name: String,
    },
    /// A model from another provider, picked in the chat `agent`.
    SwitchAgent {
        agent: String,
        provider: String,
        model: String,
    },
}

/// The sidebar row whose `⋯` menu is open.
#[derive(Clone, PartialEq)]
pub enum RowMenu {
    Project(String),
    Tree {
        project: String,
        tree: String,
    },
    /// The project's own Local, by its main worktree's path, or one the user added, by its id.
    Local {
        project: String,
        local: String,
    },
    Scratch(String),
    Session(String),
    Group(u32),
}

pub fn id(s: String) -> ElementId {
    ElementId::Name(s.into())
}

/// Armed by a press on a drag area. The window moves on the first mouse move, not the press, as a move takes the mouse up and the click with it.
struct WindowMove(bool);

impl Global for WindowMove {}

#[derive(Debug, PartialEq)]
enum BarPress {
    Arm,
    Zoom,
}

/// What a press on a drag area does; one on a control in it is the control's, so a quick second click doesn't zoom the window.
fn bar_press(click_count: usize, on_control: bool) -> Option<BarPress> {
    match click_count {
        _ if on_control => None,
        1 => Some(BarPress::Arm),
        2 => Some(BarPress::Zoom),
        _ => None,
    }
}

pub fn drag_area(d: Div) -> Div {
    let disarm = |_: &MouseUpEvent, _: &mut Window, cx: &mut App| cx.set_global(WindowMove(false));
    // Cleared on the way down, so only a control under this press, whose handler runs before ours on the way up, sets it.
    d.capture_any_mouse_down(|_, _, cx| cx.set_global(ui::ControlPress(false)))
        .on_mouse_down(MouseButton::Left, |ev, window, cx| match bar_press(ev.click_count, cx.global::<ui::ControlPress>().0) {
            Some(BarPress::Arm) => cx.set_global(WindowMove(true)),
            Some(BarPress::Zoom) => window.titlebar_double_click(),
            None => {}
        })
        .on_mouse_up(MouseButton::Left, disarm)
        .on_mouse_up_out(MouseButton::Left, disarm)
        .on_mouse_move(|_, window, cx| {
            if cx.try_global::<WindowMove>().is_some_and(|m| m.0) {
                cx.set_global(WindowMove(false));
                window.start_window_move();
            }
        })
}

pub fn state(status: Status, added: usize, removed: usize) -> State {
    match status {
        Status::NeedsYou => State::NeedsYou,
        Status::Failed => State::Failed,
        Status::Done => State::Done(added, removed),
        Status::Working => State::Working,
        Status::Idle => State::Idle(added, removed),
    }
}

/// A doc tab's bar over its content: breadcrumb and meta on the left, `right` on the far side.
pub fn doc_bar(crumbs: Vec<String>, meta: Vec<AnyElement>, right: impl IntoElement) -> Div {
    ui::page_bar()
        .border_t(px(0.5))
        .border_color(SEPARATOR)
        .bg(PAGE)
        .child(ui::breadcrumb(crumbs))
        .child(ui::meta_row(meta))
        .child(div().ml_auto().flex().flex_none().items_center().gap(px(8.)).child(right))
}

pub fn observe_banner() -> Div {
    div()
        .h(px(28.))
        .px(px(24.))
        .flex()
        .flex_none()
        .items_center()
        .text_size(px(12.5))
        .text_color(WAITING_TEXT)
        .bg(WAITING_BG)
        .child("Observe only — pocketd is managed elsewhere")
}

pub fn empty(text: impl Into<SharedString>) -> Div {
    div().p(px(16.)).text_size(px(13.5)).text_color(TEXT_2).child(text.into())
}

/// Where content starts to clear the traffic lights at `zoom`: their offset zooms, but AppKit keeps the buttons their own size.
/// A window without lights (`has_lights` false) has nothing to clear.
pub(crate) fn lights(has_lights: bool, zoom: f32) -> f32 {
    if has_lights { LIGHTS_AT + (LIGHTS - LIGHTS_AT) / zoom } else { 0. }
}

/// The left padding of a bar beside a lead column `lead` wide: `pad`, or past whatever overhangs it from the window's
/// left edge to `overhang`.
fn past(overhang: f32, lead: f32, pad: f32) -> f32 {
    (overhang - lead).max(pad)
}

/// The side of the sidebar toggle in the title strip.
pub(crate) const TOGGLE: f32 = 28.;

/// The title strip's right padding and the gap between its host and toggle.
const STRIP_RIGHT: f32 = 10.;
const STRIP_GAP: f32 = 6.;

/// The least room the host keeps in the title strip, faded out by then.
const HOST_MIN: f32 = 28.;

/// The title strip's left padding: past the traffic lights, or its own right padding without them.
pub(crate) fn strip_pad(has_lights: bool, zoom: f32) -> f32 {
    lights(has_lights, zoom).max(STRIP_RIGHT)
}

/// How wide the title strip is over a sidebar `aside` wide, starting `pad` in: across the rail and the sidebar, but
/// never so narrow that the toggle runs under the traffic lights, so it stays as the sidebar collapses.
pub(crate) fn strip_width(aside: f32, pad: f32) -> f32 {
    (RAIL + aside).max(pad + HOST_MIN + STRIP_GAP + TOGGLE + STRIP_RIGHT)
}

/// How opaque the host in the title strip is over a sidebar `aside` wide: gone under 120, in over the next 100.
pub(crate) fn host_opacity(aside: f32) -> f32 {
    ((aside - 120.) / 100.).clamp(0., 1.)
}

/// A top bar's left padding beside a lead column `lead` wide: past the title strip `strip` wide where it overhangs
/// the lead, or past the traffic lights on Settings, which has no lead and so no strip.
fn bar_pad(has_lights: bool, screen: Screen, strip: f32, lead: f32, pad: f32, zoom: f32) -> f32 {
    let overhang = if screen == Screen::Settings { lights(has_lights, zoom) } else { strip };
    past(overhang, lead, pad)
}

/// Zooms the window; `sync_lights` then moves the traffic lights to stay in the zoomed title strip.
pub(crate) fn apply_zoom(zoom: f32, window: &mut Window) {
    window.set_zoom(zoom);
}

fn bounds(col: Column) -> (f32, f32) {
    match col {
        Column::Projects => (240., 420.),
    }
}

#[derive(Debug, PartialEq)]
enum Edge {
    Width(f32),
    Collapse,
    /// The sidebar is already collapsing, though its edge still hears the drag while it glides away.
    Ignore,
}

/// What dragging `col`'s edge to `width` in `layout` does.
fn dragged(col: Column, layout: Layout, width: f32) -> Edge {
    let (min, max) = bounds(col);
    match col {
        Column::Projects if layout != Layout::Sidebars => Edge::Ignore,
        Column::Projects if width < min => Edge::Collapse,
        _ => Edge::Width(width.clamp(min, max)),
    }
}

pub fn sidebar_toggled(layout: Layout) -> Layout {
    match layout {
        Layout::Sidebars => Layout::Focus,
        Layout::Focus => Layout::Sidebars,
    }
}

/// Pill buttons of the detail bars: `Primary` is the inverse one.
pub fn pill(id: impl Into<ElementId>, v: ui::Variant, icon_name: Option<&str>, label: &str) -> Stateful<Div> {
    ui::button(id, v, icon_name, label.to_string()).h(px(28.)).px(px(12.)).rounded(px(14.)).font_weight(FontWeight::MEDIUM)
}

pub(crate) fn popup_closing(id: &'static str, width: f32, on_out: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Stateful<Div> {
    ui::pop(div().id(id)).w(px(width)).p(px(5.)).flex().flex_col().occlude().on_mouse_down_out(on_out)
}

/// A `SEAM`-thick handle for the caller to place across an edge between cells laid out along `axis`, its line lit on
/// hover; double-clicking it calls `reset`.
pub(crate) fn seam_handle<T: 'static>(
    id: impl Into<ElementId>,
    axis: Axis,
    reset: impl Fn(&mut T, &mut Context<T>) + 'static,
    cx: &mut Context<T>,
) -> Stateful<Div> {
    seam_handle_in(id, axis, move |this, _, cx| reset(this, cx), cx)
}

pub(crate) fn seam_handle_in<T: 'static>(
    id: impl Into<ElementId>,
    axis: Axis,
    reset: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
    cx: &mut Context<T>,
) -> Stateful<Div> {
    let line = div().absolute().group_hover("seam", |s| s.bg(TEXT_4));
    let line = match axis {
        Axis::Row => line.top_0().bottom_0().left(px(SEAM / 2.)).w(px(1.)),
        Axis::Column => line.left_0().right_0().top(px(SEAM / 2.)).h(px(1.)),
    };
    grip(id, axis, reset, cx).child(line)
}

/// A seam handle that shows no line on hover, for an edge the panes either side already draw.
pub(crate) fn seam_grip<T: 'static>(
    id: impl Into<ElementId>,
    axis: Axis,
    reset: impl Fn(&mut T, &mut Context<T>) + 'static,
    cx: &mut Context<T>,
) -> Stateful<Div> {
    grip(id, axis, move |this, _, cx| reset(this, cx), cx)
}

fn grip<T: 'static>(
    id: impl Into<ElementId>,
    axis: Axis,
    reset: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
    cx: &mut Context<T>,
) -> Stateful<Div> {
    // Occludes so the press starts a resize, not the drag area's window move.
    let handle = div().id(id).group("seam").absolute().occlude();
    let handle = match axis {
        Axis::Row => handle.top_0().bottom_0().w(px(SEAM)).cursor_col_resize(),
        Axis::Column => handle.left_0().right_0().h(px(SEAM)).cursor_row_resize(),
    };
    handle.on_mouse_down(
        MouseButton::Left,
        cx.listener(move |this, e: &MouseDownEvent, window, cx| {
            if e.click_count == 2 {
                reset(this, window, cx);
            }
        }),
    )
}

impl Desktop {
    pub(crate) fn detail_bar(&self, crumb: Div, right: impl IntoElement, cx: &mut Context<Self>) -> Div {
        let (pad, toggle) = self.bar_start(14., cx);
        drag_area(div())
            .h(px(42.))
            .flex_none()
            .pl(px(pad))
            .pr(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_b(px(0.5))
            .border_color(SEPARATOR)
            .text_size(px(13.))
            .children(toggle)
            .child(crumb)
            .child(div().flex().flex_none().items_center().gap(px(8.)).child(right))
    }

    pub(crate) fn toggle_sidebar(&mut self, _: &ToggleSidebar, _: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.sidebar.update(cx, |s, _| s.pin_drawer());
        self.layout = sidebar_toggled(self.layout);
        self.save_soon(cx);
        cx.notify();
    }

    pub(crate) fn zoom_in(&mut self, _: &ZoomIn, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.store.appearance.zoomed_in(), window, cx);
    }

    pub(crate) fn zoom_out(&mut self, _: &ZoomOut, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.store.appearance.zoomed_out(), window, cx);
    }

    pub(crate) fn reset_zoom(&mut self, _: &ResetZoom, window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(100, window, cx);
    }

    fn set_zoom(&mut self, percent: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.store.appearance.zoom = Some(percent);
        apply_zoom(self.store.appearance.zoom_factor(), window);
        self.save_soon(cx);
        cx.notify();
    }

    pub(crate) fn toggle_focus(&mut self, _: &ToggleFocus, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_sidebar(&ToggleSidebar, window, cx);
    }

    /// The user's width for `col`, the design's `fallback` until they drag its edge.
    pub fn width(&self, col: Column, fallback: f32) -> f32 {
        let (min, max) = bounds(col);
        self.widths[col as usize].map_or(fallback, |w| w.clamp(min, max))
    }

    pub(crate) fn drag_edge(&mut self, col: Column, width: f32, cx: &mut Context<Self>) {
        match dragged(col, self.layout, width) {
            Edge::Width(width) => self.widths[col as usize] = Some(width),
            Edge::Collapse => self.layout = Layout::Focus,
            Edge::Ignore => return,
        }
        self.save_soon(cx);
        cx.notify();
    }

    pub(crate) fn reset_width(&mut self, col: Column, cx: &mut Context<Self>) {
        self.widths[col as usize] = None;
        self.save_soon(cx);
        cx.notify();
    }

    /// A top bar's left padding, `pad` unless the title strip or the traffic lights overhang it, and the sidebar toggle
    /// it starts with: none, as the title strip holds it wherever there is a sidebar to toggle.
    pub(crate) fn bar_start(&self, pad: f32, cx: &mut Context<Self>) -> (f32, Option<Stateful<Div>>) {
        let zoom = self.store.appearance.zoom_factor();
        let strip = strip_width(self.aside_shown(cx), strip_pad(HAS_LIGHTS, zoom));
        (bar_pad(HAS_LIGHTS, self.screen, strip, self.lead_width(cx), pad, zoom), None)
    }

    /// The page's top bar: sidebar toggle, breadcrumb and meta on the left, `right` on the far side.
    pub fn page_bar(&self, crumbs: Vec<String>, meta: Vec<AnyElement>, right: impl IntoElement, cx: &mut Context<Self>) -> Div {
        let (pad, toggle) = self.bar_start(12., cx);
        drag_area(ui::page_bar())
            .pl(px(pad))
            .children(toggle)
            .child(ui::breadcrumb(crumbs))
            .child(ui::meta_row(meta))
            .child(div().ml_auto().flex().flex_none().items_center().gap(px(8.)).child(right))
    }
}

#[cfg(test)]
mod tests {
    use super::{BarPress, Column, Edge, Layout, RAIL, Screen, bar_pad, bar_press, dragged, host_opacity, lights, sidebar_toggled, strip_pad, strip_width};

    #[test]
    fn a_double_click_on_a_bar_zooms_the_window_but_not_on_a_control_in_it() {
        assert_eq!([bar_press(1, false), bar_press(2, false), bar_press(3, false)], [Some(BarPress::Arm), Some(BarPress::Zoom), None]);
        assert_eq!([bar_press(1, true), bar_press(2, true)], [None, None]);
    }

    #[test]
    fn the_projects_sidebar_collapses_once_dragged_under_its_narrowest() {
        let projects = [100., 239., 240., 300., 900.].map(|w| dragged(Column::Projects, Layout::Sidebars, w));
        assert_eq!(projects, [Edge::Collapse, Edge::Collapse, Edge::Width(240.), Edge::Width(300.), Edge::Width(420.)]);
    }

    #[test]
    fn a_collapsing_sidebar_ignores_the_rest_of_the_drag() {
        assert_eq!([100., 300.].map(|w| dragged(Column::Projects, Layout::Focus, w)), [Edge::Ignore, Edge::Ignore]);
    }

    #[test]
    fn cmd_b_collapses_the_projects_sidebar_and_brings_it_back() {
        assert_eq!([Layout::Sidebars, Layout::Focus].map(sidebar_toggled), [Layout::Focus, Layout::Sidebars]);
    }

    #[test]
    fn the_traffic_lights_take_less_of_a_zoomed_in_window_and_more_of_a_zoomed_out_one() {
        assert_eq!([lights(true, 1.), lights(true, 2.), lights(true, 0.5)], [84., 49., 154.]);
        assert_eq!(lights(false, 1.), 0.);
    }

    #[test]
    fn the_title_strip_spans_the_rail_and_sidebar_but_keeps_room_past_the_lights_for_its_toggle() {
        let pad = strip_pad(true, 1.);
        assert_eq!([240., 300., 100., 0.].map(|w| strip_width(w, pad)), [288., 348., 156., 156.]);
        assert_eq!(strip_width(0., strip_pad(false, 1.)), 82., "without lights only its own padding comes before the host");
    }

    #[test]
    fn the_host_fades_out_as_the_sidebar_narrows_past_220_and_is_gone_by_120() {
        assert_eq!([240., 220., 170., 120., 0.].map(host_opacity), [1., 1., 0.5, 0., 0.]);
    }

    #[test]
    fn a_bar_clears_the_title_strip_where_it_overhangs_the_collapsed_sidebar() {
        let bar = |aside: f32| bar_pad(true, Screen::Sessions, strip_width(aside, strip_pad(true, 1.)), RAIL + aside, 6., 1.);
        assert_eq!([240., 100., 0.].map(bar), [6., 8., 108.]);
    }

    #[test]
    fn settings_bars_clear_the_traffic_lights_as_settings_has_no_strip() {
        assert_eq!([bar_pad(true, Screen::Settings, 288., 0., 10., 1.), bar_pad(false, Screen::Settings, 288., 0., 10., 1.)], [84., 10.]);
    }
}
