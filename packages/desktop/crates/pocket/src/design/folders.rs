use super::card::{MORE, MORE_ROOM, edge, is_cut, tip_for_cut, tipped};
use super::grid::head_control;
use super::library::{Grid, NARROW, Scope, Tile, dropped};
use super::menus::{Side, hung, moves};
use super::{Design, Dialog, DragDesigns, Menu};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;
use theme::*;

const TILE_H: f32 = 62.;
const TILE_GAP: f32 = 10.;
const END_PAD: f32 = 5.;
const GLYPH_GAP: f32 = 9.;
const GLYPH_W: f32 = 24.;
const COUNT_TEXT: f32 = 11.5;
/// Two rows of tiles; a long list of folders scrolls inside this rather than pushing the designs away.
const MAX_STRIP_H: f32 = 2. * TILE_H + TILE_GAP;
const DROP_RING: f32 = 2.;
const THUMB_W: f32 = 3.;
/// Between the thumb and the page's edge.
const THUMB_EDGE: f32 = 4.;
/// How long after the last wheel the thumb fades back.
const THUMB_REST: Duration = Duration::from_millis(800);

const TINTS: [u32; 4] = [0x53b79c, 0x4fa5e5, 0xe69b53, 0x9685f7];

/// The same whatever other folders there are.
fn tint(id: &str) -> u32 {
    let hash = id.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    TINTS[hash as usize % TINTS.len()]
}

/// A folder's colour: its tint, faint in the grey of secondary text, so a strip of them stays quieter than the designs.
fn shade(id: Option<&str>, dark: bool) -> u32 {
    const TINT: f32 = 0.2;
    let grey = TEXT_3.resolve(dark) >> 8;
    let tint = id.map_or(grey, tint);
    let mix = |shift: u32| {
        let of = |c: u32| (c >> shift & 0xff) as f32;
        ((of(tint) * TINT + of(grey) * (1. - TINT)).round() as u32) << shift
    };
    (mix(16) | mix(8) | mix(0)) << 8 | 0xff
}

/// How tall the strip's tiles are together, seen or not.
fn strip_height(tiles: usize, columns: usize) -> f32 {
    let rows = tiles.div_ceil(columns) as f32;
    rows * TILE_H + (rows - 1.).max(0.) * TILE_GAP
}

/// Where the strip's scroll thumb starts and how long it is, in `view` of `content` scrolled by `offset`; none when all of it shows.
fn thumb(view: f32, content: f32, offset: f32) -> Option<(f32, f32)> {
    const SHORTEST: f32 = 24.;
    let hidden = content - view;
    if hidden <= 0. {
        return None;
    }
    let length = (view * view / content).max(SHORTEST);
    Some(((view - length) * (-offset / hidden).clamp(0., 1.), length))
}

pub(super) fn folder_glyph(id: Option<&str>, width: f32) -> Div {
    let u = width / 27.;
    let fill = rgba(shade(id, is_dark()));
    let body = div().absolute().top(px(4. * u)).left_0().w_full().h(px(19. * u)).rounded(px(4. * u)).bg(fill);
    let tab = div().absolute().top_0().left_0().w(relative(0.46)).h(px(7. * u)).rounded_t(px(3. * u)).bg(fill);
    let fold = div().absolute().top(px(6. * u)).left_0().w_full().h(px(1.)).bg(hsla(0., 0., 0., 0.15));
    div().relative().flex_none().w(px(width)).h(px(23. * u)).child(tab).child(body).child(fold)
}

/// Fullest first: `fitting` takes the first with room.
fn count_lines(tile: &Tile) -> Vec<String> {
    let designs = if tile.designs == 1 { "1 design".to_string() } else { format!("{} designs", tile.designs) };
    let projects = match tile.projects {
        0 => return vec![designs],
        1 => "1 project".to_string(),
        n => format!("{n} projects"),
    };
    vec![format!("{designs} · {projects}"), format!("{designs} · {} proj.", tile.projects), designs]
}

fn fitting(mut lines: Vec<String>, fits: impl Fn(&str) -> bool) -> String {
    let at = lines.iter().position(|l| fits(l)).unwrap_or(lines.len() - 1);
    lines.swap_remove(at)
}

impl Design {
    pub(super) fn folder_strip(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let open = self.folders_open;
        let head = div()
            .h(px(28.))
            .when(open, |d| d.mb(px(10.)))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .id("design-folders-fold")
                    .h_full()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(5.))
                    .cursor_pointer()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(TEXT)
                    .child(icon(if open { "chevron-down" } else { "chevron-right" }, 12., TEXT_2))
                    .child("Folders")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.folders_open = !this.folders_open;
                        cx.notify();
                    })),
            )
            .child(div().flex_1())
            .children(self.notice_line(cx))
            .child(
                ui::icon_button_sized("design-new-folder", "folder-plus", 26., TEXT_2)
                    .tooltip(|window, cx| Tooltip::new("New folder").build(window, cx))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_dialog(Dialog::New { designs: Vec::new() }, window, cx))),
            );
        let g = self.dims();
        // Rows of the grid's own columns: wrapped to fit, the last tile falls to a new row when the widths round up.
        let row = |(r, row): (usize, &[Tile])| {
            let tiles: Vec<_> = row.iter().enumerate().map(|(i, t)| self.folder_tile(r * g.columns + i, t, g.cell, window, cx)).collect();
            div().flex().flex_none().gap(px(g.gap)).children(tiles)
        };
        let rows: Vec<_> = self.view.tiles.chunks(g.columns).enumerate().map(row).collect();
        div().flex_none().px(px(g.inset)).pt(px(if self.width <= NARROW { 14. } else { 18. })).child(head).when(open, |d| {
            d.child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("design-folder-tiles")
                            .track_scroll(&self.strip)
                            .on_scroll(cx.listener(Self::strip_scrolled))
                            .m(px(-DROP_RING))
                            .p(px(DROP_RING))
                            .max_h(px(MAX_STRIP_H + 2. * DROP_RING))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(TILE_GAP))
                            .children(rows),
                    )
                    .children(self.strip_thumb(&g)),
            )
        })
    }

    fn strip_thumb(&self, g: &Grid) -> Option<Stateful<Div>> {
        let (top, length) = thumb(MAX_STRIP_H, strip_height(self.view.tiles.len(), g.columns), self.strip.offset().y.as_f32())?;
        Some(
            div()
                .id("design-folder-thumb")
                .absolute()
                .top(px(top))
                .right(px(THUMB_EDGE - g.inset))
                .w(px(THUMB_W))
                .h(px(length))
                .rounded(px(THUMB_W / 2.))
                .bg(if self.strip_moves.is_some() { TEXT_3 } else { FILL_4 }),
        )
    }

    fn strip_scrolled(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !moves(e) {
            return;
        }
        self.scrolled(e, window, cx);
        self.strip_moves = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(THUMB_REST).await;
            let _ = this.update(cx, |this, cx| {
                this.strip_moves = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn notice_line(&self, cx: &mut Context<Self>) -> Option<Div> {
        let undo = self.notices.can_undo().then(|| {
            head_control("design-notice-undo", 6.)
                .flex_none()
                .text_color(TEXT)
                .hover(|s| s.bg(FILL_3))
                .child("Undo")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.undo_move(cx)))
        });
        let text = div().min_w_0().truncate().text_size(px(12.)).text_color(TEXT_3).child(self.notices.text()?.to_string());
        Some(div().min_w_0().flex().items_center().gap(px(4.)).child(text).children(undo))
    }

    fn folder_tile(&self, i: usize, tile: &Tile, width: f32, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let scope = tile.folder.clone().map_or(Scope::Unfiled, Scope::Folder);
        let active = self.filters.scope == scope;
        let drop_here = tile.folder.clone();
        let narrow = self.width <= NARROW;
        let (pad, gap) = if narrow { (8., 7.) } else { (10., GLYPH_GAP) };
        let menu = tile.folder.clone().map(Menu::Folder);
        let open = menu.is_some() && self.menu == menu;
        let more = menu.filter(|_| tile.manageable).map(|menu| {
            let button = ui::glyph_frame(("design-folder-more", i), MORE, MORE, 7.)
                .when(open, |d| d.bg(FILL_3))
                .child(icon("more", 14., TEXT_2))
                .when(!open, |d| d.tooltip(|window, cx| Tooltip::new("Folder actions").build(window, cx)));
            div()
                .relative()
                .flex_none()
                .ml(px(MORE_ROOM - MORE - gap))
                .child(self.menu_trigger(button, menu, cx))
                .children(open.then(|| hung(Side::Below, MORE, self.folder_menu(tile.folder.as_deref().unwrap_or_default(), cx))))
        });
        let lines = count_lines(tile);
        let whole = format!("{} · {}", tile.name, lines[0]);
        let room = width - 2. - pad - END_PAD - GLYPH_W - gap - if more.is_some() { MORE_ROOM } else { 0. };
        let fits = |line: &str| !is_cut(window, line, COUNT_TEXT, FontWeight::NORMAL, room);
        let cut = is_cut(window, &tile.name, 13., FontWeight::SEMIBOLD, room) || !fits(&lines[0]);
        let tip = tip_for_cut(whole, cut, open);
        let line = fitting(lines, fits);
        let action = Hsla::from(INDIGO);
        tipped(div().id(("design-folder", i)), tip)
            .w(px(width))
            .h(px(TILE_H))
            .pl(px(pad))
            .pr(px(END_PAD))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(gap))
            .rounded(px(10.))
            .cursor_pointer()
            .border_1()
            .border_color(if active { action } else { edge().into() })
            .bg(if active { action.opacity(0.13) } else { FILL_1.into() })
            .when(!active, |d| d.hover(|s| s.bg(FILL_2)))
            .child(folder_glyph(tile.folder.as_deref(), GLYPH_W))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().truncate().text_size(px(13.)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(tile.name.clone()))
                    .child(div().truncate().text_size(px(COUNT_TEXT)).line_height(px(16.)).text_color(TEXT_3).child(line)),
            )
            .children(more)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_scope(scope.clone(), cx)))
            .drag_over::<DragDesigns>(move |s, _, _, _| s.border_color(action).shadow(vec![ui::ring(action.opacity(0.27), DROP_RING)]))
            .on_drop(cx.listener(move |this, d: &DragDesigns, _, cx| {
                if let Some(ids) = dropped(&d.id, &this.picks, &this.view.visible_ids(), &this.designs, drop_here.as_deref()) {
                    this.move_to(ids, drop_here.clone(), cx);
                }
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_STRIP_H, TINTS, Tile, count_lines, fitting, shade, strip_height, thumb, tint};
    use std::collections::HashSet;

    #[test]
    fn a_folder_takes_its_colour_from_its_id_and_every_colour_is_given_out() {
        let id = |n: usize| format!("0194b3a0-0000-7000-8000-{n:012x}");
        assert_eq!(tint(&id(1)), 0x4fa5e5);
        let given: HashSet<u32> = (0..40).map(|n| tint(&id(n))).collect();
        assert_eq!(given, HashSet::from(TINTS));
    }

    #[test]
    fn a_folder_is_a_fifth_of_its_tint_in_the_grey_of_secondary_text_and_unfiled_is_that_grey() {
        let blue = "0194b3a0-0000-7000-8000-000000000001";
        assert_eq!(theme::TEXT_3.resolve(true), 0x9b9b9bff);
        assert_eq!(shade(None, true), 0x9b9b9bff);
        assert_eq!(shade(Some(blue), true), 0x8c9daaff);
        assert_eq!(shade(None, false), 0x65656dff);
    }

    #[test]
    fn two_rows_of_folders_show_whole_and_a_third_gets_a_thumb() {
        assert_eq!(strip_height(10, 5), MAX_STRIP_H);
        assert_eq!(thumb(MAX_STRIP_H, strip_height(10, 5), 0.), None);
        assert!(thumb(MAX_STRIP_H, strip_height(11, 5), 0.).is_some());
    }

    #[test]
    fn the_thumb_goes_from_end_to_end_with_the_tiles_and_never_gets_too_short_to_see() {
        assert_eq!(thumb(100., 200., 0.), Some((0., 50.)));
        assert_eq!(thumb(100., 200., -50.), Some((25., 50.)));
        assert_eq!(thumb(100., 200., -100.), Some((50., 50.)));
        assert_eq!(thumb(100., 200., -130.), Some((50., 50.)), "past the end");
        assert_eq!(thumb(100., 200., 9.), Some((0., 50.)), "before the start");
        assert_eq!(thumb(100., 2000., -1900.), Some((76., 24.)));
    }

    fn line(designs: usize, projects: usize, room: usize) -> String {
        let tile = Tile { folder: None, name: "Unfiled".into(), designs, projects, manageable: false };
        fitting(count_lines(&tile), |s| s.chars().count() <= room)
    }

    #[test]
    fn a_tile_says_the_most_about_its_projects_that_it_has_room_for() {
        let full = "52 designs · 3 projects".chars().count();
        let short = "52 designs · 3 proj.".chars().count();
        assert_eq!(line(52, 3, full), "52 designs · 3 projects");
        assert_eq!(line(52, 3, full - 1), "52 designs · 3 proj.");
        assert_eq!(line(52, 3, short - 1), "52 designs");
        assert_eq!(line(52, 3, 0), "52 designs");
    }

    #[test]
    fn a_tile_counts_one_in_the_singular_and_leaves_out_projects_it_has_none_of() {
        assert_eq!(line(1, 1, 99), "1 design · 1 project");
        assert_eq!(line(1, 0, 99), "1 design");
        assert_eq!(line(0, 0, 99), "0 designs");
    }
}
