use super::logic::{WHENS, When};
use super::menu::{AGENTS, Field, Menu};
use crate::composer::launch::{access_rows, access_shown, switch_choices};
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::mascot::{STILL, mascot};
use crate::spaces::Space;
use agents::automations::Automation;
use agents::bots::{NewBot, Verb};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use store::bots::COLORS;
use theme::*;

const WIDE: f32 = 500.;
const NARROW: f32 = 420.;
const NAME_MAX: usize = 40;

/// A bot being made.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Draft {
    /// The host it will run on; `None` is this computer.
    pub(super) host: Option<String>,
    project: String,
    provider: &'static str,
    access: String,
    pub(super) error: Option<String>,
}

impl Default for Draft {
    fn default() -> Self {
        Self { host: None, project: String::new(), provider: AGENTS[0], access: "auto".into(), error: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Dialog {
    New(Draft),
    Automation {
        bot: String,
        /// The saved one it edits.
        was: Option<Box<Automation>>,
        when: When,
        error: Option<String>,
    },
    Folder {
        /// The one it edits.
        id: Option<u32>,
        color: u32,
        /// The bot that goes into a new one.
        bot: Option<String>,
    },
    Rename(String),
    Delete(String),
    DeleteThread(String),
}

impl Desktop {
    pub(super) fn open_bot_dialog(&mut self, dialog: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        let title = |d: &Self, id: &str| d.agents.get(id).map(|a| d.thread_title(a)).unwrap_or_default();
        let (name, text, hints) = match &dialog {
            Dialog::New(_) => (String::new(), String::new(), ["Scout", "Take bug reports, find the cause and fix them"]),
            Dialog::Automation { was, .. } => {
                let (name, text) = was.as_ref().map(|a| (a.name.clone(), a.prompt.clone())).unwrap_or_default();
                (name, text, ["Morning bug digest", "Read the new bug reports and tell me which ones matter"])
            }
            Dialog::Folder { id, .. } => {
                let name = id.and_then(|id| self.store.bots.folders.iter().find(|f| f.id == id)).map(|f| f.name.clone());
                (name.unwrap_or_default(), String::new(), ["Product", ""])
            }
            Dialog::Rename(id) => (title(self, id), String::new(), ["", ""]),
            Dialog::Delete(_) | Dialog::DeleteThread(_) => (String::new(), String::new(), ["", ""]),
        };
        let typed = !matches!(dialog, Dialog::Delete(_) | Dialog::DeleteThread(_));
        self.open(Overlay::Bot, window, cx);
        self.bots.dialog = Some(dialog);
        self.bots.fields.text.update(cx, |s, cx| {
            s.set_placeholder(i18n::t(hints[1]), window, cx);
            s.set_value(text, window, cx);
        });
        self.bots.fields.name.update(cx, |s, cx| {
            s.set_placeholder(i18n::t(hints[0]), window, cx);
            s.set_value(name, window, cx);
            if typed {
                s.focus(window, cx);
            }
        });
        if !typed {
            window.focus(&self.root, cx);
        }
        cx.notify();
    }

    pub(super) fn open_folder_dialog(&mut self, id: Option<u32>, bot: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let was = id.and_then(|id| self.store.bots.folders.iter().find(|f| f.id == id)).map(|f| f.color);
        let color = was.unwrap_or(COLORS[self.store.bots.folders.len() % COLORS.len()]);
        self.open_bot_dialog(Dialog::Folder { id, color, bot }, window, cx);
    }

    /// Whether the dialog's button would do anything as it stands.
    fn bot_dialog_ready(&self, cx: &App) -> bool {
        let filled = |s: &str| !s.trim().is_empty();
        let (name, text) = (self.bots.fields.name.read(cx).value(), self.bots.fields.text.read(cx).value());
        match &self.bots.dialog {
            Some(Dialog::New(_)) => filled(&name) && self.bots.creating.is_none(),
            Some(Dialog::Automation { .. }) => filled(&text),
            Some(Dialog::Folder { .. } | Dialog::Rename(_)) => filled(&name),
            Some(Dialog::Delete(_) | Dialog::DeleteThread(_)) => true,
            None => false,
        }
    }

    pub(super) fn submit_bot_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.bots.dialog.clone().filter(|_| self.bot_dialog_ready(cx)) else { return };
        let name: String = self.bots.fields.name.read(cx).value().trim().chars().take(NAME_MAX).collect();
        match dialog {
            Dialog::New(d) => return self.create_bot(d, name, cx),
            Dialog::Automation { bot, was, when, .. } => {
                if let Err(reason) = self.save_bot_automation(&bot, was.as_deref(), &when, cx) {
                    if let Some(Dialog::Automation { error, .. }) = &mut self.bots.dialog {
                        *error = Some(reason);
                    }
                    return cx.notify();
                }
            }
            Dialog::Folder { id, color, bot } => {
                let bots = &mut self.store.bots;
                bots.save_folder(id, &name, color);
                if let (Some(bot), Some(folder)) = (bot, bots.folders.last().map(|f| f.id)) {
                    bots.put(&bot, Some(folder));
                }
                self.store.save();
            }
            Dialog::Rename(id) => {
                if let Some(tree) = self.agents.get(&id).map(|a| a.tree.clone()) {
                    self.outbox.rename(&tree, &name);
                    self.agents.set_name(&tree, &name);
                }
            }
            Dialog::Delete(bot) => self.delete_bot(&bot, cx),
            Dialog::DeleteThread(id) => {
                self.bots.thread.take_if(|t| *t == id);
                self.ask_thread(Verb::ThreadDelete { agent_id: id }, cx);
            }
        }
        self.close_overlay(window, cx);
    }

    fn create_bot(&mut self, d: Draft, name: String, cx: &mut Context<Self>) {
        let id = agents::bots::new_id();
        let bot = d.host.as_deref().map_or(id.clone(), |h| hosts::session::tag(h, &id));
        let new = NewBot {
            name,
            purpose: self.bots.fields.text.read(cx).value().trim().to_string(),
            project: d.project,
            provider: d.provider.into(),
            access: d.access,
            ..NewBot::default()
        };
        let sent = self.outbox.bot(&bot, Verb::Create(new));
        let offline = i18n::tf("{} is offline", &[&self.bot_host_name(&bot)]);
        if let Some(Dialog::New(d)) = &mut self.bots.dialog {
            d.error = (!sent).then_some(offline);
        }
        self.bots.creating = sent.then_some(bot);
        cx.notify();
    }

    /// The menu of the dialog's `field`.
    pub(super) fn pick_rows(&self, field: Field, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(dialog) = self.bots.dialog.clone() else { return Vec::new() };
        let set = |row: Stateful<Div>, set: Box<dyn Fn(&mut Dialog)>, cx: &mut Context<Self>| {
            row.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.bots.menu = None;
                this.bots.dialog.iter_mut().for_each(&set);
                cx.notify();
            }))
            .into_any_element()
        };
        match (dialog, field) {
            (Dialog::New(d), Field::Computer) => self
                .bot_computers()
                .into_iter()
                .enumerate()
                .map(|(i, host)| {
                    let space = Space::on(host.as_deref());
                    let row = ui::menu_pick(("bot-computer", i), icon(self.space_glyph(&space), 14., TEXT_2), &self.space_name(&space), d.host == host);
                    let pick = move |dialog: &mut Dialog| {
                        if let Dialog::New(d) = dialog
                            && d.host != host
                        {
                            (d.host, d.project) = (host.clone(), String::new());
                        }
                    };
                    set(row, Box::new(pick), cx)
                })
                .collect(),
            (Dialog::New(d), Field::Project) => self.project_choices(
                d.host.as_deref(),
                &d.project,
                |this, project, _| {
                    if let Some(Dialog::New(d)) = &mut this.bots.dialog {
                        d.project = project;
                    }
                },
                cx,
            ),
            (Dialog::New(d), Field::Agent) => AGENTS
                .into_iter()
                .enumerate()
                .map(|(i, p)| {
                    let row = ui::menu_pick(("bot-new-agent", i), provider_icon(p, 14., TEXT_2), &self.agent_name(p), d.provider == p);
                    let pick = move |dialog: &mut Dialog| {
                        if let Dialog::New(d) = dialog {
                            d.provider = p;
                        }
                    };
                    set(row, Box::new(pick), cx)
                })
                .collect(),
            (Dialog::New(d), Field::Access) => {
                let pick = std::rc::Rc::new(|this: &mut Self, access: String, cx: &mut Context<Self>| {
                    this.bots.menu = None;
                    if let Some(Dialog::New(d)) = &mut this.bots.dialog {
                        d.access = access;
                    }
                    cx.notify();
                });
                access_rows("bot-new-access", switch_choices(), &d.access, pick, cx)
            }
            (Dialog::Automation { when, .. }, Field::When) => {
                let kept = matches!(when, When::Kept(_)).then(|| when.clone());
                kept.into_iter()
                    .chain(WHENS)
                    .enumerate()
                    .map(|(i, w)| {
                        let row = ui::menu_pick_text(("bot-when", i), &w.label(), w == when);
                        let pick = move |dialog: &mut Dialog| {
                            if let Dialog::Automation { when, .. } = dialog {
                                *when = w.clone();
                            }
                        };
                        set(row, Box::new(pick), cx)
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The computers whose pocketd keeps bots.
    fn bot_computers(&self) -> Vec<Option<String>> {
        self.machine_order()
            .iter()
            .map(|s| s.host().map(str::to_string))
            .filter(|h| self.agents.bots.listed(h.as_deref().unwrap_or_default()) && self.machine_reach(h.as_deref()) == project::start::Reach::Online)
            .collect()
    }

    fn picker(&self, field: Field, lead: impl IntoElement, shown: String, cx: &mut Context<Self>) -> Div {
        let button = ui::field_box()
            .id(SharedString::from(format!("bot-pick-{field:?}")))
            .w_full()
            .cursor_pointer()
            .text_size(px(13.))
            .child(lead)
            .child(div().flex_1().min_w_0().truncate().child(shown))
            .child(icon("chevron-down", 13., TEXT_3));
        self.hang_bot_menu(Menu::Pick(field), button, 42., false, cx).w_full()
    }

    fn name_box(&self) -> Div {
        ui::field_box().child(div().flex_1().min_w_0().child(Input::new(&self.bots.fields.name).appearance(false).p_0().text_size(px(13.5))))
    }

    fn text_box(&self) -> Div {
        let field = Textarea::new(&self.bots.fields.text).appearance(false).text_size(px(13.5)).line_height(px(20.));
        ui::field_box().h_auto().min_h(px(76.)).px(px(2.)).py(px(2.)).items_start().child(div().flex_1().min_w_0().child(field))
    }

    fn dialog_close(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        ui::icon_button("bot-dialog-close", "x").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx)))
    }

    /// Cancel, and the button that does what the dialog is for.
    fn dialog_buttons(&self, label: &str, variant: ui::Variant, cx: &mut Context<Self>) -> [Stateful<Div>; 2] {
        let cancel = ui::button("bot-dialog-cancel", ui::Variant::Ghost, None, i18n::t("Cancel"))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_overlay(window, cx)));
        let go = ui::button("bot-dialog-go", variant, None, i18n::t(label).to_string())
            .when(!self.bot_dialog_ready(cx), |b| b.opacity(0.4))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.submit_bot_dialog(window, cx)));
        [cancel, go]
    }

    pub(crate) fn bot_dialog_view(&mut self, cx: &mut Context<Self>) -> Div {
        let Some(dialog) = self.bots.dialog.clone() else { return div() };
        let failed = |error: Option<String>| error.map(|e| div().text_size(px(12.5)).line_height(px(18.)).text_color(FAILED_TEXT).child(e).into_any_element());
        match dialog {
            Dialog::New(d) => {
                let project = if d.project.is_empty() { i18n::t("None").to_string() } else { self.repo_name(&d.project) };
                let space = Space::on(d.host.as_deref());
                let computer = self.picker(Field::Computer, icon(self.space_glyph(&space), 14., TEXT_2), self.space_name(&space), cx);
                let project = self.picker(Field::Project, icon("folder", 14., TEXT_2), project, cx);
                let agent = self.picker(Field::Agent, provider_icon(d.provider, 14., TEXT_2), self.agent_name(d.provider), cx);
                let access = self.picker(Field::Access, icon("shield", 14., TEXT_2), access_shown(&d.access, "").to_string(), cx);
                let pair = |a: Div, b: Div| div().flex().gap(px(12.)).child(a.flex_1().min_w_0()).child(b.flex_1().min_w_0()).into_any_element();
                let making = self.bots.creating.is_some();
                let mut body = vec![
                    div().flex().justify_center().py(px(4.)).child(mascot(STILL, 84.)).into_any_element(),
                    field("Name", self.name_box(), None).into_any_element(),
                    field("What is it for?", self.text_box(), Some("This starts its soul. You can change it later.")).into_any_element(),
                    pair(field("Computer", computer, None), field("Project", project, None)),
                    pair(field("Agent", agent, None), field("Access", access, None)),
                ];
                body.extend(failed(d.error));
                body.push(footer(None, self.dialog_buttons(if making { "Creating…" } else { "Create" }, ui::Variant::Primary, cx)));
                ui::modal("New bot", WIDE, 70., self.dialog_close(cx), body)
            }
            Dialog::Automation { bot, was, when, error } => {
                let picker = self.picker(Field::When, icon("clock", 14., TEXT_2), when.label(), cx);
                let time = when.takes_time().then(|| {
                    let field = Input::new(&self.bots.fields.time).appearance(false).p_0().text_size(px(13.5));
                    ui::field_box().w(px(96.)).flex_none().child(div().flex_1().child(field))
                });
                let name = self.agents.bots.get(&bot).map(|b| b.name.clone()).unwrap_or_default();
                let hint = i18n::tf("For {}. You can also just ask for it in the chat.", &[&name]);
                let mut body = Vec::new();
                if was.is_none() {
                    body.push(div().mt(px(-10.)).text_size(px(12.5)).text_color(TEXT_3).child(hint).into_any_element());
                }
                body.extend([
                    field("Name", self.name_box(), None).into_any_element(),
                    field("When", div().flex().gap(px(8.)).child(picker.flex_1().min_w_0()).children(time), None).into_any_element(),
                    field("Do", self.text_box(), None).into_any_element(),
                ]);
                body.extend(was.as_ref().and_then(|a| self.automation_runs(&a.id, cx)).map(|r| field("Last runs", r, None).into_any_element()));
                body.extend(failed(error));
                let extra = was.as_ref().map(|a| self.automation_actions(&bot, &a.id, cx));
                body.push(footer(extra, self.dialog_buttons(if was.is_some() { "Save" } else { "Turn on" }, ui::Variant::Primary, cx)));
                ui::modal(if was.is_some() { "Edit automation" } else { "New automation" }, WIDE, 90., self.dialog_close(cx), body)
            }
            Dialog::Folder { id, color, .. } => {
                let swatches = COLORS.into_iter().enumerate().map(|(i, c)| {
                    div()
                        .id(("folder-color", i))
                        .size(px(30.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .when(c == color, |d| d.border(px(1.5)).border_color(TEXT))
                        .child(ui::swatch(c, 22., 11.))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if let Some(Dialog::Folder { color, .. }) = &mut this.bots.dialog {
                                *color = c;
                            }
                            cx.notify();
                        }))
                });
                let body = vec![
                    field("Name", self.name_box(), None).into_any_element(),
                    div().flex().gap(px(10.)).children(swatches).into_any_element(),
                    footer(None, self.dialog_buttons(if id.is_some() { "Save" } else { "Create" }, ui::Variant::Primary, cx)),
                ];
                ui::modal(if id.is_some() { "Folder" } else { "New folder" }, NARROW, 120., self.dialog_close(cx), body)
            }
            Dialog::Rename(_) => {
                let body = vec![self.name_box().into_any_element(), footer(None, self.dialog_buttons("Rename", ui::Variant::Primary, cx))];
                ui::modal("Rename thread", NARROW, 120., self.dialog_close(cx), body)
            }
            Dialog::Delete(id) => {
                let name = self.agents.bots.get(&id).map(|b| b.name.clone()).unwrap_or_default();
                let text = i18n::t("Its chat, threads, memory and automations go. Branches and pull requests stay.");
                ui::dialog(&i18n::tf("Delete {}?", &[&name]), [warning(text)], self.dialog_buttons("Delete", ui::Variant::Danger, cx))
            }
            Dialog::DeleteThread(_) => ui::dialog(
                "Delete this thread?",
                [warning(i18n::t("Its chat goes. Its branch and pull request stay."))],
                self.dialog_buttons("Delete", ui::Variant::Danger, cx),
            ),
        }
    }

    fn automation_actions(&self, bot: &str, id: &str, cx: &mut Context<Self>) -> Div {
        let act = |run: bool| {
            let (bot, id) = (bot.to_string(), id.to_string());
            move |this: &mut Self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                if let Some(outbox) = this.outbox.of_agent(&bot) {
                    if run { outbox.automation_run(&id) } else { outbox.automation_delete(&id) }
                }
                this.close_overlay(window, cx);
            }
        };
        let delete = ui::button("bot-auto-delete", ui::Variant::Ghost, None, i18n::t("Delete")).on_click(cx.listener(act(false)));
        let run = ui::button("bot-auto-run", ui::Variant::Ghost, Some("play"), i18n::t("Run now")).on_click(cx.listener(act(true)));
        div().flex().gap(px(4.)).child(delete).child(run)
    }
}

fn field(label: &str, body: impl IntoElement, hint: Option<&str>) -> Div {
    let hint = hint.map(|h| div().text_size(px(12.)).text_color(TEXT_3).child(i18n::t(h).to_string()));
    div().flex().flex_col().gap(px(7.)).child(ui::field_label(i18n::t(label).to_string())).child(body).children(hint)
}

fn footer(extra: Option<Div>, buttons: [Stateful<Div>; 2]) -> AnyElement {
    div().pt(px(4.)).flex().items_center().children(extra).child(div().flex_1()).child(div().flex().gap(px(8.)).children(buttons)).into_any_element()
}

fn warning(text: &str) -> AnyElement {
    div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT_2).child(text.to_string()).into_any_element()
}
