use super::dialog::Dialog;
use super::menu::Menu;
use super::page::small;
use super::panel::{boxed, group};
use crate::composer::launch::access_shown;
use crate::desktop::Desktop;
use crate::mascot::face;
use crate::models::{effort_label, model_or_default};
use agents::bots::{Bot, Edit};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

const NAME_MAX: usize = 40;

impl Desktop {
    /// Puts the bot on screen's name in its settings' field, unless the user is typing there.
    pub(super) fn name_bot_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.bot_shown().map(|b| b.name.clone()) else { return };
        let field = &self.bots.fields.title;
        if field.read(cx).value() != name.as_str() && !field.read(cx).focus_handle(cx).is_focused(window) {
            field.update(cx, |s, cx| s.set_value(name, window, cx));
        }
    }

    pub(super) fn save_bot_name(&mut self, cx: &mut Context<Self>) {
        let Some(bot) = self.bot_shown().cloned() else { return };
        let name: String = self.bots.fields.title.read(cx).value().trim().chars().take(NAME_MAX).collect();
        if !name.is_empty() && name != bot.name {
            self.edit_bot(&bot.id, Edit { name: Some(name), ..Edit::default() }, cx);
        }
        cx.notify();
    }

    /// The model the bot runs, or its agent's name where none is picked.
    pub(super) fn bot_model_name(&self, bot: &Bot) -> String {
        if bot.model.is_empty() {
            return self.agent_name(&bot.provider).to_string();
        }
        let listed = self.listed_model(&bot.provider, &bot.model).map(|m| m.name.clone()).filter(|n| !n.is_empty());
        listed.unwrap_or_else(|| model_or_default(&bot.model))
    }

    /// "Claude Code, Opus 5.5, High": the agent, and the model and effort where they are picked.
    fn bot_runs_on(&self, bot: &Bot) -> String {
        let model = (!bot.model.is_empty()).then(|| self.bot_model_name(bot));
        let effort = (!bot.effort.is_empty()).then(|| effort_label(&bot.effort));
        [Some(self.agent_name(&bot.provider)), model, effort].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    pub(super) fn bot_settings_page(&mut self, bot: &Bot, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.load_models_of(&bot.provider, cx);
        let naming = self.bots.fields.title.read(cx).focus_handle(cx).is_focused(window);
        let name = Input::new(&self.bots.fields.title).appearance(false).p_0().text_size(px(17.));
        let who = div().flex().items_center().gap(px(14.)).child(face(56.)).child(
            div()
                .flex_1()
                .min_w_0()
                .h(px(32.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(8.))
                .font_weight(FontWeight::SEMIBOLD)
                .when(naming, |d| d.bg(FILL_1))
                .when(!naming, |d| d.hover(|s| s.bg(FILL_1)))
                .child(name),
        );
        let project = if bot.project.is_empty() { i18n::t("None").to_string() } else { self.repo_name(&bot.project) };
        let runs = boxed([
            self.menu_line(Menu::Agent, provider_icon(&bot.provider, 15., TEXT_2), "Agent", self.bot_runs_on(bot), cx),
            self.menu_line(Menu::Access, icon("shield", 15., TEXT_2), "Access", access_shown(&bot.access, "").to_string(), cx),
            self.menu_line(Menu::Project, icon("folder", 15., TEXT_2), "Project", project, cx),
            line(icon("laptop", 15., TEXT_2), "Computer", Some("Fixed once a bot is made")).child(value(self.bot_host_name(&bot.id))).into_any_element(),
        ]);
        let tells = boxed([
            self.notify_line("When it needs me", bot, bot.notify_needs, |on| Edit { notify_needs: Some(on), ..Edit::default() }, cx),
            self.notify_line("When a thread is done", bot, bot.notify_done, |on| Edit { notify_done: Some(on), ..Edit::default() }, cx),
        ]);
        let (pause_id, delete_id) = (bot.id.clone(), bot.id.clone());
        let pause = small("bot-settings-pause", ui::Variant::Secondary, i18n::t(if bot.paused { "Resume" } else { "Pause" }))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pause_bot(&pause_id, cx)));
        let delete = small("bot-settings-delete", ui::Variant::Secondary, i18n::t("Delete bot"))
            .text_color(FAILED_TEXT)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_bot_dialog(Dialog::Delete(delete_id.clone()), window, cx)));
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(who)
            .child(group("Runs on", None, runs, None))
            .child(group("Tell me", None, tells, None))
            .child(div().flex().gap(px(8.)).child(pause).child(delete))
            .into_any_element()
    }

    fn menu_line(&self, menu: Menu, lead: impl IntoElement, title: &'static str, shown: String, cx: &mut Context<Self>) -> AnyElement {
        let open = self.bots.menu.as_ref() == Some(&menu);
        let button = line(lead, title, None)
            .id(title)
            .w_full()
            .cursor_pointer()
            .rounded(px(11.))
            .when(open, |d| d.bg(FILL_1))
            .hover(|s| s.bg(FILL_1))
            .child(value(shown))
            .child(icon("chevron-down", 13., TEXT_3));
        self.hang_bot_menu(menu, button, 42., true, cx).w_full().into_any_element()
    }

    fn notify_line(&self, title: &'static str, bot: &Bot, on: bool, edit: fn(bool) -> Edit, cx: &mut Context<Self>) -> AnyElement {
        let id = bot.id.clone();
        line(Empty, title, None)
            .id(title)
            .cursor_pointer()
            .child(ui::toggle(SharedString::from(format!("toggle-{title}")), on))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_bot(&id, edit(!on), cx)))
            .into_any_element()
    }
}

fn value(text: String) -> Div {
    div().min_w_0().truncate().text_size(px(12.5)).text_color(TEXT_3).child(text)
}

/// A settings row: `lead`, the title over its hint, then what the caller adds.
fn line(lead: impl IntoElement, title: &str, hint: Option<&str>) -> Div {
    let title = div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(i18n::t(title).to_string());
    let hint = hint.map(|h| div().text_size(px(11.5)).text_color(TEXT_3).child(i18n::t(h).to_string()));
    div()
        .min_h(px(42.))
        .px(px(12.))
        .py(px(7.))
        .flex()
        .items_center()
        .gap(px(11.))
        .child(lead)
        .child(div().flex_1().flex_none().flex().flex_col().gap(px(2.)).child(title).children(hint))
        .child(div().flex_1())
}
