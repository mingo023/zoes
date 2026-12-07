//! A group menu's "Save as template…": the confirm dialog's sheet holding one field, the template's name, then
//! `template.save`. Souls and skills are saved as they are.

use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;
use theme::*;

const HINT: &str = "Its bots' souls and approved skills are saved as they are now. Edit a soul in its bot's settings first.";

/// The sheet's state: the group it saves and the name field.
pub(crate) struct SaveTemplate {
    pub(crate) group: String,
    pub(crate) name: Entity<InputState>,
}

impl SaveTemplate {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Template name"));
        let subs = vec![cx.subscribe_in(&name, window, |this: &mut Desktop, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.save_template(window, cx);
            }
        })];
        (Self { group: String::new(), name }, subs)
    }
}

/// The template's name from what was typed: trimmed, `None` when blank.
pub(crate) fn template_name(typed: &str) -> Option<String> {
    let name = typed.trim();
    (!name.is_empty()).then(|| name.to_string())
}

impl Desktop {
    /// Opens the sheet for `group`, its field holding the group's name, all selected.
    pub(crate) fn ask_save_template(&mut self, group: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.agents.bots.group(group).map(|g| g.name.clone()) else { return };
        self.bot_screens.save_template.group = group.to_string();
        self.open(Overlay::SaveTemplate, window, cx);
        self.bot_screens.save_template.name.update(cx, |s, cx| {
            s.set_value(name, window, cx);
            s.focus(window, cx);
            s.select_all(window, cx);
        });
    }

    /// Sends `template.save` for the sheet's group under the typed name and shuts the sheet; a blank name sends nothing.
    pub(crate) fn save_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = template_name(&self.bot_screens.save_template.name.read(cx).value()) else { return };
        let group = self.bot_screens.save_template.group.clone();
        self.save_group_as_template(&group, &name, cx);
        self.close_overlay(window, cx);
    }

    pub(crate) fn save_template_view(&mut self, cx: &mut Context<Self>) -> Div {
        let hint = div().text_size(px(12.5)).line_height(px(18.)).text_color(TEXT_2).child(HINT);
        let field = ui::field_box().w_full().child(Input::new(&self.bot_screens.save_template.name).appearance(false).text_size(px(13.)));
        let save = ui::button("save-template-save", ui::Variant::Primary, None, "Save")
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.save_template(window, cx)));
        let cancel = ui::button("save-template-cancel", ui::Variant::Secondary, None, "Cancel")
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx)));
        ui::alert("Save as template", [hint.into_any_element(), field.into_any_element()], [save, cancel])
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: with it, `#[test]` here hit the recursion limit on CI.
    use super::template_name;

    #[test]
    fn a_template_takes_the_typed_name_trimmed_and_none_when_blank() {
        assert_eq!(template_name("  Android crew "), Some("Android crew".to_string()));
        assert_eq!(template_name("   "), None);
    }
}
