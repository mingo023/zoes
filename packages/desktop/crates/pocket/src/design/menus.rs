use super::card::{is_cut, tick, tip_for_cut, tipped, width};
use super::folders::folder_glyph;
use super::library::{self, Sort};
use super::{Design, Dialog, Menu};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

const MENU_W: f32 = 240.;
/// Between a menu and what opens it, as `ui::dropdown` leaves under the sidebar's organize button.
pub(super) const MENU_GAP: f32 = 4.;

/// Each list ends in half a row, which says it scrolls. The Move menu still fits on one side of its button in the smallest window.
const FILTER_MAX_H: f32 = 8.5 * ui::MENU_ROW_H;
const MOVE_MAX_H: f32 = 6.5 * ui::MENU_ROW_H;

/// Opaque, unlike the app's other menus: these open over the designs' own colours.
const PLATE: Token = POPOVER;
const DELETE: Token = FAILED_TEXT;
const DELETE_HOVER: Token = FAILED_BG;
/// The edge of a project's box while it is unchecked.
const BOX_EDGE: Token = TEXT_3;

#[derive(Clone, Copy)]
pub(super) enum Side {
    Above,
    Below,
}

/// Fingers resting on the trackpad send a scroll that moves nothing.
pub(super) fn moves(e: &ScrollEvent) -> bool {
    e.delta.pixel_delta(px(1.)) != Point::default()
}

/// The parent must be `relative`.
pub(super) fn hung(side: Side, height: f32, menu: impl IntoElement) -> Div {
    let (corner, anchor, gap) = match side {
        Side::Above => (Anchor::TopRight, Anchor::BottomRight, -MENU_GAP),
        Side::Below => (Anchor::BottomRight, Anchor::TopRight, MENU_GAP),
    };
    let button = Bounds::new(Point::default(), size(px(0.), px(height)));
    let menu = anchored()
        .position_mode(AnchoredPositionMode::Local)
        .attach(button, corner)
        .anchor(anchor)
        .offset(point(px(0.), px(gap)))
        .snap_to_window_with_margin(px(8.))
        .child(menu);
    div().absolute().top_0().right_0().child(deferred(menu).with_priority(1))
}

fn pop(id: &'static str) -> Stateful<Div> {
    ui::pop(div().id(id)).backdrop_blur(px(0.)).bg(PLATE).w(px(MENU_W)).p(px(5.)).flex().flex_col().font_weight(FontWeight::NORMAL).occlude()
}

/// `menu` coming in as the app's others do.
fn entering(id: &'static str, menu: Stateful<Div>, cx: &App) -> AnyElement {
    ui::menu_pop_in(id, menu, cx.reduce_motion()).into_any_element()
}

/// A row as `ui::menu_row` makes one, for what that has no slot for.
fn row(id: impl Into<ElementId>, hover: Token) -> Stateful<Div> {
    let base = div().id(id).flex().flex_none().items_center().rounded(px(8.)).text_color(TEXT).cursor_pointer().hover(move |s| s.bg(hover));
    ui::scale_menu_row(base, 1.)
}

/// The room a menu's row has for its words, beside parts `taken` wide.
fn row_room(taken: f32) -> f32 {
    MENU_W - 2. * (5. + 10.) - taken
}

/// The project picker in a view of its own: it hangs in the title bar, which the whole window draws, and its entrance would draw that at every step.
pub(super) struct FilterMenu(pub(super) WeakEntity<Design>);

impl Render for FilterMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menu = self.0.update(cx, |d, cx| d.filter_menu(window, cx)).ok();
        div().children(menu.map(|menu| entering("design-filter-menu-in", menu, cx)))
    }
}

fn menu_head(label: impl Into<SharedString>) -> Div {
    div().h(px(26.)).px(px(10.)).flex().flex_none().items_center().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT_3).child(label.into())
}

impl Design {
    /// Every project a design belongs to, by name: the registry's, and any a design still names.
    fn project_choices(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self.names.iter().map(|(id, name)| (id.clone(), name.clone())).collect();
        out.sort_by_cached_key(|(id, name)| (name.to_lowercase(), id.clone()));
        out
    }

    /// The project picker: checked rows that stay open for the next pick, and Clear.
    fn filter_menu(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let rows: Vec<_> = self
            .project_choices()
            .into_iter()
            .enumerate()
            .map(|(i, (id, name))| {
                let on = self.filters.projects.contains(&id);
                let count = self.counts.get(&id).filter(|n| **n > 0).map(ToString::to_string);
                let counted = count.as_deref().map_or(0., |n| 10. + width(window, n, 11.5, FontWeight::NORMAL));
                let cut = is_cut(window, &name, 13.5, FontWeight::NORMAL, row_room(10. + 13. + counted));
                let tip = tip_for_cut(name.clone(), cut, false);
                tipped(row(("design-filter-project", i), FILL_2), tip)
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .children(count.map(|n| div().flex_none().text_size(px(11.5)).text_color(TEXT_3).child(n)))
                    .child(tick(on, 13.).when(!on, |d| d.border_1().border_color(BOX_EDGE)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_project(&id, cx)))
            })
            .collect();
        let head = menu_head("Project").justify_between().child(
            div()
                .id("design-filter-clear")
                .h_full()
                .px(px(10.))
                .mr(px(-10.))
                .flex()
                .items_center()
                .cursor_pointer()
                .font_weight(FontWeight::NORMAL)
                .hover(|s| s.text_color(TEXT))
                .child("Clear")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.clear_projects(cx))),
        );
        let body = if rows.is_empty() {
            div().h(px(ui::MENU_ROW_H)).px(px(10.)).flex().items_center().text_size(px(13.5)).text_color(TEXT_3).child("No projects").into_any_element()
        } else {
            div().id("design-filter-projects").max_h(px(FILTER_MAX_H)).overflow_y_scroll().flex().flex_col().children(rows).into_any_element()
        };
        pop("design-filter-menu").on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.close_menu(cx))).child(head).child(body)
    }

    pub(super) fn sort_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<_> = Sort::ALL
            .into_iter()
            .map(|sort| {
                ui::menu_pick_text(("design-sort", sort as usize), sort.label(), self.filters.sort == sort).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.menu = None;
                        this.set_sort(sort, cx);
                    },
                ))
            })
            .collect();
        let menu = pop("design-sort-menu").w(px(200.)).on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.close_menu(cx))).children(rows);
        ui::dropdown_right(super::grid::HEAD_CONTROL_H + MENU_GAP, entering("design-sort-menu-in", menu, cx))
    }

    /// Where `ids` can go: each folder but the one they are all in, Unfiled when one is in a folder, and a new folder.
    pub(super) fn move_menu(&self, ids: &[String], window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let moving: Vec<&agents::design::Design> = ids.iter().filter_map(|id| self.record(id)).collect();
        let targets = library::move_targets(&moving, &self.folders);
        let send = |folder: Option<String>, ids: Vec<String>| {
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.menu = None;
                this.move_to(ids.clone(), folder.clone(), cx);
            })
        };
        let mut rows: Vec<AnyElement> = targets
            .folders
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let cut = is_cut(window, &f.name, 13.5, FontWeight::NORMAL, row_room(14. + 10.));
                tipped(ui::menu_pick(("design-move-to", i), folder_glyph(Some(&f.id), 14.), &f.name, false), tip_for_cut(f.name.clone(), cut, false))
                    .on_click(send(Some(f.id.clone()), ids.to_vec()))
                    .into_any_element()
            })
            .collect();
        if targets.unfiled {
            rows.push(
                ui::menu_pick("design-move-unfiled", folder_glyph(None, 14.), agents::design::UNFILED, false)
                    .on_click(send(None, ids.to_vec()))
                    .into_any_element(),
            );
        }
        let any = !rows.is_empty();
        let new = ids.to_vec();
        let create = ui::menu_row("design-move-new", "folder-plus", "New folder…", None)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_dialog(Dialog::New { designs: new.clone() }, window, cx)));
        let head = menu_head(if ids.len() == 1 { "Move to".to_string() } else { format!("Move {} designs to", ids.len()) });
        let menu = pop("design-move-menu")
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.close_menu(cx)))
            .child(head)
            .child(div().id("design-move-folders").max_h(px(MOVE_MAX_H)).overflow_y_scroll().flex().flex_col().children(rows))
            .children(any.then(ui::menu_divider))
            .child(create);
        entering("design-move-menu-in", menu, cx)
    }

    pub(super) fn folder_menu(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let (rename, delete) = (id.to_string(), id.to_string());
        let rows = [
            ui::menu_row("design-folder-rename", "pencil", "Rename", None)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_dialog(Dialog::Rename { id: rename.clone() }, window, cx)))
                .into_any_element(),
            ui::menu_divider().into_any_element(),
            row("design-folder-delete", DELETE_HOVER)
                .text_color(DELETE)
                .child(icon("trash", 14., DELETE))
                .child("Delete")
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_dialog(Dialog::Delete { id: delete.clone() }, window, cx)))
                .into_any_element(),
        ];
        let menu = pop("design-folder-menu").w(px(180.)).on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.close_menu(cx))).children(rows);
        entering("design-folder-menu-in", menu, cx)
    }

    pub(super) fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    /// The page scrolled under an open menu, away from what the menu hangs from.
    pub(super) fn scrolled(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        if moves(e) {
            self.close_menu(cx);
        }
    }

    pub(super) fn menu_trigger(&self, button: Stateful<Div>, menu: Menu, cx: &mut Context<Self>) -> Stateful<Div> {
        let open = self.menu.as_ref() == Some(&menu);
        ui::popover_trigger(
            button,
            open,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                this.menu = Some(menu.clone());
                cx.notify();
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{BOX_EDGE, DELETE, DELETE_HOVER, PLATE};
    use theme::contrast::{over, ratio};
    use theme::{FILL_2, TEXT, TEXT_3};

    #[test]
    fn a_menu_reads_over_any_artwork_at_rest_and_under_the_pointer() {
        for dark in [true, false] {
            let plate = PLATE.resolve(dark);
            assert_eq!(plate & 0xff, 0xff, "nothing shows through, dark {dark}");
            for (ink, hover) in [(TEXT, FILL_2), (TEXT_3, FILL_2), (DELETE, DELETE_HOVER)] {
                for ground in [plate, over(hover.resolve(dark), plate)] {
                    let ratio = ratio(ink.resolve(dark), ground);
                    assert!(ratio >= 4.5, "{ratio:.2} dark {dark}");
                }
            }
            assert!(ratio(BOX_EDGE.resolve(dark), plate) >= 3.);
        }
    }
}
