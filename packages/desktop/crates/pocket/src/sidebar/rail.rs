use crate::desktop::Desktop;
use crate::desktop::chrome::{HEADER, Layout, Overlay, RAIL, Screen, drag_area};
use crate::desktop::pages;
use crate::inbox::{Inbox, hung};
use crate::sidebar::project_picker::ProjectPicker;
use crate::spaces::switcher::Switcher;
use crate::terminal_view::context;
use agents::Level;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

pub(crate) fn rail_slot(id: impl Into<ElementId>, active: bool) -> Stateful<Div> {
    ui::control(div().id(id))
        .relative()
        .size(px(32.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .cursor_pointer()
        .when(active, |d| d.bg(FILL_3))
        .when(!active, |d| d.hover(|s| s.bg(FILL_2)))
}

pub(crate) fn rail_button(id: impl Into<ElementId>, name: &str, active: bool) -> Stateful<Div> {
    rail_slot(id, active).child(icon(name, 17., if active { TEXT } else { TEXT_2 }))
}

fn tipped(button: Stateful<Div>, tip: impl Into<SharedString>) -> Stateful<Div> {
    let tip = tip.into();
    button.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
}

pub(crate) enum RailEvent {
    ToggleSidebar,
    Projects,
    Palette,
    Inbox,
    Page(Screen),
    AddHost,
    Settings,
}

impl EventEmitter<RailEvent> for Rail {}

#[derive(PartialEq)]
pub(crate) struct RailFrame {
    pub(crate) aside: bool,
    /// The project switcher, offered only while no sidebar lists the projects.
    pub(crate) project: Option<ui::Mark>,
    /// The space's theme washes the window, and shows through the title bar above the rail.
    pub(crate) washed: bool,
    pub(crate) spaces: Entity<Switcher>,
    pub(crate) palette: bool,
    pub(crate) search_keys: String,
    pub(crate) unseen: usize,
    pub(crate) inbox: Option<Entity<Inbox>>,
    pub(crate) screen: Screen,
    pub(crate) pages: Vec<(&'static str, &'static str, Screen)>,
    pub(crate) usage: Vec<(&'static str, u64, Level)>,
}

/// The global rail at the window's left in every layout but Focus: the sidebar toggle, what spans all machines, the
/// machines themselves, and Settings. Its fill is the app's, never a space's theme, so it holds still as spaces switch.
pub(crate) struct Rail {
    picker: Entity<ProjectPicker>,
    frame: Option<RailFrame>,
}

impl Rail {
    pub(crate) fn new(picker: Entity<ProjectPicker>) -> Self {
        Self { picker, frame: None }
    }

    pub(crate) fn set(&mut self, frame: RailFrame, cx: &mut Context<Self>) {
        if self.frame.as_ref() != Some(&frame) {
            self.frame = Some(frame);
            crate::region::notify_after_draw(cx);
        }
    }
}

impl Render for Rail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().size_full().flex().flex_col();
        let Some(f) = self.frame.as_ref() else { return root };
        let (glyph, tip) = if f.aside { ("sidebar-collapse", "Hide sidebar") } else { ("sidebar-expand", "Show sidebar") };
        let toggle = tipped(rail_button("nav-sidebar", glyph, false), tip).on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(RailEvent::ToggleSidebar)));
        let open = self.picker.read(cx).open;
        let project = f.project.as_ref().map(|mark| {
            let button = ui::popover_trigger(
                rail_slot("nav-project", open).child(ui::repo_tile(mark, 24., true, None)),
                open,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(RailEvent::Projects)),
            );
            div().relative().child(button).when(open, |d| d.child(ui::dropdown(36., ui::menu_in("projects-menu-in", div().child(self.picker.clone())))))
        });
        let search = tipped(rail_button("nav-search", "search", f.palette), format!("Search all machines{}", f.search_keys))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(RailEvent::Palette)));
        let open = f.inbox.is_some();
        let bell = ui::popover_trigger(
            tipped(rail_button("nav-inbox", "inbox", open), "Inbox").when(f.unseen > 0, |d| d.child(ui::count_badge(f.unseen).top(px(-3.)).right(px(-3.)))),
            open,
            cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(RailEvent::Inbox)),
        );
        let inbox = div().relative().child(bell).children(f.inbox.clone().map(|inbox| hung(-8., 42., inbox)));
        let pages: Vec<_> = f
            .pages
            .iter()
            .map(|&(name, icon, screen)| {
                tipped(rail_button(SharedString::from(format!("nav-{}", name.to_lowercase())), icon, f.screen == screen), name)
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(RailEvent::Page(screen))))
            })
            .collect();
        let add =
            tipped(rail_button("nav-add-host", "plus", false), "Add a host").on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(RailEvent::AddHost)));
        // Only the machines scroll, so search, the pages and Settings stay in reach however many there are.
        let machines =
            div().id("nav-spaces").flex_shrink_1().min_h_0().w_full().pt(px(2.)).overflow_y_scroll().flex().flex_col().items_center().child(f.spaces.clone());
        let settings = tipped(rail_button("nav-settings", "settings", f.screen == Screen::Settings), "Settings")
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(RailEvent::Settings)));
        let bars = f.usage.iter().map(|&(p, left, level)| {
            let fill = if level == Level::Low { provider_color(p) } else { context::glyph(level) };
            div().w(px(24.)).h(px(3.)).flex().rounded(px(2.)).bg(SEPARATOR_STRONG).child(div().w(relative(left as f32 / 100.)).rounded(px(2.)).bg(fill))
        });
        // The divider starts under the header so it doesn't cut through the traffic lights, which overhang the rail.
        let divider = div().absolute().top(px(HEADER)).bottom_0().right_0().w(px(0.5)).bg(SEPARATOR);
        let separator = div().flex_none().w(px(20.)).h(px(0.5)).my(px(4.)).bg(SEPARATOR);
        // Solid under the nav fill, so a space's wash never shows through the rail, glass or not. It starts under the
        // header: the traffic lights overhang the rail, and the title bar behind them stays one piece with the sidebar's.
        let fill = div().absolute().top(px(HEADER)).bottom_0().left_0().right_0().bg(crate::spaces::wash::card_fill()).child(div().size_full().bg(nav_fill()));
        let title_bar = div().absolute().top_0().left_0().right_0().h(px(HEADER)).when(!f.washed, |d| d.bg(nav_fill()));
        root.child(
            div().relative().w(px(RAIL)).flex_none().h_full().child(fill).child(title_bar).child(
                drag_area(div())
                    .relative()
                    .size_full()
                    .pt(px(HEADER + 7.))
                    .pb(px(12.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .child(divider)
                    .child(toggle)
                    .children(project)
                    .child(search)
                    .child(inbox)
                    .children(pages)
                    .child(separator)
                    .child(machines)
                    .child(add)
                    .child(
                        div()
                            .flex_none()
                            .mt_auto()
                            .pt(px(6.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .child(settings)
                            .child(div().py(px(4.)).flex().flex_col().items_center().gap(px(3.)).children(bars)),
                    ),
            ),
        )
    }
}

impl Desktop {
    pub(crate) fn sync_rail(&self, cx: &mut Context<Self>) {
        let p = self.project.as_deref().unwrap_or_default();
        let project = (self.layout == Layout::Compact).then(|| {
            self.sync_picker(cx);
            self.project_mark(p, ui::mark_letter(&self.repo_name(p)))
        });
        let (order, current) = (self.space_order(), self.space());
        let frame = RailFrame {
            aside: self.layout == Layout::Sidebars,
            project,
            washed: self.wash().is_some(),
            spaces: self.rail_spaces(&order, &current, cx),
            palette: self.overlay == Some(Overlay::Palette),
            search_keys: crate::settings::hint(&crate::actions::OpenPalette, cx).map(|k| format!(" \u{b7} {k}")).unwrap_or_default(),
            unseen: crate::inbox::count(&self.agents),
            inbox: Inbox::hung_from(&self.sidebar.read(cx).inbox, self.layout != Layout::Focus, cx),
            screen: self.screen,
            pages: pages::offered(&self.agents).map(|p| (p.name, p.icon, p.screen)).collect(),
            usage: self.usage(),
        };
        self.sidebar.read(cx).rail.clone().update(cx, |r, cx| r.set(frame, cx));
    }

    pub(crate) fn on_rail_event(&mut self, _: &Entity<Rail>, ev: &RailEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            RailEvent::ToggleSidebar => self.toggle_sidebar(&crate::actions::ToggleSidebar, window, cx),
            RailEvent::Projects => self.toggle_project_picker(window, cx),
            RailEvent::Palette => self.open(Overlay::Palette, window, cx),
            RailEvent::Inbox => self.toggle_inbox(cx),
            RailEvent::Page(screen) => self.toggle_screen(*screen, window, cx),
            RailEvent::AddHost => self.add_host_from_sidebar(window, cx),
            RailEvent::Settings => self.open_settings(&crate::actions::OpenSettings, window, cx),
        }
    }
}
