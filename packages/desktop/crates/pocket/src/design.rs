//! The Design page: the library of designs pocketd keeps, in folders across projects.

pub(crate) mod agent;
mod bulk_bar;
mod card;
pub(crate) mod chip;
mod dialogs;
mod edit;
mod editor;
mod folders;
mod grid;
pub(crate) mod library;
mod menus;
mod notice;
mod open;
mod page;
mod pane;
mod saves;
mod source;
mod states;
mod thumbs;
mod toolbar;

use agents::design::{Design as Record, Folder, Load, Pending};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use library::{Filters, Named, Picks, Scope, Sort, View};
use notice::{Move, Notices};
use std::collections::HashMap;

pub(crate) use saves::{Save, Saves};

/// Something the page asks of the desktop, which holds the catalog and talks to pocketd.
pub(crate) enum DesignEvent {
    Leave,
    /// A new session that asks an agent for a design, or a project to hold one when there is none.
    New,
    Open(String),
    CreateFolder {
        name: String,
        designs: Vec<String>,
    },
    RenameFolder {
        id: String,
        name: String,
    },
    DeleteFolder(String),
    Move {
        designs: Vec<String>,
        folder: Option<String>,
    },
    Refresh,
    /// The designs on screen changed: their pictures are wanted.
    Pictures,
    FocusRoot,
}

impl EventEmitter<DesignEvent> for Design {}

/// What the page's primary button does.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Start {
    Design,
    /// There is no project on this Mac to keep a design in.
    Project,
}

impl Start {
    pub(super) fn label(self) -> &'static str {
        match self {
            Start::Design => "New design",
            Start::Project => "Add a project",
        }
    }

    /// What an empty library says over the button.
    pub(super) fn invitation(self) -> &'static str {
        match self {
            Start::Design => "Ask an agent for a page and it opens here, ready to edit.",
            Start::Project => "Designs live in a project. Add one to start.",
        }
    }

    pub(super) fn of(projects: usize) -> Self {
        if projects == 0 { Start::Project } else { Start::Design }
    }
}

/// A popover or menu over the page, at most one.
#[derive(Clone, PartialEq)]
pub(super) enum Menu {
    Filter,
    Sort,
    Move(String),
    MovePicked,
    Folder(String),
}

impl Menu {
    fn hangs(&self, visible: &[&str], picks: &Picks, folders: &[Folder]) -> bool {
        match self {
            Menu::Move(id) => visible.contains(&id.as_str()),
            Menu::MovePicked => !picks.picked.is_empty(),
            Menu::Folder(id) => folders.iter().any(|f| &f.id == id),
            Menu::Filter | Menu::Sort => true,
        }
    }
}

/// A dialog over the page, at most one.
#[derive(Clone, PartialEq)]
pub(super) enum Dialog {
    /// A new folder, with `designs` moved into it in the same step.
    New {
        designs: Vec<String>,
    },
    Rename {
        id: String,
    },
    /// Deleting `id`, once the user has seen what it holds.
    Delete {
        id: String,
    },
}

/// What a drag carries: the card under the pointer. A drop works out the rest from the picks, since it is handed this and not the preview.
#[derive(Clone)]
pub(super) struct DragDesigns {
    pub(super) id: String,
    pub(super) title: String,
    /// How many designs go along, for the preview.
    pub(super) count: usize,
}

impl Render for DragDesigns {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use theme::*;
        let label = if self.count == 1 { self.title.clone() } else { format!("{} designs", self.count) };
        div()
            .h(px(28.))
            .max_w(px(320.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .bg(POPOVER)
            .shadow(vec![ui::ring(SEPARATOR_STRONG, 1.), ui::shadow(SHADOW, 4., 12.)])
            .text_size(px(12.5))
            .text_color(TEXT)
            .child(div().min_w_0().truncate().child(label))
    }
}

pub(crate) struct Design {
    designs: Vec<Record>,
    folders: Vec<Folder>,
    /// The catalog revision `designs` and `folders` were taken at.
    revision: u64,
    names: HashMap<String, String>,
    /// Whether the chats have yet to hear of the designs and names here.
    unheard: bool,
    pub(super) filters: Filters,
    view: View,
    pub(super) picks: Picks,
    load: Load,
    stale: bool,
    offered: bool,
    online: bool,
    /// How many designs each project has, whatever the library shows.
    counts: HashMap<String, usize>,
    pub(super) search: Entity<InputState>,
    pub(super) searching: bool,
    pub(super) name: Entity<InputState>,
    pub(super) name_problem: Option<&'static str>,
    pub(super) menu: Option<Menu>,
    filter_menu: Entity<menus::FilterMenu>,
    pub(super) dialog: Option<Dialog>,
    dialog_focus: dialogs::Focus,
    pub(super) folders_open: bool,
    /// Where the folder strip is scrolled to.
    strip: ScrollHandle,
    /// Runs while the strip's scroll thumb shows it moving.
    strip_moves: Option<Task<()>>,
    pub(super) scroll: UniformListScrollHandle,
    /// The library's width, from the window's, as the last draw took it.
    pub(super) width: f32,
    /// `None` where this client may not start a session.
    pub(super) start: Option<Start>,
    notices: Notices,
    /// Takes a success off the page; replaced with the notice it was for.
    notice_timer: Option<Task<()>>,
    /// The design asked for to open, whose document has not come.
    pub(crate) opening: Option<String>,
    /// The designs open as tabs, by host and id; each holds its own draft and history, so a switch to another design leaks nothing into it.
    pub(crate) editors: HashMap<pane::Slot, Entity<editor::Editor>>,
    pub(crate) editor_subs: HashMap<pane::Slot, Subscription>,
    pub(crate) thumbs: thumbs::Thumbs,
    /// What an agent's Design tools asked of the open designs: their binds and the reviews under way.
    pub(crate) agent: agent::State,
    /// Whether the connection was up when the open designs were last told.
    pub(crate) link_seen: bool,
    /// The designs the grid drew last, as pictures of them are wanted.
    pub(crate) wanted: Vec<thumbs::Key>,
    pub(super) now_ms: i64,
    _subs: Vec<Subscription>,
}

impl Design {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search designs"));
        let name = cx.new(|cx| InputState::new(window, cx));
        let subs = vec![
            cx.subscribe(&search, |this, input, ev: &InputEvent, cx| {
                match ev {
                    InputEvent::Change => {
                        let query = input.read(cx).value().to_string();
                        return this.refilter(|f| f.query = query, cx);
                    }
                    InputEvent::Focus => this.searching = true,
                    InputEvent::Blur => this.searching = false,
                    _ => return,
                }
                cx.notify();
            }),
            cx.subscribe(&name, |this, input, ev: &InputEvent, cx| {
                match ev {
                    InputEvent::Change => {
                        let text = input.read(cx).value().to_string();
                        this.name_problem = this.refusal(&text);
                    }
                    _ => return,
                }
                cx.notify();
            }),
        ];
        let page = cx.entity().downgrade();
        let filter_menu = cx.new(|_| menus::FilterMenu(page));
        Self {
            designs: Vec::new(),
            folders: Vec::new(),
            revision: 0,
            names: HashMap::new(),
            unheard: false,
            filters: Filters::default(),
            view: View::build(&[], &[], &Filters::default(), |_| None),
            picks: Picks::default(),
            load: Load::Idle,
            stale: false,
            offered: false,
            online: false,
            counts: HashMap::new(),
            search,
            searching: false,
            name,
            name_problem: None,
            menu: None,
            filter_menu,
            dialog: None,
            dialog_focus: dialogs::Focus::new(cx),
            folders_open: true,
            strip: ScrollHandle::new(),
            strip_moves: None,
            scroll: UniformListScrollHandle::new(),
            width: 0.,
            start: None,
            notices: Notices::default(),
            notice_timer: None,
            opening: None,
            editors: HashMap::new(),
            editor_subs: HashMap::new(),
            thumbs: thumbs::Thumbs::default(),
            agent: agent::State::default(),
            link_seen: false,
            wanted: Vec::new(),
            now_ms: 0,
            _subs: subs,
        }
    }

    /// Takes the catalog's state, and its projection when that is new; false when nothing it shows changed.
    pub(crate) fn sync(&mut self, catalog: &agents::design::Catalog, names: &HashMap<String, String>) -> bool {
        let state = (catalog.load().clone(), catalog.stale(), catalog.offered(), catalog.online());
        let moved = state != (self.load.clone(), self.stale, self.offered, self.online);
        (self.load, self.stale, self.offered, self.online) = state;
        let mut changed = false;
        if self.revision != catalog.revision() {
            self.designs = catalog.designs().to_vec();
            self.folders = catalog.folders().to_vec();
            self.revision = catalog.revision();
            self.counts = library::project_counts(&self.designs);
            changed = true;
        }
        if &self.names != names {
            self.names.clone_from(names);
            changed = true;
        }
        self.unheard |= changed;
        if changed || moved {
            self.rebuild();
            self.settle_after_feed();
        }
        changed || moved
    }

    /// Whether the chats are to hear what the library holds, once for each change; a page draw may have taken the change in first.
    pub(super) fn take_unheard(&mut self) -> bool {
        self.load == Load::Ready && std::mem::take(&mut self.unheard)
    }

    fn rebuild(&mut self) {
        let names = &self.names;
        self.view = View::build(&self.designs, &self.folders, &self.filters, |id| names.get(id).cloned());
        let visible = self.view.visible_ids();
        self.picks.keep(&visible);
        self.menu = self.menu.take().filter(|m| m.hangs(&visible, &self.picks, &self.folders));
    }

    /// Forgets what the new catalog no longer holds: a folder in scope, a dialog on a folder that went.
    fn settle_after_feed(&mut self) {
        if let Scope::Folder(id) = &self.filters.scope
            && !self.folders.iter().any(|f| &f.id == id)
        {
            self.filters.scope = Scope::All;
            self.rebuild();
            self.to_top();
        }
        let gone = |id: &str| !self.folders.iter().any(|f| f.id == id);
        if let Some(Dialog::Rename { id } | Dialog::Delete { id }) = &self.dialog
            && gone(id)
        {
            self.dialog = None;
        }
    }

    /// Whether there is a design or a folder. Until then the page only says how to begin.
    pub(super) fn holds_anything(&self) -> bool {
        !self.designs.is_empty() || !self.folders.is_empty()
    }

    pub(crate) fn count_in(&self, projects: &[String]) -> usize {
        projects.iter().filter_map(|p| self.counts.get(p)).sum()
    }

    /// Whether the project filter is exactly `projects`, whatever folder or search narrows them.
    pub(crate) fn scoped_to(&self, projects: &[String]) -> bool {
        self.filters.of_exactly(projects)
    }

    /// Whether the library shows less than everything: a project, a folder or a query.
    pub(crate) fn narrowed(&self) -> bool {
        !self.filters.projects.is_empty() || self.filters.scope != Scope::All || !self.filters.query.is_empty()
    }

    /// Shows the designs of `projects` only, or all of them, from the top.
    pub(crate) fn scope_to(&mut self, projects: Option<Vec<String>>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_all();
        self.picks.clear();
        let sort = self.filters.sort;
        self.refilter(|f| *f = Filters { projects: projects.unwrap_or_default().into_iter().collect(), sort, ..Filters::default() }, cx);
        self.show_query(window, cx);
        self.to_top();
    }

    /// Every change the user makes to what the library shows.
    fn refilter(&mut self, change: impl FnOnce(&mut Filters), cx: &mut Context<Self>) {
        let before = self.filters.clone();
        change(&mut self.filters);
        self.rebuild();
        if self.filters.starts_over(&before) {
            self.to_top();
        }
        self.notices.clear();
        cx.notify();
    }

    fn to_top(&self) {
        self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
    }

    /// Writes the query in the field. `set_value` tells nobody it changed, so the filter has to be changed first.
    fn show_query(&self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.filters.query.clone();
        self.search.update(cx, |s, cx| s.set_value(query, window, cx));
    }

    pub(crate) fn close_all(&mut self) {
        self.menu = None;
        self.dialog = None;
    }

    pub(crate) fn is_modal_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// Esc: what is topmost goes first: a dialog or menu, then the selection, the query, the folder. False when only the page is left.
    pub(crate) fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.dialog.take().is_some() || self.menu.take().is_some() {
            cx.emit(DesignEvent::FocusRoot);
        } else if self.picks.active() {
            self.picks.clear();
        } else {
            let mut widened = false;
            self.refilter(|f| widened = f.widen(), cx);
            if !widened {
                return false;
            }
            self.show_query(window, cx);
            cx.emit(DesignEvent::FocusRoot);
        }
        cx.notify();
        true
    }

    /// Asks for `designs` to go to `folder`; `None` is Unfiled.
    pub(super) fn move_to(&mut self, designs: Vec<String>, folder: Option<String>, cx: &mut Context<Self>) {
        self.notices.clear();
        self.notices.sending(Move { designs: designs.clone(), folder: folder.clone() }, &self.designs);
        cx.emit(DesignEvent::Move { designs, folder });
        cx.notify();
    }

    pub(super) fn undo_move(&mut self, cx: &mut Context<Self>) {
        let first = self.notices.undo();
        self.send_back(first, cx);
        cx.notify();
    }

    fn send_back(&mut self, next: Option<Move>, cx: &mut Context<Self>) {
        if let Some(Move { designs, folder }) = next {
            cx.emit(DesignEvent::Move { designs, folder });
        }
    }

    pub(super) fn set_sort(&mut self, sort: Sort, cx: &mut Context<Self>) {
        self.refilter(|f| f.sort = sort, cx);
    }

    /// Picks the folder tile `scope`, or leaves it when it is the one in force.
    pub(super) fn pick_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        self.refilter(|f| f.scope = if f.scope == scope { Scope::All } else { scope }, cx);
    }

    pub(super) fn toggle_project(&mut self, id: &str, cx: &mut Context<Self>) {
        self.refilter(
            |f| {
                if !f.projects.remove(id) {
                    f.projects.insert(id.to_string());
                }
            },
            cx,
        );
    }

    pub(super) fn clear_projects(&mut self, cx: &mut Context<Self>) {
        self.refilter(|f| f.projects.clear(), cx);
    }

    pub(super) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refilter(|f| f.query.clear(), cx);
        self.show_query(window, cx);
        self.search.update(cx, |s, cx| s.focus(window, cx));
    }

    pub(super) fn open_filter(&mut self, cx: &mut Context<Self>) {
        self.menu = if self.menu == Some(Menu::Filter) { None } else { Some(Menu::Filter) };
        cx.notify();
    }

    pub(super) fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.search.update(cx, |s, cx| s.focus(window, cx));
    }

    pub(super) fn folder_name(&self, id: &str) -> Option<&str> {
        self.folders.iter().find(|f| f.id == id).map(|f| f.name.as_str())
    }

    fn named(&self, text: &str) -> Named {
        let renaming = match &self.dialog {
            Some(Dialog::Rename { id }) => Some(id.as_str()),
            _ => None,
        };
        library::named(text, &self.folders, renaming)
    }

    /// What is wrong with calling a folder `text`, as pocketd would say.
    pub(super) fn refusal(&self, text: &str) -> Option<&'static str> {
        match self.named(text) {
            Named::Refused(why) => Some(why),
            Named::Unchanged | Named::Ready(_) => None,
        }
    }

    pub(super) fn open_dialog(&mut self, dialog: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        let text = match &dialog {
            Dialog::Rename { id } => self.folder_name(id).unwrap_or_default().to_string(),
            _ => String::new(),
        };
        let asks_name = !matches!(dialog, Dialog::Delete { .. });
        self.menu = None;
        self.notices.clear();
        self.dialog = Some(dialog);
        self.name_problem = None;
        self.name.update(cx, |n, cx| {
            n.set_value(text, window, cx);
            if asks_name {
                n.focus(window, cx);
                n.select_all(window, cx);
            }
        });
        if !asks_name {
            window.focus(&self.dialog_focus.cancel, cx);
        }
        cx.notify();
    }

    /// Takes the dialog's name field as the answer, if it holds a name pocketd would take.
    pub(super) fn submit_dialog(&mut self, cx: &mut Context<Self>) {
        let named = self.named(&self.name.read(cx).value());
        match (self.dialog.clone(), named) {
            (Some(Dialog::Delete { id }), _) => cx.emit(DesignEvent::DeleteFolder(id)),
            (Some(_), Named::Refused(why)) => {
                self.name_problem = Some(why);
                return cx.notify();
            }
            (Some(Dialog::New { designs }), Named::Ready(name)) => cx.emit(DesignEvent::CreateFolder { name, designs }),
            (Some(Dialog::Rename { id }), Named::Ready(name)) => cx.emit(DesignEvent::RenameFolder { id, name }),
            (Some(_), Named::Unchanged) => {}
            (None, _) => return,
        }
        self.close_dialog(cx);
    }

    pub(super) fn close_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        cx.emit(DesignEvent::FocusRoot);
        cx.notify();
    }

    /// Something went wrong: `why` stays until the user does something else.
    pub(crate) fn said(&mut self, why: impl Into<String>, cx: &mut Context<Self>) {
        self.notices.failed(why.into());
        self.time_notice(cx);
    }

    /// pocketd did `pending`, which made the catalog `version`; the one here is at `have`. The selection is spent.
    fn done(&mut self, pending: &Pending, version: Option<i64>, have: i64, cx: &mut Context<Self>) {
        self.picks.clear();
        let folder = match pending {
            Pending::Move { folder_id: Some(id), .. } => self.folder_name(id).map(str::to_string),
            _ => None,
        };
        let next = self.notices.done(pending, folder.as_deref(), version, have);
        self.send_back(next, cx);
        self.time_notice(cx);
    }

    /// The catalog was read again, at `version`.
    fn listed(&mut self, version: i64, cx: &mut Context<Self>) {
        let next = self.notices.listed(version);
        self.send_back(next, cx);
    }

    fn time_notice(&mut self, cx: &mut Context<Self>) {
        self.notice_timer = self.notices.stays().map(|stays| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(stays).await;
                let _ = this.update(cx, |this, cx| {
                    this.notices.pass();
                    cx.notify();
                });
            })
        });
        cx.notify();
    }

    /// The members of `id`, hidden or not.
    pub(super) fn members_of(&self, id: &str) -> usize {
        library::delete_facts(&self.designs, id)
    }

    /// The tab slot of the open design `id`.
    pub(crate) fn editor_of(&self, id: &str) -> Option<pane::Slot> {
        self.slot_of(id).filter(|s| self.editors.contains_key(s))
    }

    /// Where design `id` lives, host and id, whether open or not.
    pub(crate) fn slot_of(&self, id: &str) -> Option<pane::Slot> {
        self.editors.keys().find(|(_, d)| d == id).cloned().or_else(|| self.record(id).map(|r| (pane::host_of(r), r.id.clone())))
    }

    pub(super) fn record(&self, id: &str) -> Option<&Record> {
        self.designs.iter().find(|d| d.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::library::Picks;
    use super::{Menu, Start};
    use agents::design::Folder;

    #[test]
    fn a_menu_goes_when_its_card_its_picks_or_its_folder_goes() {
        let folders = [Folder { id: "f".into(), name: "Summer".into(), created_at: 0 }];
        let (none, mut picks) = (Picks::default(), Picks::default());
        picks.toggle("a");
        assert!(Menu::Move("a".into()).hangs(&["a"], &none, &folders));
        assert!(!Menu::Move("a".into()).hangs(&["b"], &picks, &folders));
        assert!(Menu::MovePicked.hangs(&["a"], &picks, &folders));
        assert!(!Menu::MovePicked.hangs(&["a"], &none, &folders));
        assert!(Menu::Folder("f".into()).hangs(&[], &none, &folders));
        assert!(!Menu::Folder("f".into()).hangs(&["f"], &picks, &[]));
    }

    #[test]
    fn an_empty_library_asks_for_a_design_or_for_a_project_when_there_is_none() {
        let says = |projects| (Start::of(projects).label(), Start::of(projects).invitation());
        assert_eq!(says(1), ("New design", "Ask an agent for a page and it opens here, ready to edit."));
        assert_eq!(says(0), ("Add a project", "Designs live in a project. Add one to start."));
    }

    #[test]
    fn the_filter_and_sort_menus_stay_whatever_the_library_shows() {
        for menu in [Menu::Filter, Menu::Sort] {
            assert!(menu.hangs(&[], &Picks::default(), &[]));
        }
    }
}
