//! Agent and access: what the bot runs on and where, how freely it acts, and the projects, commands and folders it
//! keeps to.

use super::logic::{self, Group, Known};
use super::{Menu, STACKED, failed_line, line, part, record, save_key, save_of, setting};
use crate::bots::keys::choices;
use crate::bots::soul::settings::{ACCESSES, Change, Choice, Computer, Harness, acp_hint, computers, may_start, patch};
use crate::bots::tasks::ids::{host_id, segment};
use crate::bots::tasks::{off, small};
use crate::bots::{LIST_WAIT, waited_too_long};
use crate::composer::model_menu::listed_name;
use crate::desktop::Desktop;
use crate::modals::bot_fields::Choices;
use crate::modals::focus::{filled_stop, stop};
use crate::models::{effort_label, model_options};
use crate::pick_menu::pick_list;
use crate::util::basename;
use agents::bots::{BotInfo, BotPatch};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Instant;
use theme::*;
use ui::Variant;

/// A word at the end of a choice: how a computer is linked, or why an agent can't be picked.
fn aside(text: &'static str) -> Div {
    div().flex_none().text_size(px(12.)).text_color(TEXT_2).child(text)
}

/// A thing listed under a part, in full, with Remove beside its first line.
fn listed(id: SharedString, text: &str, mono: bool, remove: Stateful<Div>) -> Stateful<Div> {
    let (size, line) = if mono { (12., 17.) } else { (13., 19.) };
    let name = div().flex_1().min_w_0().my(px((26. - line) / 2.)).text_size(px(size)).line_height(px(line)).text_color(TEXT);
    let name = name.when(mono, |d| d.font_family(MONO)).child(text.to_string());
    div().id(id).min_h(px(36.)).py(px(5.)).pl(px(10.)).pr(px(4.)).flex().items_start().gap(px(8.)).child(name).child(remove.flex_none())
}

/// What `path` is called among `all`: its folder's name, after as much of the way to it as tells it from its namesakes.
fn told_apart(path: &str, all: &[String]) -> String {
    let tail = |p: &str, n: usize| {
        let parts: Vec<&str> = p.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
        parts[parts.len().saturating_sub(n)..].join("/")
    };
    let most = path.split(['/', '\\']).count();
    let mut names = (1..=most).map(|n| (n, tail(path, n)));
    names.find(|(n, name)| all.iter().all(|o| o == path || tail(o, *n) != *name)).map_or_else(|| path.to_string(), |(_, name)| name)
}

impl Desktop {
    /// What a bot may be set to here: the computers and the agents on them.
    pub(crate) fn bot_choices(&self) -> Choices {
        let of = |list: &[agents::providers::ProviderInfo]| {
            agents::providers::IDS.into_iter().filter_map(|id| list.iter().find(|p| p.id == id).map(|p| Harness::of(id, p))).collect()
        };
        Choices {
            computers: self.bot_computers(),
            remote: self.agents.host_providers.iter().map(|(host, list)| (host.clone(), of(list))).collect(),
            harnesses: agents::providers::IDS.into_iter().map(|id| Harness::of(id, self.agents.provider_info(id))).collect(),
        }
    }

    fn agents_known(&self, bot: &BotInfo) -> Known {
        let said = self.agents.host_providers.contains_key(&bot.host);
        let late = waited_too_long(self.bot_screens.manage.agents.since, Instant::now());
        Known::of(!bot.host.is_empty(), self.bot_reachable(bot), said, late)
    }

    /// Asks the bot's linked computer which agents it has: nothing else does once it is set up.
    pub(super) fn read_bot_agents(&mut self, bot: &BotInfo, cx: &mut Context<Self>) {
        let waits = (!bot.host.is_empty() && self.bot_reachable(bot)).then_some(bot.host.as_str());
        let asked = &mut self.bot_screens.manage.agents;
        if asked.wait_on(waits, Instant::now()) {
            cx.spawn(async |this, cx| {
                cx.background_executor().timer(LIST_WAIT).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        asked.send(|host| self.outbox.host_providers_fresh(host));
    }

    /// Why the agents on the bot's computer can't be listed.
    fn agents_missing(&self, bot: &BotInfo, retry: &'static str, cx: &mut Context<Self>) -> Option<Div> {
        match self.agents_known(bot) {
            Known::Listed => None,
            Known::Loading => Some(line("Loading agents…")),
            Known::Away => {
                let host = if self.bot_screens.writes.down() { "" } else { &bot.host };
                Some(self.offline_line(host).px(px(10.)).py(px(6.)))
            }
            Known::Failed => {
                let again = cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.bot_screens.manage.agents = Default::default();
                    cx.notify();
                });
                Some(failed_line("Couldn’t load agents.", small(retry, Variant::Secondary, None, "Retry").on_click(again)))
            }
        }
    }

    fn bot_computers(&self) -> Vec<Choice> {
        let hosts = &self.fleet.hosts;
        computers(channel::this_machine!(), hosts.list.iter().map(|h| (Computer { id: h.id.clone(), name: self.host_name(&h.id) }, hosts.links.get(&h.id))))
    }

    /// What the bot may do without asking, as its agent there really runs it.
    pub(super) fn effective_access(&self, bot: &BotInfo) -> &'static str {
        match self.bot_choices().available(&bot.host).iter().find(|h| h.id == bot.harness()) {
            Some(h) if !h.installed => "Not installed",
            Some(h) if h.ask_only => "Ask",
            _ => ACCESSES.iter().find(|(wire, _)| *wire == bot.access).map_or("Ask", |(_, name)| *name),
        }
    }

    fn bot_run_model<'a>(&'a self, bot: &'a BotInfo) -> &'a str {
        let agent = bot.harness();
        let model = if bot.model.is_empty() && !bot.terminal_id.is_empty() {
            self.agents.in_terminal(&bot.terminal_id).filter(|a| a.provider == agent).and_then(|a| a.model.as_deref()).unwrap_or_default()
        } else {
            &bot.model
        };
        self.listed_model(agent, model).map_or(model, |m| m.value.as_str())
    }

    /// Changes the model or the effort, of the chat under way too; each model keeps the effort last used with it.
    fn change_bot_run(&mut self, id: &str, change: Change, cx: &mut Context<Self>) {
        let Some(bot) = self.agents.bots.bot(id) else { return };
        let Some(mut patch) = patch(bot, change) else { return };
        let agent = bot.harness();
        let current = self.bot_run_model(bot).to_owned();
        if let Some(model) = &patch.model {
            let key = |m: String| (id.to_string(), agent.to_string(), m);
            let levels = self.efforts_on(agent, model);
            let saved = &mut self.bot_screens.efforts;
            saved.insert(key(current.clone()), bot.effort.clone());
            let effort = saved.get(&key(model.clone())).filter(|e| levels.contains(e)).cloned().unwrap_or_default();
            if effort != bot.effort {
                patch.effort = Some(effort);
            }
        }
        // Until its Home renews after an agent switch, the live chat still runs the old one.
        if self.agents.settings_offered()
            && let Some(chat) = self.live_chat(bot).filter(|c| self.agents.get(c).is_some_and(|a| a.provider == agent))
        {
            let model = patch.model.as_deref().unwrap_or_default();
            let target = patch.model.as_deref().unwrap_or(&current);
            let effort = patch.effort.as_deref().unwrap_or(&bot.effort);
            let effort = if effort.is_empty() { self.listed_model(agent, target).map_or("", |m| &m.default_effort) } else { effort };
            if !model.is_empty() || !effort.is_empty() {
                self.outbox.settings(&chat, model, effort);
            }
        }
        self.manage_save(id, Some(Group::Access), patch, cx);
    }

    fn change_access(&mut self, bot: &str, change: Change, cx: &mut Context<Self>) {
        self.bot_screens.menu = None;
        match change {
            Change::Model(_) | Change::Effort(_) => self.change_bot_run(bot, change, cx),
            change => {
                if let Some(patch) = self.agents.bots.bot(bot).and_then(|b| patch(b, change)) {
                    self.manage_save(bot, Some(Group::Access), patch, cx);
                }
            }
        }
        cx.notify();
    }

    /// Adds what was typed as a command, or as a folder, to the bot's list.
    pub(super) fn save_listed(&mut self, command: bool, cx: &mut Context<Self>) {
        let m = &self.bot_screens.manage;
        let Some(bot) = self.agents.bots.bot(&m.bot) else { return };
        let typed = if command { m.command.read(cx).value() } else { m.folder.read(cx).value() };
        let Some(next) = logic::with_new(if command { &bot.allow } else { &bot.folders }, &typed) else { return };
        let patch = if command { BotPatch { allow: Some(next), ..Default::default() } } else { BotPatch { folders: Some(next), ..Default::default() } };
        let (id, held, added) = (bot.id.clone(), bot.id.clone(), typed.trim().to_string());
        let write = save_of(&bot.id, Some(Group::Access), patch)
            .then(move |this, _, _| {
                if let Some(d) = this.bot_screens.manage.drafts.get_mut(&id) {
                    (if command { &mut d.command } else { &mut d.folder }).take_if(|now| *now == typed.as_ref());
                }
            })
            .landed(move |a| a.bots.bot(&held).is_some_and(|b| (if command { &b.allow } else { &b.folders }).contains(&added)));
        self.write_bot(write, cx);
    }

    fn picker(&self, menu: Menu, label: AnyElement, rows: impl FnOnce(&mut Context<Self>) -> Vec<AnyElement>, cx: &mut Context<Self>) -> Div {
        let open = self.bot_screens.menu == Some(menu);
        let trigger = div()
            .id(SharedString::from(format!("bot-pick-{menu:?}")))
            .max_w(px(260.))
            .h(px(32.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(8.))
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(TEXT)
            .when(open, |d| d.bg(FILL_2))
            .hover(|s| s.bg(FILL_2))
            .child(label)
            .child(icon("chevrons-up-down", 12., TEXT_2));
        let desktop = cx.weak_entity();
        let trigger = self.bot_screens.keys.opener(trigger, open, cx, move |_, cx| {
            _ = desktop.update(cx, |this, cx| {
                this.close_menus(cx);
                this.models.retry();
                this.bot_screens.menu = Some(menu);
                cx.notify();
            });
        });
        let list = open.then(|| {
            let shut = cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.bot_screens.menu = None;
                cx.notify();
            });
            let list =
                ui::pop(div().id("bot-pick-list").occlude().w(px(240.)).max_h(px(320.)).overflow_y_scroll().p(px(4.)).rounded(px(R_POPOVER)).flex().flex_col());
            let list = self.bot_screens.keys.menu("bot-pick", list.children(rows(cx)).on_mouse_down_out(shut));
            ui::dropdown_right(36., ui::menu_in("bot-pick-in", list))
        });
        div().relative().flex_none().child(trigger).children(list)
    }

    /// A choice that changes the bot when picked.
    fn choice(&self, row: Stateful<Div>, bot: &BotInfo, change: Change, cx: &mut Context<Self>) -> Stateful<Div> {
        let bot = bot.id.clone();
        let pick = cx.listener(move |this, _: &ClickEvent, _, cx| this.change_access(&bot, change.clone(), cx));
        self.bot_screens.writes.press("", stop(row), pick)
    }

    fn agent_row(&self, bot: &BotInfo, choices: &Choices, cx: &mut Context<Self>) -> Div {
        let agent = bot.harness();
        let label =
            div().min_w_0().flex().items_center().gap(px(6.)).child(provider_icon(agent, 14., TEXT)).child(div().truncate().child(provider_name(agent)));
        let offered: Vec<Harness> = choices.available(&bot.host).to_vec();
        let rows = |cx: &mut Context<Self>| {
            if let Some(why) = self.agents_missing(bot, "bot-agents-retry", cx) {
                return vec![why.into_any_element()];
            }
            if offered.is_empty() {
                return vec![ui::menu_label("No agents available").into_any_element()];
            }
            let row = |h: Harness| {
                let id = SharedString::from(format!("bot-agent-{}", h.id));
                let lead = provider_icon(h.id, 13., if h.pickable() { TEXT } else { TEXT_4 }).into_any_element();
                if h.pickable() {
                    return self
                        .choice(ui::menu_pick(id, lead, provider_name(h.id), h.id == agent), bot, Change::Harness(h.id.into()), cx)
                        .children(h.note().map(aside))
                        .into_any_element();
                }
                ui::menu_pick_inert(id, lead, provider_name(h.id), false).text_color(TEXT_4).children(h.note().map(aside)).into_any_element()
            };
            offered.into_iter().map(row).collect()
        };
        let note =
            acp_hint(agent).unwrap_or_else(|| "A change starts its next chat on the new agent. The chat so far, memory, skills and connectors stay.".into());
        setting("Agent", Some(note.into()), self.picker(Menu::Agent, label.into_any_element(), rows, cx))
    }

    fn computer_row(&self, bot: &BotInfo, choices: &Choices, cx: &mut Context<Self>) -> Div {
        let label = div().min_w_0().truncate().child(self.task_machine(&bot.host)).into_any_element();
        let rows = |cx: &mut Context<Self>| {
            let row = |c: &Choice| {
                let id = &c.computer.id;
                let lead = icon(if id.is_empty() { "laptop" } else { "server" }, 13., TEXT_2).into_any_element();
                self.choice(
                    ui::menu_pick(SharedString::from(format!("bot-computer-{}", host_id(id))), lead, &c.computer.name, *id == bot.host),
                    bot,
                    Change::Computer(id.clone()),
                    cx,
                )
                .children(c.state.map(aside))
                .into_any_element()
            };
            choices.computers.iter().map(row).collect()
        };
        setting("Computer", Some("Where it and its workers run.".into()), self.picker(Menu::Computer, label, rows, cx))
    }

    fn model_rows(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let agent = bot.harness();
        let current = self.bot_run_model(bot).to_string();
        let offered = self.offered_models(agent);
        let label = div().min_w_0().truncate().child(listed_name(&current, offered)).into_any_element();
        let default = (!offered.is_empty() && !offered.iter().any(|m| matches!(m.value.as_str(), "" | "default"))).then_some(("", "Agent default", ""));
        let choices: Vec<_> = default
            .into_iter()
            .chain(model_options(offered, &current))
            .map(|(value, name, _)| (value.to_string(), name.to_string(), value == current))
            .collect();
        let id = bot.id.clone();
        let (scroll, keys) = (self.bot_screens.manage.models.clone(), self.bot_screens.manage.model.clone());
        if self.bot_screens.menu != Some(Menu::Model) {
            keys.go(choices.iter().position(|(.., on)| *on).unwrap_or_default());
        }
        let rows = |cx: &mut Context<Self>| {
            if choices.is_empty() {
                return vec![ui::menu_label(if self.models.loading(agent) { "Loading models…" } else { "Agent default" }).into_any_element()];
            }
            let frame = div().h(px(32. * choices.len().min(9) as f32));
            let n = choices.len();
            let (at, reveal) = (keys.clone(), scroll.clone());
            let row = move |_: &mut Self, i: usize, cx: &mut Context<Self>| {
                let (value, name, on) = &choices[i];
                let (id, change) = (id.clone(), Change::Model(value.clone()));
                at.row(i, ui::menu_pick(("bot-model", i), div(), name, *on))
                    .w_full()
                    .on_click(cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| this.change_access(&id, change.clone(), cx)))
            };
            let list = pick_list("bot-models", n, &scroll, frame, |list| list.size_full(), row, cx);
            vec![keys.keys(list, n, move |i| reveal.scroll_to_item(i, ScrollStrategy::Nearest)).into_any_element()]
        };
        let model = setting("Model", None, self.picker(Menu::Model, label, rows, cx));
        let mut levels = self.efforts_on(agent, &current);
        levels.retain(|l| l != "default");
        if levels.is_empty() {
            return div().child(model);
        }
        let label = div().child(if bot.effort.is_empty() { "Default".to_string() } else { effort_label(&bot.effort) }).into_any_element();
        let rows = |cx: &mut Context<Self>| {
            let all = std::iter::once(String::new()).chain(levels).enumerate();
            all.map(|(i, level)| {
                let name = if level.is_empty() { "Default".to_string() } else { effort_label(&level) };
                self.choice(ui::menu_pick(("bot-effort", i), div(), &name, level == bot.effort), bot, Change::Effort(level), cx).into_any_element()
            })
            .collect()
        };
        div().child(model).child(setting("Effort", None, self.picker(Menu::Effort, label, rows, cx)))
    }

    fn permissions_row(&self, bot: &BotInfo, offered: &Choices, cx: &mut Context<Self>) -> Div {
        let here = offered.available(&bot.host).iter().find(|h| h.id == bot.harness());
        match here {
            Some(h) if !h.pickable() => setting("Permissions", None, aside(h.note().unwrap_or("Unavailable")).px(px(10.))),
            Some(h) if h.ask_only => setting("Permissions", Some(format!("{} bots run at Ask.", provider_name(h.id)).into()), aside("Runs at Ask").px(px(10.))),
            _ => {
                let id = bot.id.clone();
                let on = ACCESSES.iter().find(|(wire, _)| *wire == bot.access).map_or("ask", |a| a.0);
                let desktop = cx.weak_entity();
                let pick = move |wire: &&'static str, _: &mut Window, cx: &mut App| {
                    _ = desktop.update(cx, |this, cx| this.change_access(&id, Change::Access(wire.to_string()), cx));
                };
                setting("Permissions", None, div().flex_none().child(choices("bot-access", &ACCESSES, on, true, pick)))
            }
        }
    }

    fn worker_rows(&self, bot: &BotInfo, choices: &Choices, cx: &mut Context<Self>) -> Option<Div> {
        let offered: Vec<&Harness> = choices.available(&bot.host).iter().filter(|h| h.runs_bots).collect();
        if let Some(why) = self.agents_missing(bot, "bot-workers-retry", cx) {
            return Some(div().child(part("Workers it may start")).child(why));
        }
        if offered.is_empty() {
            return None;
        }
        let rows = offered.into_iter().map(|h| {
            let (id, agent, on) = (bot.id.clone(), h.id, may_start(bot, h.id));
            let change = cx.listener(move |this, _: &ClickEvent, _, cx| this.change_access(&id, Change::Worker(agent.into(), !on), cx));
            let switch = self.bot_screens.writes.press("", filled_stop(ui::switch(SharedString::from(format!("bot-worker-{}", h.id)), on)), change);
            let name = div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(13.))
                .text_color(TEXT)
                .child(provider_icon(h.id, 14., TEXT))
                .child(provider_name(h.id));
            div()
                .id(record(Group::Access, "worker-", h.id))
                .min_h(px(36.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(name)
                .children(h.note().map(aside))
                .child(switch)
        });
        Some(div().child(part("Workers it may start")).children(rows))
    }

    fn set_projects(bot: &str, projects: Vec<String>, cx: &mut Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let (desktop, bot) = (cx.weak_entity(), bot.to_string());
        move |_, _, cx| {
            let patch = BotPatch { projects: Some(projects.clone()), ..Default::default() };
            _ = desktop.update(cx, |d, cx| {
                d.bot_screens.menu = None;
                d.manage_save(&bot, Some(Group::Access), patch, cx);
            });
        }
    }

    fn bot_projects(&self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let (writes, key) = (&self.bot_screens.writes, save_key(&bot.id, Some(Group::Access), "projects"));
        let rows: Vec<_> = (bot.projects.iter().enumerate())
            .map(|(i, p)| {
                let rest = bot.projects.iter().filter(|o| *o != p).cloned().collect();
                let remove = small(("bot-project-remove", i), Variant::Ghost, None, "Remove");
                listed(
                    record(Group::Access, "project-", p),
                    &told_apart(p, &bot.projects),
                    false,
                    writes.press(&key, remove, Self::set_projects(&bot.id, rest, cx)),
                )
            })
            .collect();
        let open = self.bot_screens.menu == Some(Menu::Project);
        let (scroll, keys) = (self.bot_screens.manage.projects.clone(), self.bot_screens.manage.project.clone());
        if !open {
            keys.go(0);
        }
        let desktop = cx.weak_entity();
        let add = small("bot-project-add", Variant::Secondary, Some("plus"), "Add project").when(open, |b| b.bg(FILL_3));
        let add = self.bot_screens.keys.opener(add, open, cx, move |_, cx| {
            _ = desktop.update(cx, |this, cx| {
                this.close_menus(cx);
                this.bot_screens.menu = Some(Menu::Project);
                cx.notify();
            });
        });
        let list = open.then(|| {
            let others: Vec<String> = self.store.repos.keys().filter(|p| !bot.projects.contains(p)).cloned().collect();
            let n = others.len();
            let rows = if n == 0 {
                ui::menu_label("Every project is added").into_any_element()
            } else {
                let (at, reveal, bot) = (keys.clone(), scroll.clone(), bot.clone());
                let row = move |this: &mut Self, i: usize, cx: &mut Context<Self>| {
                    let p = &others[i];
                    let next = bot.projects.iter().cloned().chain([p.clone()]).collect();
                    let row = ui::menu_row(SharedString::from(format!("bot-project-{}", segment(p))), "folder", &basename(p), None);
                    this.bot_screens.writes.press(&key, at.row(i, row).w_full(), Self::set_projects(&bot.id, next, cx))
                };
                let list = pick_list("bot-projects-rows", n, &scroll, div().h(px(32. * n.min(9) as f32)), |list| list.size_full(), row, cx);
                keys.keys(list, n, move |i| reveal.scroll_to_item(i, ScrollStrategy::Nearest)).into_any_element()
            };
            let shut = cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.bot_screens.menu = None;
                cx.notify();
            });
            let list = ui::pop(div().id("bot-projects").occlude().w(px(240.)).p(px(4.)).rounded(px(R_POPOVER)).flex().flex_col());
            let list = self.bot_screens.keys.menu("bot-projects-list", list.child(rows).on_mouse_down_out(shut));
            ui::dropdown(32., ui::menu_in("bot-projects-in", list))
        });
        div()
            .child(part("Projects"))
            .when(rows.is_empty(), |d| d.child(line("No projects yet.")))
            .children(rows)
            .child(div().px(px(10.)).pt(px(4.)).flex().child(div().relative().child(add).children(list)))
    }

    /// The commands it runs without asking, or the folders its edits keep to: each with Remove, and a field for one more.
    fn listed_rows(&self, bot: &BotInfo, command: bool, cx: &mut Context<Self>) -> Div {
        let m = &self.bot_screens.manage;
        let (name, empty, add, list, input) = if command {
            ("Allowed commands", "None yet. “Always allow” on a request adds one.", "Add command", &bot.allow, &m.command)
        } else {
            ("Folders", "All of its projects. Edits outside the folders listed here are flagged for review.", "Add folder", &bot.folders, &m.folder)
        };
        let key = if command { "command" } else { "folder" };
        let (writes, saves) = (&self.bot_screens.writes, save_key(&bot.id, Some(Group::Access), if command { "allow" } else { "folders" }));
        let rows: Vec<_> = (list.iter().enumerate())
            .map(|(i, text)| {
                let rest: Vec<String> = list.iter().filter(|o| *o != text).cloned().collect();
                let id = bot.id.clone();
                let remove = small(SharedString::from(format!("bot-{key}-remove-{i}")), Variant::Ghost, None, "Remove");
                let press = cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let rest = Some(rest.clone());
                    let patch = if command { BotPatch { allow: rest, ..Default::default() } } else { BotPatch { folders: rest, ..Default::default() } };
                    this.manage_save(&id, Some(Group::Access), patch, cx);
                });
                listed(record(Group::Access, &format!("{key}-"), &i.to_string()), text, true, writes.press(&saves, remove, press))
            })
            .collect();
        let ready = logic::with_new(list, &input.read(cx).value()).is_some();
        let add = small(SharedString::from(format!("bot-{key}-add")), Variant::Secondary, None, add);
        let press = cx.listener(move |this, _: &ClickEvent, _, cx| this.save_listed(command, cx));
        let add = if ready { writes.press(&saves, add, press) } else { off(add) };
        let field = ui::field_box()
            .id(SharedString::from(format!("field-{key}")))
            .h(px(32.))
            .px(px(10.))
            .flex()
            .items_center()
            .child(Input::new(input).appearance(false).p_0().text_size(px(12.)).font_family(MONO));
        let entry = div().px(px(10.)).pt(px(4.)).flex().gap(px(8.));
        let entry = if self.home_width() < STACKED {
            entry.flex_col().child(field).child(div().flex().justify_end().child(add))
        } else {
            entry.items_center().child(field.flex_1().min_w_0()).child(add)
        };
        div().child(part(name)).when(rows.is_empty(), |d| d.child(line(empty))).children(rows).child(entry)
    }

    pub(super) fn manage_access(&mut self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        self.load_models_of(bot.harness(), cx);
        let choices = self.bot_choices();
        div()
            .child(self.agent_row(bot, &choices, cx))
            .child(self.computer_row(bot, &choices, cx))
            .child(self.model_rows(bot, cx))
            .child(self.permissions_row(bot, &choices, cx))
            .children(self.worker_rows(bot, &choices, cx))
            .child(self.bot_projects(bot, cx))
            .child(self.listed_rows(bot, true, cx))
            .child(self.listed_rows(bot, false, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::told_apart;

    #[test]
    fn folders_of_one_name_are_told_apart_by_what_they_are_in() {
        let all: Vec<String> = ["/work/shop/web", "/work/blog/web", "/work/tools", "/web"].map(str::to_string).to_vec();
        assert_eq!(all.iter().map(|p| told_apart(p, &all)).collect::<Vec<_>>(), ["shop/web", "blog/web", "tools", "web"]);
    }
}
