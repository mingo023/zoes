use super::frame::NewTab;
use super::tab_face::{panel_icon, panel_label};
use super::{Panels, PanelsEvent};
use gpui_kit::*;
use theme::*;
use workspace::{Panel, Place};

/// What a + menu row drag carries. The marks and the ghost show where it goes, so the drag has no preview.
pub(super) struct DragRow;

/// Whether a menu row named `name` matches what was typed, every word of it, in any case.
fn matches(query: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    query.split_whitespace().all(|w| name.contains(&w.to_lowercase()))
}

/// The panels the + menu lists for `query`, in order. Sessions has its place in `Panel::ALL` for its ⌥⌘ key but no row.
pub(super) fn menu_panels(query: &str) -> Vec<Panel> {
    Panel::ALL.into_iter().filter(|p| *p != Panel::Sessions && matches(query, panel_label(*p))).collect()
}

impl Panels {
    pub(super) fn query(&self, cx: &App) -> String {
        self.search.as_ref().map(|s| s.read(cx).value().to_string()).unwrap_or_default()
    }

    pub(super) fn tab_menu_view(&self, place: Place, rows: Option<&NewTab>, cx: &mut Context<Self>) -> Stateful<Div> {
        let rows = rows.map_or(&[][..], |r| r.panels.as_slice());
        let items: Vec<Stateful<Div>> = menu_panels(&self.query(cx))
            .into_iter()
            .filter_map(|panel| rows.iter().find(|r| r.panel == panel))
            .map(|r| {
                let panel = r.panel;
                let count = (r.count > 0).then(|| div().text_size(px(11.5)).text_color(TEXT_4).child(r.count.to_string()));
                let check = r.open.then(|| div().w(px(14.)).flex().justify_center().child(icon("check", 13., TEXT)));
                div()
                    .id(("tab-menu-panel", panel.key() as usize))
                    .h(px(32.))
                    .w_full()
                    .px(px(8.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(9.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(TEXT)
                    .hover(|s| s.bg(FILL_2))
                    .active(|s| s.bg(FILL_3))
                    .child(icon(panel_icon(panel), 15., TEXT_2))
                    .child(div().whitespace_nowrap().child(panel_label(panel)))
                    .child(div().ml_auto().flex().items_center().gap(px(10.)).children(count).children(check))
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(PanelsEvent::Panel(panel, place))))
                    .on_drag(DragRow, {
                        let this = cx.weak_entity();
                        move |_, _, _, cx| {
                            this.update(cx, |this, cx| {
                                (this.menu, this.row) = (None, Some(panel));
                                cx.emit(PanelsEvent::Freeze);
                                cx.notify();
                            })
                            .ok();
                            cx.new(|_| EmptyView)
                        }
                    })
            })
            .collect();
        let search = self.search.as_ref().map(|s| {
            div()
                .h(px(32.))
                .px(px(8.))
                .mb(px(4.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .border_b(px(0.5))
                .border_color(SEPARATOR)
                .child(icon("search", 13., TEXT_3))
                .child(div().flex_1().min_w_0().child(gpui_kit::component::input::Input::new(s).appearance(false).p_0().text_size(px(13.))))
        });
        ui::pop(div().id("tab-menu")).occlude().w(px(280.)).p(px(6.)).flex().flex_col().children(search).children(items).on_mouse_down_out(cx.listener(
            |this, _: &MouseDownEvent, _, cx| {
                this.menu = None;
                cx.notify();
            },
        ))
    }

    /// Enter in the + menu's search: opens the first row it still lists.
    pub(super) fn pick_first(&mut self, cx: &mut Context<Self>) {
        let (Some(place), Some(panel)) = (self.menu, menu_panels(&self.query(cx)).first().copied()) else { return };
        cx.emit(PanelsEvent::Panel(panel, place));
    }
}

#[cfg(test)]
mod tests {
    use super::{matches, menu_panels};
    use workspace::Panel;

    #[test]
    fn a_menu_row_matches_when_each_typed_word_is_in_its_name() {
        assert!(matches("", "Files") && matches("pull req", "Pull request") && matches("FILE", "Files"));
        assert!(!matches("pull files", "Pull request"));
    }

    #[test]
    fn the_menu_lists_every_panel_but_sessions_in_order_and_filters_by_label() {
        assert_eq!(menu_panels(""), [Panel::Files, Panel::Changes, Panel::PullRequest, Panel::Browser, Panel::Terminal]);
        assert_eq!(menu_panels("er"), [Panel::Browser, Panel::Terminal]);
        assert_eq!(menu_panels("sess"), []);
    }
}
