use super::Page;
use super::dialog::Dialog;
use super::logic::Tab;
use crate::composer::launch::{access_rows, switch_choices};
use crate::desktop::Desktop;
use crate::models::{effort_label, model_or_default};
use agents::bots::{Edit, Verb};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::rc::Rc;
use theme::*;

/// The agents a bot can run on.
pub(super) const AGENTS: [&str; 2] = ["claude", "codex"];

/// The Bots page's menus, one open at a time.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Menu {
    Bot(String),
    /// The folders `Bot`'s "Move to folder" offers, in the menu's own place.
    Move(String),
    Folder(u32),
    Thread(String),
    NewTab,
    Agent,
    Access,
    Project,
    Changes,
    /// The dialog's own pickers.
    Pick(Field),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Field {
    Computer,
    Project,
    Agent,
    Access,
    When,
}

impl Menu {
    /// The menu whose button this one hangs from.
    fn home(&self) -> Menu {
        match self {
            Menu::Move(bot) => Menu::Bot(bot.clone()),
            menu => menu.clone(),
        }
    }

    fn width(&self) -> f32 {
        match self {
            Menu::Access | Menu::Pick(Field::Access) => 280.,
            Menu::Changes => 300.,
            _ => 220.,
        }
    }
}

/// `row` doing `act` once its menu has shut.
fn acts(row: Stateful<Div>, act: impl Fn(&mut Desktop, &mut Window, &mut Context<Desktop>) + 'static, cx: &mut Context<Desktop>) -> AnyElement {
    row.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
        this.bots.menu = None;
        act(this, window, cx);
        cx.notify();
    }))
    .into_any_element()
}

impl Desktop {
    /// `button` with `menu` hung `top` under it, from its right edge when `right`.
    pub(super) fn hang_bot_menu(&self, menu: Menu, button: Stateful<Div>, top: f32, right: bool, cx: &mut Context<Self>) -> Div {
        let open = self.bots.menu.as_ref().filter(|m| self.bots.menu_at.is_none() && m.home() == menu).cloned();
        let trigger = ui::popover_trigger(
            button,
            open.is_some(),
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                this.close_menus(cx);
                (this.bots.menu, this.bots.menu_at) = (Some(menu.clone()), None);
                cx.notify();
            }),
        );
        let drop = open.map(|m| {
            let body = ui::menu_in("bot-menu-in", self.bot_menu_view(&m, cx));
            if right { ui::dropdown_right(top, body) } else { ui::dropdown(top, body) }
        });
        div().relative().min_w_0().child(trigger).children(drop)
    }

    /// Opens `menu` where a right click landed.
    pub(super) fn bot_menu_at(&mut self, menu: Menu, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.close_menus(cx);
        (self.bots.menu, self.bots.menu_at) = (Some(menu), Some(at));
        cx.notify();
    }

    /// The menu a right click opened.
    pub(super) fn bot_context_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (menu, at) = (self.bots.menu.as_ref()?, self.bots.menu_at?);
        let body = ui::menu_in("bot-context-in", self.bot_menu_view(menu, cx));
        Some(deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(body)).with_priority(1).into_any_element())
    }

    fn bot_menu_view(&self, menu: &Menu, cx: &mut Context<Self>) -> Stateful<Div> {
        let rows = match menu {
            Menu::Bot(bot) => self.bot_rows(bot, cx),
            Menu::Move(bot) => self.move_rows(bot, cx),
            Menu::Folder(id) => folder_rows(*id, cx),
            Menu::Thread(id) => self.thread_rows(id, cx),
            Menu::NewTab => vec![
                acts(ui::menu_row("bot-tab-prs", "pull-request", "Pull requests", None), |this, window, cx| this.open_bot_tab(Tab::Prs, window, cx), cx),
                acts(ui::menu_row("bot-tab-changes", "branch", "Changes", None), |this, window, cx| this.open_bot_tab(Tab::Changes, window, cx), cx),
            ],
            Menu::Agent => self.bot_agent_rows(cx),
            Menu::Access => self.bot_access_rows(cx),
            Menu::Project => self.bot_project_rows(cx),
            Menu::Changes => self.bot_changes_rows(cx),
            Menu::Pick(field) => self.pick_rows(*field, cx),
        };
        ui::pop(div().id("bot-menu"))
            .occlude()
            .w(px(menu.width()))
            .max_h(px(420.))
            .overflow_y_scroll()
            .p(px(5.))
            .flex()
            .flex_col()
            .text_color(TEXT)
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.bots.menu = None;
                cx.notify();
            }))
            .children(rows)
    }

    fn bot_rows(&self, bot: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let paused = self.agents.bots.get(bot).is_some_and(|b| b.paused);
        let own = || bot.to_string();
        let (settings, pause, folder, delete) = (own(), own(), own(), own());
        let to_folder = ui::menu_row("bot-move", "folder", "Move to folder…", None).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.bots.menu = Some(Menu::Move(folder.clone()));
            cx.notify();
        }));
        vec![
            acts(
                ui::menu_row("bot-settings", "settings", "Settings", None),
                move |this, window, cx| {
                    this.open_bot(&settings, window, cx);
                    this.open_bot_page(Page::Settings, cx);
                },
                cx,
            ),
            acts(
                ui::menu_row("bot-pause", if paused { "play" } else { "status-paused" }, if paused { "Resume" } else { "Pause" }, None),
                move |this, _, cx| this.pause_bot(&pause, cx),
                cx,
            ),
            to_folder.into_any_element(),
            ui::menu_divider().into_any_element(),
            acts(
                ui::danger_row("bot-delete", "trash", "Delete…"),
                move |this, window, cx| this.open_bot_dialog(Dialog::Delete(delete.clone()), window, cx),
                cx,
            ),
        ]
    }

    fn move_rows(&self, bot: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let at = self.store.bots.folder_of(bot);
        let to = |folder: Option<u32>| {
            let bot = bot.to_string();
            move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                this.store.bots.put(&bot, folder);
                this.save_soon(cx);
            }
        };
        let mut rows: Vec<AnyElement> = self
            .store
            .bots
            .folders
            .iter()
            .map(|f| acts(ui::menu_pick(("bot-folder", f.id as usize), ui::swatch(f.color, 10., 5.), &f.name, at == Some(f.id)), to(Some(f.id)), cx))
            .collect();
        rows.push(acts(ui::menu_pick("bot-no-folder", icon("minus", 14., TEXT_2), i18n::t("No folder"), at.is_none()), to(None), cx));
        rows.push(ui::menu_divider().into_any_element());
        let bot = Some(bot.to_string());
        rows.push(acts(
            ui::menu_row("bot-new-folder", "folder-plus", "New folder…", None),
            move |this, window, cx| this.open_folder_dialog(None, bot.clone(), window, cx),
            cx,
        ));
        rows
    }

    fn thread_rows(&self, id: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let done = self.agents.bots.done(id);
        let tabbed = self.bot_shown().is_some_and(|b| self.bots.tabs.get(&b.id).is_some_and(|t| t.has(&Tab::Thread(id.into()))));
        let own = || id.to_string();
        let (tab, rename, mark, delete) = (own(), own(), own(), own());
        let mut rows = Vec::new();
        if !tabbed {
            rows.push(acts(
                ui::menu_row("thread-tab", "fullscreen", "Open in a tab", None),
                move |this, window, cx| this.open_bot_tab(Tab::Thread(tab.clone()), window, cx),
                cx,
            ));
        }
        if self.agents.get(id).is_some_and(|a| self.thread_tree(a).is_some()) {
            rows.push(acts(
                ui::menu_row("thread-rename", "pencil", "Rename…", None),
                move |this, window, cx| this.open_bot_dialog(Dialog::Rename(rename.clone()), window, cx),
                cx,
            ));
        }
        rows.push(acts(
            ui::menu_row("thread-done", if done { "redo" } else { "check" }, if done { "Reopen" } else { "Mark done" }, None),
            move |this, _, cx| this.ask_thread(Verb::ThreadDone { agent_id: mark.clone(), done: !done }, cx),
            cx,
        ));
        rows.push(ui::menu_divider().into_any_element());
        rows.push(acts(
            ui::danger_row("thread-delete", "trash", "Delete…"),
            move |this, window, cx| this.open_bot_dialog(Dialog::DeleteThread(delete.clone()), window, cx),
            cx,
        ));
        rows
    }

    fn bot_agent_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(bot) = self.bot_shown().cloned() else { return Vec::new() };
        let edit = |edit: Edit| {
            let id = bot.id.clone();
            move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| this.edit_bot(&id, edit.clone(), cx)
        };
        let mut rows = vec![ui::menu_label("Agent").into_any_element()];
        rows.extend(AGENTS.into_iter().map(|p| {
            // The other agent knows neither this one's models nor its efforts.
            let change = Edit { provider: Some(p.into()), model: Some(String::new()), effort: Some(String::new()), ..Edit::default() };
            acts(ui::menu_pick(("bot-agent", p.len()), provider_icon(p, 14., TEXT_2), provider_name(p), bot.provider == p), edit(change), cx)
        }));
        let models: Vec<String> = self.offered_models(&bot.provider).iter().map(|m| m.value.clone()).filter(|m| !m.is_empty()).collect();
        rows.extend([ui::menu_divider().into_any_element(), ui::menu_label("Model").into_any_element()]);
        rows.extend(std::iter::once(String::new()).chain(models).enumerate().map(|(i, m)| {
            let listed = self.listed_model(&bot.provider, &m).map(|l| l.name.clone()).filter(|n| !n.is_empty());
            let label = listed.unwrap_or_else(|| model_or_default(&m));
            acts(ui::menu_pick_text(("bot-model", i), &label, bot.model == m), edit(Edit { model: Some(m), ..Edit::default() }), cx)
        }));
        let efforts = self.launch_efforts(&bot.provider, &bot.model);
        if !efforts.is_empty() {
            rows.extend([ui::menu_divider().into_any_element(), ui::menu_label("Effort").into_any_element()]);
            rows.extend(std::iter::once(String::new()).chain(efforts).enumerate().map(|(i, e)| {
                acts(ui::menu_pick_text(("bot-effort", i), &effort_label(&e), bot.effort == e), edit(Edit { effort: Some(e), ..Edit::default() }), cx)
            }));
        }
        rows
    }

    fn bot_access_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(bot) = self.bot_shown().cloned() else { return Vec::new() };
        let id = bot.id;
        let pick = Rc::new(move |this: &mut Self, access: String, cx: &mut Context<Self>| {
            this.bots.menu = None;
            this.edit_bot(&id, Edit { access: Some(access), ..Edit::default() }, cx);
            cx.notify();
        });
        access_rows("bot-access", switch_choices(), &bot.access, pick, cx)
    }

    /// `None`, then each project on the computer `host`, as `row` picks it.
    pub(super) fn project_choices(
        &self,
        host: Option<&str>,
        at: &str,
        pick: impl Fn(&mut Self, String, &mut Context<Self>) + Clone + 'static,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = {
            let pick = pick.clone();
            let row = ui::menu_pick("bot-project-none", icon("minus", 14., TEXT_2), i18n::t("None"), at.is_empty());
            vec![acts(row, move |this, _, cx| pick(this, String::new(), cx), cx)]
        };
        let projects: Vec<String> = self.projects(cx).into_iter().filter(|p| hosts::split(p).0 == host).collect();
        rows.extend(projects.into_iter().enumerate().map(|(i, p)| {
            let pick = pick.clone();
            let row = ui::menu_pick(("bot-project", i), icon("folder", 14., TEXT_2), &self.repo_name(&p), at == p);
            acts(row, move |this, _, cx| pick(this, p.clone(), cx), cx)
        }));
        rows
    }

    fn bot_project_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(bot) = self.bot_shown().cloned() else { return Vec::new() };
        let host = hosts::session::untag(&bot.id).0.map(str::to_string);
        let id = bot.id;
        self.project_choices(
            host.as_deref(),
            &bot.project,
            move |this, project, cx| this.edit_bot(&id, Edit { project: Some(project), ..Edit::default() }, cx),
            cx,
        )
    }

    fn bot_changes_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(bot) = self.bot_shown().cloned() else { return Vec::new() };
        let shown = self.changed_thread(&bot).map(|a| a.id.clone());
        let threads: Vec<_> = self.code_threads(&bot).into_iter().map(|(p, a)| (p, a.id.clone(), self.thread_title(a))).collect();
        threads
            .into_iter()
            .enumerate()
            .map(|(i, (phase, id, title))| {
                let on = shown.as_ref() == Some(&id);
                let row = ui::menu_pick(("bot-changed", i), super::threads::mark(("bot-changed-mark", i), phase, 14.), &title, on);
                acts(row, move |this, _, cx| this.show_changes_of(&id, cx), cx)
            })
            .collect()
    }
}

fn folder_rows(id: u32, cx: &mut Context<Desktop>) -> Vec<AnyElement> {
    vec![
        acts(ui::menu_row("folder-edit", "pencil", "Rename and color…", None), move |this, window, cx| this.open_folder_dialog(Some(id), None, window, cx), cx),
        acts(
            ui::danger_row("folder-delete", "trash", "Delete folder"),
            move |this, _, cx| {
                this.store.bots.delete_folder(id);
                this.save_soon(cx);
                this.tell(i18n::t("Folder deleted. Its bots stay"), cx);
            },
            cx,
        ),
    ]
}

/// A ⋯ button shown while `group` is hovered, or its menu is `open`.
pub(super) fn more_button(id: impl Into<ElementId>, group: SharedString, open: bool) -> Stateful<Div> {
    ui::icon_button_sized(id, "more", 24., TEXT_2).when(open, |d| d.bg(FILL_3)).when(!open, |d| d.invisible().group_hover(group, |s| s.visible()))
}
