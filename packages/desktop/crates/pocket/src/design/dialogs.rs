use super::{Design, Dialog};
use gpui_kit::component::FocusTrapElement as _;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::Variant;

/// Where the keyboard is in a dialog; the name field has a handle of its own.
pub(super) struct Focus {
    sheet: FocusHandle,
    pub(super) cancel: FocusHandle,
    go: FocusHandle,
}

impl Focus {
    pub(super) fn new(cx: &mut App) -> Self {
        Self { sheet: cx.focus_handle(), cancel: cx.focus_handle().tab_stop(true), go: cx.focus_handle().tab_stop(true) }
    }
}

fn focus_color() -> Hsla {
    Hsla::from(INDIGO).opacity(0.47)
}

/// A focused button's ring. A shadow would show through Cancel's translucent fill, so this is a border around it.
fn button_ring() -> Div {
    div().absolute().inset(px(-3.)).rounded(px(21.)).border_2().border_color(focus_color())
}

fn sheet(focus: &Focus, title: &str, body: Vec<AnyElement>, buttons: [Stateful<Div>; 2]) -> Div {
    div().absolute().inset_0().flex().items_center().justify_center().child(
        ui::sheet(div().w(px(360.)).max_w(relative(0.94)).p(px(18.)).flex().flex_col())
            .rounded(px(R_DIALOG))
            .occlude()
            .child(div().mb(px(14.)).text_size(px(15.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(title.to_string()))
            .children(body)
            .child(div().mt(px(18.)).flex().justify_end().gap(px(8.)).children(buttons))
            .focus_trap("design-dialog", &focus.sheet),
    )
}

/// Flat: the sheet's own shadow is the only one.
fn action(id: &'static str, variant: Variant, label: &'static str) -> Stateful<Div> {
    ui::large(ui::button(id, variant, None, label)).shadow(Vec::new())
}

impl Design {
    pub(super) fn dialog_view(&self, window: &Window, cx: &mut Context<Self>) -> Option<Deferred> {
        let dialog = self.dialog.clone()?;
        let focus = &self.dialog_focus;
        // `focus_visible` stays dark for a dialog opened with the mouse, and Delete must show where Enter would land.
        let button = |id, variant, label: &'static str, focus: &FocusHandle| {
            action(id, variant, label).relative().track_focus(focus).when(focus.is_focused(window), |d| d.child(button_ring()))
        };
        let cancel = button("design-dialog-cancel", Variant::Secondary, "Cancel", &focus.cancel)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_dialog(cx)));
        // Taken here and not from the input's own event: Enter let through is also typed, over the selected name.
        let enter = cx.listener(|this, e: &KeyDownEvent, _, cx| {
            if e.keystroke.key == "enter" {
                cx.stop_propagation();
                this.submit_dialog(cx);
            }
        });
        let refused = !matches!(dialog, Dialog::Delete { .. }) && self.refusal(&self.name.read(cx).value()).is_some();
        let go = |label, variant| {
            if refused {
                return action("design-dialog-go", Variant::Primary, label).bg(FILL_2).text_color(TEXT_3).cursor_default().active(|s| s.opacity(1.));
            }
            button("design-dialog-go", variant, label, &focus.go).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.submit_dialog(cx)))
        };
        let card = match &dialog {
            Dialog::New { designs } => {
                sheet(focus, "New folder", self.name_body(goes_along(designs.len()), enter, window, cx), [cancel, go("Create", Variant::Primary)])
            }
            Dialog::Rename { .. } => sheet(focus, "Rename folder", self.name_body(None, enter, window, cx), [cancel, go("Rename", Variant::Primary)]),
            Dialog::Delete { id } => {
                let name = self.folder_name(id).unwrap_or("this folder").to_string();
                let members = self.members_of(id);
                let shown = self.view.tiles.iter().find(|t| t.folder.as_deref() == Some(id.as_str())).map_or(0, |t| t.designs);
                let held = held_line(members, members.saturating_sub(shown));
                let body = vec![
                    div()
                        .text_size(px(13.))
                        .text_color(TEXT_2)
                        .child(format!("{held} Designs keep their content and projects; only the folder goes."))
                        .into_any_element(),
                ];
                sheet(focus, &format!("Delete {name}?"), body, [cancel, go("Delete", Variant::Danger)])
            }
        };
        let over = div()
            .relative()
            .w(window.viewport_size().width)
            .h(window.viewport_size().height)
            .child(ui::scrim("design-scrim").on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_dialog(cx))))
            .child(card);
        Some(deferred(anchored().position(Point::default()).child(over)).with_priority(2))
    }

    fn name_body(&self, note: Option<String>, enter: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static, window: &Window, cx: &App) -> Vec<AnyElement> {
        let ring = match self.name_problem {
            Some(_) => Some(ui::ring(FAILED, 2.)),
            None => self.name.read(cx).focus_handle(cx).is_focused(window).then(|| ui::ring(focus_color(), 2.)),
        };
        // The input's own placeholder is as bright as body text on this sheet, and reads as a name already typed.
        let hint = || div().absolute().inset_0().flex().items_center().font_weight(FontWeight::NORMAL).text_color(TEXT_3).child("Folder name");
        let field = div()
            .on_key_down(enter)
            .h(px(36.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .bg(SURFACE_SOLID)
            .border_1()
            .border_color(SEPARATOR_STRONG)
            .shadow(ring.into_iter().collect())
            .text_size(px(13.))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .children(self.name.read(cx).value().is_empty().then(hint))
                    .child(Input::new(&self.name).appearance(false).p_0()),
            );
        let note = note.unwrap_or_else(|| "Designs from different projects can share a folder. Each stays in its original project.".to_string());
        let (line, ink) = self.name_problem.map_or((note, TEXT_3), |p| (p.to_string(), FAILED_TEXT));
        let under = div().mt(px(10.)).min_h(px(34.)).text_size(px(12.)).line_height(px(17.)).text_color(ink).child(line);
        vec![field.into_any_element(), under.into_any_element()]
    }
}

/// What a new folder takes with it.
fn goes_along(designs: usize) -> Option<String> {
    match designs {
        0 => None,
        1 => Some("1 design will move into it. It stays in its original project.".to_string()),
        n => Some(format!("{n} designs will move into it. Each stays in its original project.")),
    }
}

/// What deleting a folder does to its members, counting those the filters hide.
fn held_line(members: usize, hidden: usize) -> String {
    let moved = match members {
        0 => return "It holds no designs.".to_string(),
        1 => "Its 1 design moves to Unfiled".to_string(),
        n => format!("Its {n} designs move to Unfiled"),
    };
    match hidden {
        0 => format!("{moved}."),
        h if h == members => format!("{moved}, all hidden by your filters."),
        h => format!("{moved}, including {h} hidden by your filters."),
    }
}

#[cfg(test)]
mod tests {
    use super::held_line;

    #[test]
    fn an_empty_folder_says_it_holds_nothing() {
        assert_eq!(held_line(0, 0), "It holds no designs.");
    }

    #[test]
    fn members_are_counted_whether_or_not_the_filters_show_them() {
        assert_eq!(held_line(1, 0), "Its 1 design moves to Unfiled.");
        assert_eq!(held_line(3, 0), "Its 3 designs move to Unfiled.");
        assert_eq!(held_line(2, 1), "Its 2 designs move to Unfiled, including 1 hidden by your filters.");
    }

    #[test]
    fn a_folder_the_filters_hide_whole_says_so() {
        assert_eq!(held_line(2, 2), "Its 2 designs move to Unfiled, all hidden by your filters.");
    }
}
