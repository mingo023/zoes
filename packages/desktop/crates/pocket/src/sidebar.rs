pub(crate) mod aside;
pub(crate) mod drawer;
mod filter;
pub(crate) mod fold;
pub(crate) mod header;
pub(crate) mod host;
pub(crate) mod rail;
pub(crate) mod rename;
mod reorder;
pub(crate) mod row_menu;
mod scratch;
pub(crate) mod sections;
pub(crate) mod sessions;

use crate::desktop::Desktop;
use crate::desktop::chrome::{
    Column, HAS_LIGHTS, HEADER, Layout, Overlay, RAIL, RowMenu, Screen, TOGGLE, drag_area, host_opacity, id, state, strip_pad, strip_width,
};
use crate::desktop::project::Placement;
use crate::glide::Glide;
use crate::inbox::Inbox;
use crate::modals::host_finder::Opener;
use crate::region;
use crate::renames::{self, Renames, Slot};
use crate::sidebar::fold::{Closing, Fold};
use crate::sidebar::header::{HeaderEvent, ProjectsHeader};
use crate::sidebar::rail::Rail;
use crate::sidebar::rename::Rename;
use crate::sidebar::reorder::Reorder;
use crate::sidebar::sections::{Kind, Organize, TreeRow};
use crate::sidebar::sessions::SessionList;
use crate::spaces::Space;
use crate::spaces::header::SpaceHeader;
use crate::spaces::switcher::Switcher;
use crate::spaces::theme_card::ThemeCard;
use crate::status::{self, Card};
use crate::util::basename;
use agents::Agents;
use aside::{AsideFrame, RowMark, SidebarEvent, Tools, TreeFrame};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use store::sections::Sort;
use theme::*;

fn rolled_state(cards: &[Card]) -> Option<ui::State> {
    rolled(cards).map(|(s, _)| s)
}

/// `cards`' most urgent state and how many of them are in it.
fn rolled(cards: &[Card]) -> Option<(ui::State, usize)> {
    status::leading(cards.iter().map(|c| c.status)).map(|(s, n)| (state(s, 0, 0), n))
}

/// The cards in `tree`: those opened in it as a Local, else those whose folder it holds, as `tree_of` places folders.
pub(crate) fn in_tree(cards: Vec<Card>, tree: Option<&str>, tree_of: impl Fn(&str) -> Option<String>) -> Vec<Card> {
    cards.into_iter().filter(|c| if c.local.is_empty() { tree_of(&c.cwd).as_deref() == tree } else { Some(c.local.as_str()) == tree }).collect()
}

/// The row a folder in `tree` sits under: `tree` while the project's pocketd lists it (`listed`, `None` until it has),
/// else the project's `main` one, as a folder in a worktree the project doesn't list belongs to its main one.
pub(crate) fn row_of(tree: Option<String>, listed: Option<&[agents::worktrees::Tree]>, main: impl FnOnce() -> Option<String>) -> Option<String> {
    match (&tree, listed) {
        (Some(t), Some(rows)) if !rows.iter().any(|r| &r.path == t) => main(),
        _ => tree,
    }
}

/// Seconds the sidebar takes to collapse or come back: slower than the app's usual spring, as it moves the whole page.
const LEAD_RESPONSE: f32 = 0.38;

/// How far out the sidebar rests in `layout`.
fn lead_stop(layout: Layout) -> f32 {
    match layout {
        Layout::Focus => 0.,
        Layout::Sidebars => 1.,
    }
}

/// How much of a sidebar `full` wide shows `at` a point between collapsed and out.
fn aside_shown(at: f32, full: f32) -> f32 {
    full * at.clamp(0., 1.)
}

/// What a project's row says of its checkout and worktrees, which always show under it.
struct ProjectRow {
    git: bool,
    setting_up: bool,
}

impl ProjectRow {
    fn new(worktrees: Option<&[git::Worktree]>, setups: &HashMap<String, String>) -> Self {
        let git = worktrees.is_some_and(|w| !w.is_empty());
        let setting_up = worktrees.into_iter().flatten().any(|w| setting_up(setups, &w.path));
        Self { git, setting_up }
    }
}

/// Whether a terminal is setting up `tree`; `setups` maps terminals to the worktree they set up.
fn setting_up(setups: &HashMap<String, String>, tree: &str) -> bool {
    setups.values().any(|t| t == tree)
}

/// A tree's branch; a detached one names its folder.
pub(crate) fn tree_place(w: &git::Worktree) -> String {
    if w.branch.is_empty() || w.branch == "detached" { basename(&w.path) } else { w.branch.clone() }
}

/// A worktree row's label: its given name over its `tree_place`.
fn tree_label(w: &git::Worktree, agents: &Agents) -> String {
    agents.given_name(&w.path).map_or_else(|| tree_place(w), str::to_string)
}

/// The colour a working tree's label sweeps from; `None` while it isn't working, or motion is reduced.
fn sweep_base(state: Option<ui::State>, selected: bool, reduce_motion: bool) -> Option<Token> {
    (state == Some(ui::State::Working) && !reduce_motion).then_some(label_color(selected))
}

fn label_color(selected: bool) -> Token {
    if selected { TEXT } else { TEXT_BODY }
}

/// A tree row's label, sweeping from `sweeps` while its tree works.
fn tree_name(tree: &str, label: String, sweeps: Option<Token>) -> AnyElement {
    match sweeps {
        Some(base) => ui::sweep(id(format!("aside-sweep:{tree}")), label.into(), base).into_any_element(),
        None => label.into_any_element(),
    }
}

fn row_was(renames: &Renames, tree: &str, label: &str) -> Option<(String, Instant)> {
    let now = Instant::now();
    // An unnamed tree shows its branch, so a branch rename renames it too.
    [Slot::Name, Slot::Branch].into_iter().find_map(|slot| renames.was(tree, slot, label, now)).map(|(from, at)| (from.to_string(), at))
}

/// A tree row's label: decoding out of the one it replaced while a rename is fresh, else as `tree_name` draws it.
fn row_name(was: Option<&(String, Instant)>, tree: &str, label: String, state: Option<ui::State>, selected: bool, reduce_motion: bool) -> AnyElement {
    let was = was.map(|(from, at)| (from.as_str(), *at));
    renames::decoding(format!("aside-rename:{tree}:{label}"), was, &label, label_color(selected), reduce_motion)
        .unwrap_or_else(|| tree_name(tree, label, sweep_base(state, selected, reduce_motion)))
}

/// `label` bright and semibold while its tree is done, which lasts until it is viewed.
/// Styled outside the marquee, which measures the label in the style it inherits.
fn done_name(label: AnyElement, state: Option<ui::State>) -> AnyElement {
    match state {
        Some(ui::State::Done(..)) => div().text_color(TEXT).font_weight(FontWeight::SEMIBOLD).child(label).into_any_element(),
        _ => label,
    }
}

pub struct Sidebar {
    pub(crate) search: Entity<InputState>,
    pub(crate) sessions: Entity<SessionList>,
    pub(crate) space_header: Entity<SpaceHeader>,
    pub(crate) theme_card: Entity<ThemeCard>,
    pub(crate) rail_spaces: Entity<Switcher>,
    /// Where a right-click opened the row menu; `None` drops it under its `···` button.
    pub(crate) menu_at: Option<Point<Pixels>>,
    pub(crate) inbox: Entity<Inbox>,
    pub(crate) rail: Entity<Rail>,
    pub(crate) agent_cli: Entity<crate::agent_cli::AgentCli>,
    /// The worktree row being renamed.
    pub(crate) rename: Option<Rename>,
    pub(crate) header: Entity<ProjectsHeader>,
    pub(crate) organize: Organize,
    pub(crate) closing: Closing,
    /// Set only while the sidebar draws; see `Desktop::placed`.
    pub(crate) placement: RefCell<Option<Placement>>,
    frame: Option<AsideFrame>,
    /// How far out the sidebar is, between its `lead_stop`s.
    pub(crate) lead: Glide,
    reorder: Reorder,
    pub(crate) drawer: drawer::Drawer,
}

impl Sidebar {
    pub fn new(agent_skips: std::collections::BTreeSet<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search sessions…"));
        let sessions = cx.new(|_| SessionList::new(search.clone()));
        let inbox = cx.new(|cx| Inbox::new(window, cx));
        let rail = cx.new(|_| Rail::default());
        let header = cx.new(|cx| ProjectsHeader::new(window, cx));
        let theme_card = cx.new(|_| ThemeCard::new());
        let space_header = cx.new(|cx| SpaceHeader::new(theme_card.clone(), cx));
        let rail_spaces = cx.new(|_| Switcher::default());
        Self {
            search,
            sessions,
            space_header,
            theme_card,
            rail_spaces,
            menu_at: None,
            inbox,
            rail,
            agent_cli: cx.new(|_| crate::agent_cli::AgentCli::new(agent_skips)),
            rename: None,
            header,
            organize: Organize::default(),
            closing: Closing::default(),
            placement: RefCell::default(),
            frame: None,
            lead: Glide::default().response(LEAD_RESPONSE),
            reorder: Reorder::default(),
            drawer: Default::default(),
        }
    }

    pub(crate) fn list_scrolls(&self) -> [ScrollHandle; 2] {
        [self.reorder.threads.clone(), self.reorder.projects.clone()]
    }

    /// Steps the sidebar toward `layout`; true while it still moves.
    pub(crate) fn tick(&mut self, layout: Layout, now: Instant, reduce_motion: bool) -> bool {
        self.lead.tick(lead_stop(layout), now, reduce_motion)
    }

    pub(crate) fn query(&self, cx: &App) -> String {
        self.header.read(cx).filter.query(cx)
    }

    pub(crate) fn lit(&self, cx: &App, project: &str, tree: Option<&str>) -> bool {
        self.header.read(cx).filter.lit(project, tree)
    }

    /// Shuts the drawer; one still out stays where it is as the sidebar, rather than the page sliding off it again.
    pub(crate) fn pin_drawer(&mut self) {
        if self.drawer.open {
            self.lead = Glide::from(1.).response(LEAD_RESPONSE);
        }
        self.drawer.shut();
    }

    pub(crate) fn menu_open(&self, cx: &App) -> bool {
        self.inbox.read(cx).open || self.header.read(cx).menu_open() || self.space_header.read(cx).menu_open(cx)
    }

    pub(crate) fn close(&mut self, fold: Fold, cx: &mut Context<Self>) {
        self.closing.start(fold);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(fold::SHUTTING + Duration::from_millis(50)).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn shut_menus(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.menu_at = None;
        self.inbox.update(cx, |i, cx| i.shut(cx));
        self.header.update(cx, |h, cx| h.shut(cx));
        self.space_header.update(cx, |h, cx| h.shut(cx));
    }
}

impl Desktop {
    pub(crate) fn sidebar_subs(sidebar: &Entity<Sidebar>, window: &mut Window, cx: &mut Context<Self>) -> Vec<Subscription> {
        let (search, sessions, space_header, theme_card, rail_spaces, inbox, rail, header) = {
            let s = sidebar.read(cx);
            (
                s.search.clone(),
                s.sessions.clone(),
                s.space_header.clone(),
                s.theme_card.clone(),
                s.rail_spaces.clone(),
                s.inbox.clone(),
                s.rail.clone(),
                s.header.clone(),
            )
        };
        vec![
            cx.observe(sidebar, |_, _, cx| cx.notify()),
            cx.subscribe_in(sidebar, window, Self::on_sidebar_event),
            cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe_in(&sessions, window, Self::on_sessions_event),
            cx.subscribe_in(&header, window, Self::on_header_event),
            cx.observe(&header, |_, _, cx| cx.notify()),
            cx.subscribe_in(&inbox, window, Self::on_inbox_event),
            cx.observe(&inbox, |_, _, cx| cx.notify()),
            cx.subscribe_in(&space_header, window, Self::on_space_header_event),
            cx.subscribe_in(&theme_card, window, Self::on_theme_card_event),
            cx.subscribe_in(&rail_spaces, window, Self::on_switcher_event),
            cx.subscribe_in(&rail, window, Self::on_rail_event),
        ]
    }

    fn on_header_event(&mut self, header: &Entity<ProjectsHeader>, ev: &HeaderEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            HeaderEvent::Menu => {
                self.close_menus(cx);
                header.update(cx, |h, cx| h.show(cx));
            }
            HeaderEvent::OpenFilter => self.open_filter(window, cx),
            HeaderEvent::FilterKey(key) => self.filter_key(key, window, cx),
            HeaderEvent::Filtered => self.filtered(cx),
            HeaderEvent::FilterClosed => self.shut_filtered_folds(cx),
            HeaderEvent::NewGroup => self.new_group(None, window, cx),
            HeaderEvent::Sort(sort) => {
                self.store.sections.sort = *sort;
                self.store.save();
            }
            HeaderEvent::OpenFolder => self.open_folder(Opener::Sidebar, window, cx),
            HeaderEvent::CloneProject => self.clone_project(window, cx),
        }
        cx.notify();
    }

    fn on_sidebar_event(&mut self, _: &Entity<Sidebar>, ev: &SidebarEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            SidebarEvent::SelectTree { project, tree, progress } => {
                if let Some(tree) = tree.as_ref().filter(|_| *progress) {
                    self.creates.update(cx, |c, _| c.show_progress(tree));
                }
                self.select_tree(project.clone(), tree.clone(), cx);
            }
            SidebarEvent::Palette => self.open(Overlay::Palette, window, cx),
            SidebarEvent::OpenChanges => self.show_panel(workspace::Panel::Changes, cx),
            SidebarEvent::Rename(tree) => self.start_rename(tree.clone(), window, cx),
            SidebarEvent::Renamed { tree, title } => self.save_rename(tree, title, cx),
            SidebarEvent::GroupRenamed { group, name } => {
                self.store.sections.rename_group(*group, name);
                self.store.save();
                cx.notify();
            }
            SidebarEvent::DropTree { project, from, to } => {
                let keys = self.tree_rows(project, &self.trees_shown(project, cx).unwrap_or_default(), cx).into_iter().map(|r| r.key).collect();
                self.store.sections.move_tree(project, keys, from, to);
                self.store.save();
                cx.notify();
            }
            SidebarEvent::DropProject { path, onto, section } => {
                if self.store.sections.sort == Sort::Manual {
                    self.store.move_project(path, onto);
                }
                self.drop_into(path, *section);
                cx.notify();
            }
            SidebarEvent::DropInto { path, section } => {
                self.drop_into(path, *section);
                cx.notify();
            }
            SidebarEvent::TogglePins => {
                self.store.sections.pins_folded = !self.store.sections.pins_folded;
                if self.store.sections.pins_folded {
                    self.sidebar.update(cx, |s, cx| s.close(Fold::Pinned, cx));
                }
                self.store.save();
                cx.notify();
            }
            SidebarEvent::ToggleGroup { id, clicks } => {
                // A double-click's second click undoes the fold its first made.
                self.store.sections.toggle_group(*id);
                if self.store.sections.group(*id).is_some_and(|g| g.folded) {
                    self.sidebar.update(cx, |s, cx| s.close(Fold::Group(*id), cx));
                }
                self.store.save();
                if *clicks > 1 {
                    return self.start_group_rename(*id, window, cx);
                }
                cx.notify();
            }
            SidebarEvent::NewScratch => self.new_session_without_project(window, cx),
            SidebarEvent::DropScratch { from, to } => {
                self.store.move_project(from, to);
                self.store.save();
                cx.notify();
            }
            SidebarEvent::Menu(ev) => self.on_menu_event(ev.clone(), window, cx),
            SidebarEvent::Swipe(e) => self.swipe_spaces(e, window, cx),
            SidebarEvent::RestartToUpdate => self.restart_to_update(cx),
            SidebarEvent::DismissWhatsNew => self.dismiss_whats_new(cx),
            SidebarEvent::OpenFolder => self.open_folder(Opener::Sidebar, window, cx),
            SidebarEvent::CloneProject => self.clone_project(window, cx),
            SidebarEvent::Drag(col, width) => self.drag_edge(*col, *width, cx),
            SidebarEvent::ResetWidth(col) => self.reset_width(*col, cx),
        }
    }

    pub(crate) fn open_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.sidebar.read(cx).header.clone().update(cx, |h, cx| h.open_filter(window, cx));
        cx.notify();
    }

    /// How wide the expanded sidebar is.
    pub(crate) fn aside_width(&self) -> f32 {
        self.width(Column::Projects, 240.)
    }

    /// How much of the sidebar shows now, as it moves between layouts.
    pub(crate) fn aside_shown(&self, cx: &App) -> f32 {
        aside_shown(self.sidebar.read(cx).lead.at(), self.aside_width())
    }

    /// How wide the lead column is now: the rail and what shows of the sidebar. Settings, a page of its own, has none.
    pub(crate) fn lead_width(&self, cx: &App) -> f32 {
        if self.screen == Screen::Settings {
            return 0.;
        }
        RAIL + self.aside_shown(cx)
    }

    /// The lead column: the rail, and the sidebar beside it, which keeps its width as it collapses so nothing in it
    /// reflows. The title strip runs over both.
    pub(crate) fn lead(&self, _: &Window, cx: &mut Context<Self>) -> Div {
        let (wide, shown) = (self.aside_width(), self.aside_shown(cx));
        self.sync_rail(cx);
        if shown > 0. {
            self.sync_aside(cx);
        } else {
            self.space_header_set(&self.space(), cx);
        }
        let rail = div().flex_none().h_full().child(region::cached(&self.sidebar.read(cx).rail, region::column(RAIL)));
        let side = div().flex_none().h_full().w(px(shown)).overflow_hidden().when(shown > 0., |d| d.child(region::cached(&self.sidebar, region::column(wide))));
        let strip = self.title_strip(shown, cx);
        // Collapsed, the strip overhangs the page, which draws after the lead; deferred, it draws over the page, but
        // not over a modal overlay's scrim. The palette has none.
        let strip = match self.overlay {
            None | Some(Overlay::Palette) => deferred(strip).into_any_element(),
            Some(_) => strip.into_any_element(),
        };
        // Opened from the keyboard alone, since the title strip has no bell.
        let inbox = self.sidebar.read(cx).inbox.clone();
        let inbox = inbox.read(cx).open.then(|| crate::inbox::hung(HEADER, strip_pad(HAS_LIGHTS, self.store.appearance.zoom_factor()), inbox));
        div().relative().flex().flex_none().h_full().child(rail).child(side).child(strip).children(inbox)
    }

    /// The title strip over the rail and the `shown` sidebar: past the traffic lights, the space's host, then the
    /// sidebar toggle, which stays in reach as the sidebar collapses while the host fades out.
    fn title_strip(&self, shown: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let pad = strip_pad(HAS_LIGHTS, self.store.appearance.zoom_factor());
        let tip = if self.layout == Layout::Sidebars { "Hide sidebar" } else { "Show sidebar" };
        let toggle = rail::tipped(
            ui::control(div().id("aside-collapse"))
                .group("aside-collapse")
                .size(px(TOGGLE))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(7.))
                .cursor_pointer()
                .hover(|s| s.bg(FILL_2))
                .active(|s| s.bg(FILL_3))
                .child(icon("sidebar", 16., TEXT_2).group_hover("aside-collapse", |s| s.text_color(TEXT))),
            tip,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_sidebar(&crate::actions::ToggleSidebar, window, cx)));
        let opacity = host_opacity(shown);
        // Gone rather than see-through once faded, so it can't be pressed.
        let host = div().flex_1().min_w_0().when(opacity > 0., |d| d.opacity(opacity).child(self.sidebar.read(cx).space_header.clone()));
        // Occludes the drag areas under it, the rail's and the page bar's, so a double-click zooms the window once.
        drag_area(div())
            .id("title-strip")
            .on_hover(cx.listener(|this, on: &bool, _, cx| this.point_drawer(drawer::Spot::Strip, *on, cx)))
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .w(px(strip_width(shown, pad)))
            .h(px(HEADER))
            .pl(px(pad))
            .pr(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(host)
            .child(toggle)
    }

    /// `state` of a tree in `p`, as a row shows it: a host that can't be reached has nothing working, so its spinners stop.
    pub(super) fn calm(&self, p: &str, state: Option<ui::State>) -> Option<ui::State> {
        let unreachable = hosts::split(p).0.is_some_and(|h| !self.fleet.hosts.links.online(h));
        state.filter(|s| !(unreachable && *s == ui::State::Working))
    }

    pub(super) fn tree_cards(&self, project: &str, tree: &str, cx: &App) -> Vec<Card> {
        let listed = self.agents.projects.get(project).map(Vec::as_slice);
        in_tree(self.cards(project, cx), Some(tree), |cwd| row_of(self.tree_of(cwd, cx), listed, || self.tree_of(project, cx)))
    }

    pub(crate) fn sync_aside(&self, cx: &mut Context<Self>) {
        let space = self.space();
        self.space_header_set(&space, cx);
        self.projects_header(cx);
        let frame = self.placed(cx, |cx| self.aside_frame(&space, cx));
        self.sidebar.update(cx, |s, cx| s.set_frame(frame, cx));
    }

    fn aside_frame(&self, space: &Space, cx: &mut Context<Self>) -> AsideFrame {
        let reduce_motion = cx.reduce_motion();
        let locked = self.locked_space().is_some();
        // A locked header hides the filter field, so its query mustn't keep filtering.
        let query = if locked { String::new() } else { self.sidebar.read(cx).query(cx) };
        AsideFrame {
            width: self.aside_width(),
            seam: self.overlay.is_none(),
            washed: self.wash().is_some(),
            reduce_motion,
            scratch: self.scratch_frame(&query, space, cx),
            locked,
            body: self.body_frame(&query, space, cx),
            slide: self.spaces.sliding(Instant::now()).filter(|_| !reduce_motion && !self.capturing),
            unwashing: self.unwashing(cx),
            tools: self.tools_in_aside(cx).then(|| Tools { search_keys: crate::settings::hint(&crate::actions::OpenPalette, cx).unwrap_or_default() }),
            update: self.updates.update.clone(),
            star: self.star.read(cx).visible().then(|| self.star.clone()),
            menu: self.row_menu.as_ref().filter(|m| !matches!(m, RowMenu::Session(_))).and(self.menu_frame(cx)),
        }
    }

    pub(super) fn tree_frame(
        &self,
        p: &str,
        row: &TreeRow,
        current: Option<&str>,
        setups: &HashMap<String, String>,
        sub: Option<String>,
        cx: &App,
    ) -> TreeFrame {
        let key = row.key.as_str();
        let selected = current == Some(key);
        let lit = self.sidebar.read(cx).lit(cx, p, Some(key));
        let base = |label: String, state, mark, renames, menus| TreeFrame {
            project: p.to_string(),
            key: key.to_string(),
            was: row_was(&self.renames, key, &label),
            label,
            kind: row.kind,
            ix: row.ix,
            sub: None,
            selected,
            state,
            mark,
            diff: None,
            lit,
            renames,
            menus,
        };
        match row.kind {
            Kind::Worktree => {
                let (failed, setting) = (self.creates.read(cx).failed(key), setting_up(setups, key));
                let state = self.calm(p, rolled_state(&self.tree_cards(p, key, cx)).filter(|_| !failed && !setting));
                let mark = if failed {
                    Some(RowMark::Failed)
                } else if setting {
                    Some(RowMark::Setting)
                } else {
                    None
                };
                let diff = self.repos.get(key).filter(|r| !r.files.is_empty()).map(|r| r.totals());
                TreeFrame { diff, sub, ..base(row.label.clone(), state, mark, self.agents.names_offered(), true) }
            }
            Kind::Own | Kind::Local => {
                let own = row.kind == Kind::Own;
                let renames = self.agents.renames_offered(key);
                let pins = self.store.projects.iter().any(|k| k == p);
                let state = self.calm(p, rolled_state(&self.tree_cards(p, key, cx)));
                let (label, sub) = match sub {
                    Some(project) if own => (project, Some(self.local_name(key))),
                    sub => (self.local_name(key), sub),
                };
                TreeFrame { sub, ..base(label, state, None, renames, pins || renames) }
            }
        }
    }
}

/// `label`, then `sub` dimmed after it. An `editing` field has no width of its own, so it takes the room `sub` leaves.
fn with_sub(label: AnyElement, sub: Option<String>, editing: bool) -> AnyElement {
    match sub {
        Some(sub) => div()
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .child(div().min_w_0().truncate().when(editing, |d| d.flex_1()).child(label))
            .child(div().flex_none().text_size(px(12.)).text_color(TEXT_3).child(sub))
            .into_any_element(),
        None => label,
    }
}

#[cfg(test)]
mod tests {
    use super::{ProjectRow, aside_shown, in_tree, lead_stop, row_of, setting_up, sweep_base, tree_label};
    use crate::desktop::chrome::Layout;
    use crate::status::{self, Card};
    use agents::{Agents, Summary};
    use std::collections::HashMap;

    fn card(id: &str, cwd: &str) -> Card {
        status::card(&Summary { id: id.into(), status: "idle".into(), attached: true, ..Default::default() }, cwd)
    }

    fn ids(cards: Vec<Card>) -> Vec<String> {
        cards.into_iter().map(|c| c.id).collect()
    }

    fn tree_of(cwd: &str) -> Option<String> {
        match cwd {
            "/p" | "/p/src" => Some("/p".into()),
            "/wt" => Some("/wt".into()),
            _ => None,
        }
    }

    #[test]
    fn the_sidebar_shows_evenly_from_nothing_to_its_width() {
        assert_eq!([Layout::Focus, Layout::Sidebars].map(|l| aside_shown(lead_stop(l), 240.)), [0., 240.]);
        assert_eq!([aside_shown(0.25, 240.), aside_shown(0.5, 240.), aside_shown(1.2, 240.)], [60., 120., 240.]);
    }

    #[test]
    fn a_trees_cards_are_those_whose_folder_it_holds() {
        let cards = vec![card("a", "/p"), card("b", "/wt"), card("c", "/p/src"), card("d", "/lost")];
        assert_eq!(ids(in_tree(cards, Some("/p"), tree_of)), vec!["a", "c"]);
    }

    #[test]
    fn a_locals_cards_are_those_opened_in_it_whatever_their_folder() {
        let local = |id: &str, local: &str| Card { local: local.into(), ..card(id, "/p") };
        let cards = vec![card("a", "/p"), local("b", "l1"), local("c", "l2")];
        assert_eq!(ids(in_tree(cards.clone(), Some("l1"), tree_of)), vec!["b"]);
        assert_eq!(ids(in_tree(cards, Some("/p"), tree_of)), vec!["a"]);
    }

    #[test]
    fn a_session_in_a_worktree_pocketd_leaves_off_the_sidebar_sits_under_the_main_row() {
        let listed = [agents::worktrees::Tree { path: "/p".into(), is_main: true, ..Default::default() }];
        let tree_of = |cwd: &str| if cwd.starts_with("/agents/fork") { Some("/agents/fork".to_string()) } else { tree_of(cwd) };
        let row = |cwd: &str| row_of(tree_of(cwd), Some(&listed), || Some("/p".into()));
        let cards = vec![card("a", "/p"), card("fork", "/agents/fork/src")];
        assert_eq!(ids(in_tree(cards, Some("/p"), row)), vec!["a", "fork"]);
        assert_eq!(row_of(Some("/wt".into()), None, || Some("/p".into())), Some("/wt".into()), "kept until pocketd lists the project");
    }

    #[test]
    fn no_tree_holds_the_cards_outside_every_tree() {
        let cards = vec![card("a", "/p"), card("d", "/lost")];
        assert_eq!(ids(in_tree(cards, None, tree_of)), vec!["d"]);
    }

    fn tree(path: &str, main: bool) -> git::Worktree {
        git::Worktree { path: path.into(), branch: String::new(), main, made: false, created: None }
    }

    #[test]
    fn a_project_lists_trees_once_git_has_its_checkout() {
        let none = HashMap::new();
        let git = |trees: Option<&[git::Worktree]>| ProjectRow::new(trees, &none).git;
        assert_eq!([git(None), git(Some(&[])), git(Some(&[tree("/p", true)]))], [false, false, true]);
    }

    #[test]
    fn a_project_shows_any_of_its_worktrees_setting_up() {
        let setups: HashMap<String, String> = [("term".to_string(), "/wt".to_string())].into();
        let trees = [tree("/p", true), tree("/wt", false)];
        let row = ProjectRow::new(Some(&trees), &setups).setting_up;
        let idle = ProjectRow::new(Some(&trees[..1]), &setups).setting_up;
        assert_eq!((row, idle, setting_up(&setups, "/wt"), setting_up(&setups, "/p")), (true, false, true, false));
    }

    #[test]
    fn a_worktree_shows_its_name_over_its_branch_and_a_detached_one_its_folder() {
        let named = git::Worktree { path: "/wt/calm-otter".into(), branch: "fix-login".into(), main: false, made: false, created: None };
        let (mut name, none) = (Agents::default(), Agents::default());
        name.set_name("/wt/calm-otter", "Fix the login form");
        assert_eq!(tree_label(&named, &name), "Fix the login form");
        assert_eq!(tree_label(&named, &none), "fix-login");
        let detached = git::Worktree { branch: "detached".into(), ..named };
        assert_eq!(tree_label(&detached, &none), "calm-otter");
        assert_eq!(tree_label(&detached, &name), "Fix the login form");
    }

    #[test]
    fn only_a_working_trees_label_sweeps_and_never_with_motion_reduced() {
        let got = [
            sweep_base(Some(ui::State::Working), false, false),
            sweep_base(Some(ui::State::Working), true, false),
            sweep_base(Some(ui::State::NeedsYou), false, false),
            sweep_base(None, false, false),
            sweep_base(Some(ui::State::Working), false, true),
        ];
        assert_eq!(got, [Some(theme::TEXT_BODY), Some(theme::TEXT), None, None, None]);
    }
}
