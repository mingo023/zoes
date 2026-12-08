use super::fold;
use super::reorder::{DragRow, List};
use super::row_menu::{MenuEvent, MenuFrame, context_menu, menu_button, open_on_right_click};
use super::sections::{Section, emoji_mark, head_button, section_head};
use super::{Kind, Sidebar, done_name, row_name, with_sub};
use crate::desktop::chrome::HEADER;
use crate::desktop::chrome::{Column, RowMenu, id, seam_grip};
use crate::spaces::{Heading, SLIDE_MS};
use crate::star::Star;
use crate::updates::{Update, release_url};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::{Duration, Instant};
use theme::*;
use workspace::tree::Axis;

#[derive(PartialEq)]
pub(crate) struct ProjectFrame {
    pub(crate) ix: usize,
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) mark: ui::Mark,
    pub(crate) git: bool,
    pub(crate) setting_up: bool,
    pub(crate) offline: bool,
    pub(crate) lit: bool,
    pub(crate) flashed: bool,
    pub(crate) section: Section,
    pub(crate) manual: bool,
    pub(crate) rows: Vec<TreeFrame>,
}

/// What takes a worktree row's icon: its creation failed, or it is still setting up.
#[derive(PartialEq)]
pub(crate) enum RowMark {
    Failed,
    Setting,
}

#[derive(PartialEq)]
pub(crate) struct TreeFrame {
    pub(crate) project: String,
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) kind: Kind,
    pub(crate) ix: usize,
    pub(crate) sub: Option<String>,
    pub(crate) selected: bool,
    pub(crate) state: Option<ui::State>,
    pub(crate) mark: Option<RowMark>,
    pub(crate) diff: Option<(usize, usize)>,
    pub(crate) was: Option<(String, Instant)>,
    pub(crate) lit: bool,
    pub(crate) renames: bool,
    pub(crate) menus: bool,
}

pub(crate) enum PinnedItem {
    Project(ProjectFrame),
    Tree { key: String, row: Option<Box<TreeFrame>> },
}

impl PartialEq for PinnedItem {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Project(a), Self::Project(b)) => a == b,
            (Self::Tree { key: a, row: x }, Self::Tree { key: b, row: y }) => a == b && x == y,
            _ => false,
        }
    }
}

#[derive(PartialEq)]
pub(crate) struct PinnedFrame {
    pub(crate) open: bool,
    pub(crate) items: Vec<PinnedItem>,
}

#[derive(PartialEq)]
pub(crate) enum GroupBody {
    Hidden,
    Hint,
    Blocks(Vec<ProjectFrame>),
}

#[derive(PartialEq)]
pub(crate) struct GroupFrame {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) icon: Option<String>,
    pub(crate) open: bool,
    pub(crate) body: GroupBody,
}

#[derive(PartialEq)]
pub(crate) enum Tail {
    None,
    NoMatch(String),
    Other { blocks: Vec<ProjectFrame>, headed: bool },
}

#[derive(PartialEq)]
pub(crate) struct SectionsFrame {
    pub(crate) pinned_open: bool,
    pub(crate) pinned: Option<PinnedFrame>,
    pub(crate) groups: Vec<GroupFrame>,
    pub(crate) tail: Tail,
}

#[derive(PartialEq)]
pub(crate) enum Body {
    Empty(Option<String>),
    Sections(SectionsFrame),
}

#[derive(PartialEq)]
pub(crate) enum ScratchRow {
    Loose { path: String, title: String, selected: bool, state: Option<ui::State>, was: Option<(String, Instant)> },
    Folder { ix: usize, path: String, name: String, selected: bool, state: Option<ui::State>, was: Option<(String, Instant)>, renames: bool },
}

#[derive(PartialEq)]
pub(crate) struct ScratchFrame {
    pub(crate) count: usize,
    pub(crate) rows: Vec<ScratchRow>,
}

#[derive(PartialEq)]
pub(crate) struct Tools {
    pub(crate) search_keys: String,
}

#[derive(PartialEq)]
pub(crate) struct AsideFrame {
    pub(crate) width: f32,
    pub(crate) seam: bool,
    /// The space's theme washes the window; the aside is clear over it.
    pub(crate) washed: bool,
    /// Search, over the lists.
    pub(crate) tools: Option<Tools>,
    pub(crate) reduce_motion: bool,
    pub(crate) scratch: Option<ScratchFrame>,
    /// The space's machine can't be reached: its rows show but don't act.
    pub(crate) locked: bool,
    pub(crate) body: Body,
    pub(crate) slide: Option<(u64, Heading)>,
    pub(crate) unwashing: Option<u64>,
    pub(crate) update: Update,
    pub(crate) star: Option<Entity<Star>>,
    pub(crate) menu: Option<MenuFrame>,
}

pub(crate) enum SidebarEvent {
    Palette,
    SelectTree { project: String, tree: Option<String>, progress: bool },
    OpenChanges,
    Rename(String),
    Renamed { tree: String, title: String },
    GroupRenamed { group: u32, name: String },
    DropTree { project: String, from: String, to: String },
    DropProject { path: String, onto: String, section: Section },
    DropInto { path: String, section: Section },
    TogglePins,
    ToggleGroup { id: u32, clicks: usize },
    NewScratch,
    DropScratch { from: String, to: String },
    Menu(MenuEvent),
    Swipe(ScrollEvent),
    RestartToUpdate,
    DismissWhatsNew,
    OpenFolder,
    CloneProject,
    Drag(Column, f32),
    ResetWidth(Column),
}

impl EventEmitter<SidebarEvent> for Sidebar {}

/// Past this the section scrolls, so a long list can't squeeze Projects out.
const MAX_ROWS: f32 = 8.5;

impl Sidebar {
    pub(crate) fn set_frame(&mut self, frame: AsideFrame, cx: &mut Context<Self>) {
        if self.frame.as_ref() != Some(&frame) {
            self.frame = Some(frame);
            crate::region::notify_after_draw(cx);
        }
    }

    fn send(&mut self, ev: MenuEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(SidebarEvent::Menu(ev));
    }

    fn name(&self, f: &TreeFrame, rf: &AsideFrame) -> AnyElement {
        match self.rename.as_ref().filter(|r| r.tree == f.key) {
            Some(r) => Input::new(&r.input).appearance(false).p_0().text_size(px(13.)).into_any_element(),
            None => done_name(row_name(f.was.as_ref(), &f.key, f.label.clone(), f.state, f.selected, rf.reduce_motion), f.state),
        }
    }

    /// `f`'s row; `at` its place among its project's rows, where it can be dragged to another, except while renamed so its field's text stays selectable.
    fn tree_row(&self, f: &TreeFrame, at: Option<usize>, rf: &AsideFrame, cx: &mut Context<Self>) -> AnyElement {
        let worktree = f.kind == Kind::Worktree;
        let menu = if worktree {
            RowMenu::Tree { project: f.project.clone(), tree: f.key.clone() }
        } else {
            RowMenu::Local { project: f.project.clone(), local: f.key.clone() }
        };
        let key = f.key.as_str();
        let mark = match f.mark {
            Some(RowMark::Failed) => ui::indicator(id(format!("aside-failed:{key}")), Some(ui::State::Failed)),
            Some(RowMark::Setting) => Some(dot_spinner(id(format!("aside-setup:{key}")), 11., TEXT_4).into_any_element()),
            None => None,
        };
        let label = with_sub(self.name(f, rf), f.sub.clone(), self.renaming(key));
        let diff = f.diff.filter(|_| worktree).map(|(added, removed)| {
            ui::meta_diff(added, removed, 11.5)
                .id(id(format!("aside-diff:{key}")))
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SidebarEvent::OpenChanges)))
        });
        let glyph = if hosts::split(&f.project).0.is_some() && !worktree {
            "globe"
        } else if worktree && !f.selected {
            "branch"
        } else {
            "dotgrid"
        };
        let (target, path, renames, kind) = (f.project.clone(), f.key.clone(), f.renames, f.kind);
        let row = ui::worktree_row(id(format!("aside-tree:{key}")), glyph, label, f.selected, mark)
            .children(diff)
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                // The rename input sits inside the row; its clicks must not restart or leave it.
                if this.renaming(&path) {
                    return;
                }
                if ev.click_count() > 1 && renames {
                    return cx.emit(SidebarEvent::Rename(path.clone()));
                }
                let tree = (kind != Kind::Own).then(|| path.clone());
                cx.emit(SidebarEvent::SelectTree { project: target.clone(), tree, progress: kind == Kind::Worktree });
            }))
            .when(f.sub.is_some(), |row| row.pl(px(8.)))
            .when(f.lit, |row| row.bg(FILL_3))
            .children(context_menu(&menu, rf.menu.as_ref(), Self::send, cx))
            .when(f.menus, |row| row.on_mouse_down(MouseButton::Right, open_on_right_click(menu, Self::send, cx)));
        match at.filter(|_| f.sub.is_none() && !self.renaming(key)) {
            Some(ix) => self.holds(row, List::Trees(f.project.clone()), ix, f.key.clone(), true, cx).into_any_element(),
            None => row.into_any_element(),
        }
    }

    /// `p`'s block, item `at` of its section's. The last block in a box drops its rows' bottom pad, so the box's own padding is all that sits under them.
    fn project_block(&self, p: &ProjectFrame, at: usize, ends_box: bool, rf: &AsideFrame, cx: &mut Context<Self>) -> (AnyElement, f32) {
        let (i, path) = (p.ix, p.path.as_str());
        let menu = RowMenu::Project(path.to_string());
        let setup = p.setting_up.then(|| ui::busy(id(format!("aside-setup:{path}")), "Setting up…"));
        let target = path.to_string();
        let row = ui::repo_row(("aside-repo", i), &p.name, &p.mark)
            .children(setup)
            .when(p.offline && !rf.locked, |row| row.opacity(0.5))
            .when(p.lit, |row| row.bg(FILL_3))
            .when(p.flashed, |row| row.bg(ACCENT_BG))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(SidebarEvent::SelectTree { project: target.clone(), tree: None, progress: false })))
            .children(context_menu(&menu, rf.menu.as_ref(), Self::send, cx))
            .on_mouse_down(MouseButton::Right, open_on_right_click(menu, Self::send, cx));
        let (section, manual) = (p.section, p.manual);
        let row = self.holds(row, List::Projects(section), at, path.to_string(), manual && section != Section::Pinned, cx);
        let trees = List::Trees(path.to_string());
        let out: Vec<AnyElement> =
            p.rows.iter().enumerate().map(|(ix, r)| self.placed(self.tree_row(r, Some(ix), rf, cx), &trees, ix, rf.washed, cx)).collect();
        let bottom = if ends_box { 0. } else { 6. };
        // The rows are fixed-height, so the height is known without measuring: top pad, rows, gaps between them, bottom pad.
        let height = if out.is_empty() { 0. } else { 1. + fold::stacked(vec![ui::SIDEBAR_ROW_H; out.len()], 1.) + bottom };
        let rows = self.tracks(trees, div().id("rows")).flex().flex_col().gap(px(1.)).when(!out.is_empty(), |d| d.pt(px(1.)).pb(px(bottom))).children(out);
        let to = path.to_string();
        let block = div().flex().flex_col().child(row).child(rows).on_drop(cx.listener(move |_, d: &DragRow, _, cx| {
            if moves_into(d, section) {
                cx.emit(SidebarEvent::DropProject { path: d.key.clone(), onto: to.clone(), section });
            }
        }));
        (self.placed(block.into_any_element(), &List::Projects(section), at, rf.washed, cx), ui::REPO_ROW_TOP + ui::SIDEBAR_ROW_H + height)
    }

    /// Takes a project from another section dropped anywhere on `el` into `to`.
    fn drops_into<E: InteractiveElement + StatefulInteractiveElement>(el: E, to: Section, cx: &mut Context<Self>) -> E {
        el.drag_over::<DragRow>(move |s, d, _, _| if moves_into(d, to) { s.bg(FILL_2) } else { s }).on_drop(cx.listener(move |_, d: &DragRow, _, cx| {
            if moves_into(d, to) {
                cx.emit(SidebarEvent::DropInto { path: d.key.clone(), section: to });
            }
        }))
    }

    /// A section's rows under its head, springing to their height as it opens and shuts; `group_box`'s gap moves inside, so a shut section keeps its height.
    fn section_body(&self, id: impl Into<ElementId>, open: bool, rows: Vec<(AnyElement, f32)>, section: Section) -> impl IntoElement {
        let height = if rows.is_empty() { 0. } else { 2. + fold::stacked(rows.iter().map(|r| r.1), 2.) };
        let body = self.tracks(List::Projects(section), div().id("rows"));
        let body = body.flex().flex_col().gap(px(2.)).when(!rows.is_empty(), |d| d.pt(px(2.))).children(rows.into_iter().map(|r| r.0));
        fold::springing(id, open, height, div().child(body))
    }

    fn sections(&self, s: &SectionsFrame, rf: &AsideFrame, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if let Some(pinned) = &s.pinned {
            let open = pinned.open;
            let last = pinned.items.iter().rposition(|item| !matches!(item, PinnedItem::Tree { row: None, .. }));
            let head = ui::section_head("aside-pinned", icon("pin", 14., TEXT), "Pinned", open, None, false)
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SidebarEvent::TogglePins)));
            let rows: Vec<(AnyElement, f32)> = pinned
                .items
                .iter()
                .enumerate()
                .map(|(at, item)| match item {
                    PinnedItem::Project(b) => self.project_block(b, at, Some(at) == last, rf, cx),
                    PinnedItem::Tree { key, row } => {
                        let row = row.as_ref().map(|r| self.tree_row(r, None, rf, cx));
                        let open = row.is_some();
                        let height = if open { ui::SIDEBAR_ROW_H } else { 0. };
                        (fold::springing(id(format!("aside-pin-fold:{key}")), open, ui::SIDEBAR_ROW_H, div().children(row)).into_any_element(), height)
                    }
                })
                .collect();
            let body = self.section_body("aside-pinned-fold", open, rows, Section::Pinned);
            out.push(Self::drops_into(ui::group_box().id("aside-pinned-box").gap_0().child(head).child(body), Section::Pinned, cx).into_any_element());
        }
        for g in &s.groups {
            let (gid, open) = (g.id, g.open);
            let name = match self.organize.rename.as_ref().filter(|r| r.group == gid) {
                Some(r) => Input::new(&r.input).appearance(false).p_0().text_size(px(14.)).into_any_element(),
                None => g.name.clone().into_any_element(),
            };
            let menu = RowMenu::Group(gid);
            let more = menu_button(&format!("group:{gid}"), menu.clone(), rf.menu.as_ref(), false, Self::send, cx);
            let head = ui::section_head(
                ("aside-group", gid as usize),
                div().children(g.icon.clone().map(emoji_mark)),
                name,
                open,
                Some(more),
                rf.menu.as_ref().is_some_and(|m| m.menu == menu),
            )
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                if this.organize.rename.as_ref().is_some_and(|r| r.group == gid) {
                    return;
                }
                cx.emit(SidebarEvent::ToggleGroup { id: gid, clicks: ev.click_count() });
            }))
            .on_mouse_down(MouseButton::Right, open_on_right_click(menu, Self::send, cx));
            let rows: Vec<(AnyElement, f32)> = match &g.body {
                GroupBody::Hidden => vec![],
                GroupBody::Hint => vec![(
                    div()
                        .h(px(ui::SIDEBAR_ROW_H))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .text_size(px(12.5))
                        .text_color(TEXT_4)
                        .child("Drag projects here")
                        .into_any_element(),
                    ui::SIDEBAR_ROW_H,
                )],
                GroupBody::Blocks(blocks) => blocks.iter().enumerate().map(|(at, b)| self.project_block(b, at, at + 1 == blocks.len(), rf, cx)).collect(),
            };
            let body = self.section_body(("aside-group-fold", gid as usize), open, rows, Section::Group(gid));
            out.push(
                Self::drops_into(ui::group_box().id(("aside-group-box", gid as usize)).gap_0().child(head).child(body), Section::Group(gid), cx)
                    .into_any_element(),
            );
        }
        let blocks = match &s.tail {
            Tail::None => return out,
            Tail::NoMatch(text) => {
                out.push(
                    div()
                        .px(px(10.))
                        .py(px(12.))
                        .text_size(px(12.5))
                        .text_color(TEXT_3)
                        .child(format!("No projects or worktrees match “{text}”."))
                        .into_any_element(),
                );
                return out;
            }
            Tail::Other { blocks, headed } => (blocks, *headed),
        };
        let (blocks, headed) = blocks;
        let rows: Vec<AnyElement> = blocks.iter().enumerate().map(|(at, b)| self.project_block(b, at, false, rf, cx).0).collect();
        let other = div().id("aside-other").flex().flex_col().gap(px(1.)).when(headed && (!rows.is_empty() || cx.has_active_drag()), |d| {
            d.child(
                div()
                    .h(px(28.))
                    .px(px(10.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(TEXT_3)
                    .child("Other")
                    .child(ui::group_count(rows.len())),
            )
        });
        let rows = (!rows.is_empty()).then(|| self.tracks(List::Projects(Section::Other), div().id("rows")).flex().flex_col().gap(px(1.)).children(rows));
        out.push(Self::drops_into(other.children(rows), Section::Other, cx).into_any_element());
        out
    }

    fn scratch_section(&self, s: &ScratchFrame, rf: &AsideFrame, cx: &mut Context<Self>) -> Div {
        let new = if rf.locked {
            lock().into_any_element()
        } else {
            head_button("aside-scratch-new", "New thread")
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SidebarEvent::NewScratch)))
                .into_any_element()
        };
        let head = section_head().child("THREADS").child(new);
        let height = fold::stacked((0..s.count).map(|_| ui::SIDEBAR_ROW_H), 1.).min(ui::SIDEBAR_ROW_H * MAX_ROWS);
        let (mut folders, mut loose) = (Vec::new(), Vec::new());
        for r in &s.rows {
            match r {
                ScratchRow::Loose { path, title, selected, state, was } => loose.push(self.loose_row(path, title, *selected, *state, was.as_ref(), rf, cx)),
                ScratchRow::Folder { ix, path, name, selected, state, was, renames } => {
                    let row = self.scratch_row(*ix, path, name, *selected, *state, was.as_ref(), *renames, rf, cx);
                    folders.push(self.placed(row, &List::Threads, *ix, rf.washed, cx));
                }
            }
        }
        // Folders come before loose threads, and only folders move.
        let folders = (!folders.is_empty()).then(|| self.tracks(List::Threads, div().id("folders")).flex().flex_col().gap(px(1.)).children(folders));
        let list = div()
            .id("aside-scratch-rows")
            .track_scroll(&self.reorder.threads)
            .max_h(px(height))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(1.))
            .children(folders)
            .children(loose);
        let list = if rf.locked { inert(list) } else { div().child(list) };
        div().flex().flex_col().flex_none().child(head).child(list)
    }

    #[expect(clippy::too_many_arguments, reason = "a view helper takes each part it draws")]
    fn loose_row(
        &self,
        path: &str,
        title: &str,
        selected: bool,
        state: Option<ui::State>,
        was: Option<&(String, Instant)>,
        rf: &AsideFrame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = done_name(row_name(was, path, title.to_string(), state, selected, rf.reduce_motion), state);
        let key = path.to_string();
        thread_row(id(format!("aside-tree:{path}")), label, selected)
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(SidebarEvent::SelectTree { project: key.clone(), tree: None, progress: false })))
            .into_any_element()
    }

    #[expect(clippy::too_many_arguments, reason = "a view helper takes each part it draws")]
    fn scratch_row(
        &self,
        ix: usize,
        path: &str,
        name: &str,
        selected: bool,
        state: Option<ui::State>,
        was: Option<&(String, Instant)>,
        renames: bool,
        rf: &AsideFrame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = match self.rename.as_ref().filter(|r| r.tree == path) {
            Some(r) => Input::new(&r.input).appearance(false).p_0().text_size(px(13.)).into_any_element(),
            None => done_name(row_name(was, path, name.to_string(), state, selected, rf.reduce_motion), state),
        };
        let menu = RowMenu::Scratch(path.to_string());
        let key = path.to_string();
        let row = thread_row(id(format!("aside-tree:{path}")), label, selected)
            .children(context_menu(&menu, rf.menu.as_ref(), Self::send, cx))
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                // The rename input sits inside the row; its clicks must not restart or leave it.
                if this.renaming(&key) {
                    return;
                }
                if ev.click_count() > 1 && renames {
                    return cx.emit(SidebarEvent::Rename(key.clone()));
                }
                cx.emit(SidebarEvent::SelectTree { project: key.clone(), tree: None, progress: false });
            }))
            .on_mouse_down(MouseButton::Right, open_on_right_click(menu, Self::send, cx));
        self.holds(row, List::Threads, ix, path.to_string(), true, cx).into_any_element()
    }

    fn empty_space(&self, name: &str, cx: &mut Context<Self>) -> AnyElement {
        let open = ui::button("space-empty-open", ui::Variant::Secondary, None, "Open folder\u{2026}")
            .h(px(26.))
            .text_size(px(12.5))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SidebarEvent::OpenFolder)));
        let clone = ui::button("space-empty-clone", ui::Variant::Secondary, None, "Clone\u{2026}")
            .h(px(26.))
            .text_size(px(12.5))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SidebarEvent::CloneProject)));
        div()
            .mx(px(8.))
            .my(px(20.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .text_center()
            .text_size(px(12.5))
            .text_color(TEXT_3)
            .child(icon("folder", 22., TEXT_4))
            .child(div().font_weight(FontWeight::MEDIUM).text_color(TEXT).child(format!("No projects on {name} yet")))
            .child("Open a folder that's already there, or clone a repository onto it.")
            .child(div().flex().gap(px(6.)).child(open).child(clone))
            .into_any_element()
    }

    fn update_card(&self, update: &Update, cx: &mut Context<Self>) -> Option<AnyElement> {
        match update {
            Update::Idle => None,
            Update::Ready { version } => Some(
                ui::button("aside-restart-update", ui::Variant::Accent, Some("reload"), format!("Restart to update · v{version}"))
                    .mt(px(8.))
                    .mx(px(2.))
                    .h(px(34.))
                    .rounded(px(17.))
                    .justify_center()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SidebarEvent::RestartToUpdate)))
                    .into_any_element(),
            ),
            Update::WhatsNew { version } => {
                let url = release_url(version);
                let dismiss = div()
                    .id("aside-whats-new-dismiss")
                    .size(px(20.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .hover(|s| s.bg(FILL_3))
                    .child(icon("x", 12., TEXT_3))
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        cx.emit(SidebarEvent::DismissWhatsNew);
                    }));
                Some(
                    div()
                        .id("aside-whats-new")
                        .mt(px(8.))
                        .mx(px(2.))
                        .py(px(8.))
                        .pl(px(10.))
                        .pr(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .rounded(px(12.))
                        .bg(SIDE_NOTICE)
                        .shadow(vec![ui::ring(FILL_3, 0.5)])
                        .text_size(px(12.))
                        .text_color(TEXT)
                        .cursor_pointer()
                        .child(icon("sparkle", 12., TEXT_2))
                        .child(div().flex_1().min_w_0().truncate().child(format!("What's new in {version}")))
                        .child(dismiss)
                        .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.open_url(&url))
                        .into_any_element(),
                )
            }
        }
    }

    fn resizable(&self, d: Div, seam: bool, cx: &mut Context<Self>) -> Div {
        if !seam {
            return d;
        }
        let col = Column::Projects;
        let handle = seam_grip(("resize-column", col as usize), Axis::Row, move |_: &mut Self, cx| cx.emit(SidebarEvent::ResetWidth(col)), cx)
            .right(px(-crate::desktop::chrome::SEAM / 2.))
            .on_drag(col, |_, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| EmptyView)
            });
        // Deferred so the handle straddles the edge: `column()` clips its children.
        d.relative().child(deferred(handle)).on_drag_move(cx.listener(move |_, e: &DragMoveEvent<Column>, _, cx| {
            if *e.drag(cx) == col {
                cx.emit(SidebarEvent::Drag(col, f32::from(e.event.position.x - e.bounds.left())));
            }
        }))
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.slide_rows(window, cx);
        let root = div().size_full().flex().flex_col();
        let Some(f) = self.frame.as_ref() else { return root };
        let reduce_transparency = cx.try_global::<crate::desktop::ReduceTransparency>().is_some_and(|r| r.0);
        let search = f.tools.as_ref().map(|t| {
            ui::trigger_field("aside-search", "search", "Search all machines", &t.search_keys)
                .when(f.washed, |d| crate::spaces::wash::field_glass(d, reduce_transparency))
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(SidebarEvent::Palette)))
        });
        let sections = match &f.body {
            Body::Empty(name) => name.iter().map(|n| self.empty_space(n, cx)).collect(),
            Body::Sections(s) => self.sections(s, f, cx),
        };
        let list = div().flex().flex_col().gap(px(1.)).children(sections);
        let list = if f.locked { inert(list) } else { list };
        let locked = f.locked;
        let list = match f.slide {
            Some((n, heading)) => list
                .with_animation(
                    ("aside-space-slide", n as usize),
                    Animation::new(Duration::from_millis(SLIDE_MS)).with_easing(ease_out_quint()),
                    move |d, t| {
                        let off = 24. * heading.sign() * (1. - t);
                        d.opacity(t * if locked { LOCKED } else { 1. }).ml(px(off)).mr(px(-off))
                    },
                )
                .into_any_element(),
            None => list.into_any_element(),
        };
        let body = div().id("aside-repos").track_scroll(&self.reorder.projects).flex_1().min_h_0().overflow_y_scroll().flex().flex_col().child(list);
        let scratch = f.scratch.as_ref().map(|s| self.scratch_section(s, f, cx));
        let aside = ui::side(div())
            .map(|d| if f.washed || f.unwashing.is_some() { d.bg(transparent_black()) } else { d.bg(nav_fill()) })
            .relative()
            .children(f.unwashing.map(|n| {
                div().absolute().inset_0().bg(nav_fill()).with_animation(("aside-unwash", n as usize), crate::spaces::wash::wash_fade(), |d, t| d.opacity(t))
            }))
            .w(px(f.width))
            .flex_none()
            .h_full()
            // Under the title strip, which the lead column draws over the rail and the sidebar.
            .pt(px(HEADER + 2.))
            .pr(px(10.))
            .pb(px(10.))
            .pl(px(6.))
            .flex()
            .flex_col()
            .children(search)
            .children(scratch)
            .child(self.header.clone())
            .child(body)
            .child(self.agent_cli.clone())
            .children(self.update_card(&f.update, cx).or_else(|| f.star.clone().map(|s| s.into_any_element())))
            .on_scroll(cx.listener(|_, e: &ScrollEvent, _, cx| cx.emit(SidebarEvent::Swipe(e.clone()))))
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<DragRow>, _, cx| this.move_row(e, cx)))
            .capture_any_mouse_up(cx.listener(|this, e: &MouseUpEvent, _, cx| {
                if e.button == MouseButton::Left {
                    this.release_row(cx);
                }
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.release_row(cx)));
        root.child(self.resizable(aside, f.seam, cx))
    }
}

/// A thread's row: its title alone.
fn thread_row(id: ElementId, label: AnyElement, selected: bool) -> Stateful<Div> {
    ui::sidebar_row(id, selected)
        .text_color(if selected { TEXT } else { TEXT_BODY })
        .when(selected, |d| d.font_weight(FontWeight::MEDIUM))
        .child(div().flex_1().min_w_0().truncate().child(label))
}

/// `d` carries a project from another section than `to`.
fn moves_into(d: &DragRow, to: Section) -> bool {
    matches!(d.list, List::Projects(from) if from != to)
}

const LOCKED: f32 = 0.4;

/// A section head's lock: the space's machine can't be reached, so its buttons are gone.
pub(crate) fn lock() -> Div {
    div().size(px(22.)).flex().flex_none().items_center().justify_center().child(icon("lock", 13., TEXT_4))
}

/// `list` dimmed under a cover that takes its presses but lets it scroll, as a locked space's rows show but don't act.
fn inert(list: impl IntoElement) -> Div {
    div().relative().opacity(LOCKED).child(list).child(div().absolute().inset_0().block_mouse_except_scroll())
}
