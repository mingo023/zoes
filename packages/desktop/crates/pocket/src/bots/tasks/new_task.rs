//! The New task sheet: what a bot should do, which bot and where, and criteria and files when they help.

use super::Menu;
use super::page::{chip, note, off, small, text_box};
use super::sheets::{Sheet, cancel, in_a_row, sheet_frame};
use super::uploads::{Job, MOST, Upload, Uploads};
use crate::board::DraftFile;
use crate::bot_chat::attach::{MAX_BYTES, read_files};
use crate::bots::tab::Tab;
use crate::chat::composer::drop_zone;
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::modals::focus::{filled_stop, restore, stop};
use agents::Outbox;
use agents::bots::BotInfo;
use agents::bots::work::NewTask;
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashMap;
use store::prefs::bots::NewTaskDraft;
use theme::*;
use ui::{Mood, Variant};

const MOST_TEXT: usize = 8_000;
pub(super) const SHEET: &str = "task-sheet";

pub(super) struct NewForm {
    text: Entity<TextareaState>,
    criteria: Entity<TextareaState>,
    criteria_open: bool,
    pub(super) files: Uploads,
    removes: HashMap<usize, FocusHandle>,
    add: FocusHandle,
    scroll: ScrollHandle,
    tried: bool,
    /// The task was made, but the open sheet holds something newer than what it was made from.
    newer: bool,
    window: AnyWindowHandle,
}

impl NewForm {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let text = cx.new(|cx| TextareaState::new(window, cx).placeholder("Describe the result you want").auto_grow(3, 8));
        let criteria = cx.new(|cx| TextareaState::new(window, cx).placeholder("One check per line").auto_grow(2, 6));
        let kept = |this: &mut Desktop, _: Entity<TextareaState>, ev: &InputEvent, cx: &mut Context<Desktop>| {
            if matches!(ev, InputEvent::Change) {
                let f = &this.bot_screens.tasks.form;
                let (text, criteria) = (f.text.read(cx).value().to_string(), f.criteria.read(cx).value().to_string());
                let d = &mut this.store.bots.new_task;
                if (&d.text, &d.criteria) != (&text, &criteria) {
                    (d.text, d.criteria) = (text, criteria);
                    this.save_soon(cx);
                }
                cx.notify();
            }
        };
        let subs = vec![cx.subscribe(&text, kept), cx.subscribe(&criteria, kept)];
        (
            Self {
                text,
                criteria,
                criteria_open: false,
                files: Uploads::default(),
                removes: HashMap::new(),
                add: cx.focus_handle().tab_stop(true),
                scroll: ScrollHandle::new(),
                tried: false,
                newer: false,
                window: window.window_handle(),
            },
            subs,
        )
    }
}

fn checks(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

fn missing(bot: Option<&BotInfo>, project: &str, text: &str, criteria: usize) -> Option<&'static str> {
    if text.trim().is_empty() {
        return Some("Describe the task.");
    }
    if text.trim().len() > MOST_TEXT {
        return Some("Use up to 8,000 bytes for the description.");
    }
    let Some(bot) = bot else { return Some("Choose a bot.") };
    if project.is_empty() && !bot.projects.is_empty() {
        return Some("Choose a project.");
    }
    (criteria > MOST).then_some("Use up to 20 criteria.")
}

fn read(file: DraftFile) -> Result<(String, Vec<u8>), Upload> {
    let failed = |why: String| Upload::Failed { bot: String::new(), why };
    if let DraftFile::Path(path) = &file
        && std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES as u64)
    {
        return Err(Upload::TooBig);
    }
    read_files(vec![file]).map_err(failed)?.pop().ok_or_else(|| failed(String::new()))
}

/// A file name in two: what may be cut short, and the ending that stays.
fn stem_and_ending(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at) if at > 0 && name.len() - at <= 12 => name.split_at(at),
        _ => (name, ""),
    }
}

/// The draft is still the task `new` asked `bot` for: nothing in it has changed since.
fn asks(d: &NewTaskDraft, files: &Uploads, bot: &str, new: &NewTask) -> bool {
    let same = d.bot == bot && d.project == new.project && d.text.trim() == new.text && checks(&d.criteria) == new.criteria;
    same && files.ready(bot).as_ref() == Some(&new.file_ids)
}

/// A suggestion's task opens only over the page it was asked on.
fn asked_from(bot: &str, on_screen: Option<(String, Tab)>) -> bool {
    on_screen.is_some_and(|(b, tab)| b == bot && tab == Tab::Manage)
}

fn project_for(bot: &BotInfo, wanted: &str) -> String {
    if bot.projects.iter().any(|p| p == wanted) { wanted.to_string() } else { bot.projects.first().cloned().unwrap_or_default() }
}

impl NewForm {
    /// pocketd's answers come without a window.
    pub(super) fn in_window(&self, cx: &mut Context<Desktop>, f: impl FnOnce(&mut Desktop, &mut Window, &mut Context<Desktop>) + 'static) {
        let (this, handle) = (cx.weak_entity(), self.window);
        cx.defer(move |cx| _ = handle.update(cx, |_, window, cx| this.update(cx, |d, cx| f(d, window, cx))));
    }
}

impl Desktop {
    pub(crate) fn open_new_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tasks_available() {
            return;
        }
        if self.agents.bots.bots.is_empty() {
            return self.open_new_bot_in(None, window, cx);
        }
        let shown = match self.bot_screens.tasks.filter.bots.first() {
            Some(bot) => Some(bot.clone()),
            None if !self.on_tasks() => self.shown_bot().map(|b| b.id),
            None => None,
        };
        let d = &mut self.store.bots.new_task;
        let started = !d.text.trim().is_empty();
        let known = |id: &String| self.agents.bots.bot(id).is_some();
        let bot = Some(d.bot.clone())
            .filter(|b| started && known(b))
            .or(shown)
            .or_else(|| Some(d.bot.clone()).filter(known))
            .or_else(|| self.agents.bots.bots.first().map(|b| b.id.clone()));
        if let Some(b) = bot.and_then(|id| self.agents.bots.bot(&id)) {
            (d.project, d.bot) = (project_for(b, &d.project), b.id.clone());
        }
        let (text, criteria) = (d.text.clone(), d.criteria.clone());
        if self.agents.work.creating.as_ref().is_some_and(|c| c.made.is_some()) {
            self.agents.work.creating = None;
        }
        let f = &mut self.bot_screens.tasks.form;
        (f.tried, f.newer, f.criteria_open) = (false, false, !criteria.is_empty());
        f.criteria.update(cx, |s, cx| restore(s, criteria, window, cx));
        f.text.update(cx, |s, cx| {
            restore(s, text, window, cx);
            s.focus(window, cx);
        });
        self.bot_screens.tasks.sheet = Some(Sheet::New);
        self.check_new_host();
        self.send_new_files(cx);
        self.open(Overlay::BotTask, window, cx);
    }

    /// Opens the sheet for `bot` on `text`, which goes after what an unsent draft already asks for.
    pub(crate) fn open_new_task_with(&mut self, bot: &str, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.store.bots.new_task;
        d.text = if d.text.trim().is_empty() { text } else { format!("{}\n\n{text}", d.text.trim_end()) };
        d.bot = bot.into();
        self.save_soon(cx);
        self.open_new_task(window, cx);
    }

    fn choose_new_task(&mut self, bot: Option<String>, project: Option<String>, cx: &mut Context<Self>) {
        self.bot_screens.tasks.menu = None;
        let d = &mut self.store.bots.new_task;
        if let Some(b) = bot.and_then(|id| self.agents.bots.bot(&id)) {
            (d.project, d.bot) = (project_for(b, &d.project), b.id.clone());
        }
        if let Some(project) = project {
            d.project = project;
        }
        self.save_soon(cx);
        self.check_new_host();
        self.send_new_files(cx);
        cx.notify();
    }

    /// Asks how the chosen bot's linked computer is doing, whatever the list shows.
    fn check_new_host(&mut self) {
        if let Some(b) = self.agents.bots.bot(&self.store.bots.new_task.bot).filter(|b| !b.host.is_empty()) {
            self.agents.work.write_for(&self.outbox.local, &b.id);
        }
    }

    fn pick_new_files(&mut self, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: None });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = asked.await else { return };
            this.update(cx, |d, cx| {
                d.add_new_files(paths, cx);
            })
            .ok();
        })
        .detach();
    }

    fn add_new_files(&mut self, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        let f = &mut self.bot_screens.tasks.form;
        f.files.add(paths.into_iter().map(DraftFile::Path));
        for file in &f.files.files {
            f.removes.entry(file.key).or_insert_with(|| cx.focus_handle().tab_stop(true));
        }
        f.scroll.scroll_to_bottom();
        self.send_new_files(cx);
    }

    fn remove_new_file(&mut self, key: usize, window: &mut Window, cx: &mut Context<Self>) {
        let f = &mut self.bot_screens.tasks.form;
        let next = f.files.beside(key).and_then(|k| f.removes.get(&k)).unwrap_or(&f.add);
        window.focus(next, cx);
        f.files.remove(key);
        f.removes.remove(&key);
        cx.notify();
    }

    fn send_new_files(&mut self, cx: &mut Context<Self>) {
        let bot = self.store.bots.new_task.bot.clone();
        if bot.is_empty() {
            return;
        }
        for job in self.bot_screens.tasks.form.files.start(&bot) {
            self.send_new_file(job, bot.clone(), cx);
        }
        cx.notify();
    }

    fn send_new_file(&mut self, job: Job, bot: String, cx: &mut Context<Self>) {
        let file = job.file.clone();
        let read = cx.background_spawn(async move { read(file) });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |d, cx| {
                let files = &mut d.bot_screens.tasks.form.files;
                if !files.wants(&job) {
                    return;
                }
                let made = match read {
                    Ok((name, bytes)) => {
                        let id = Outbox::bot_file_id();
                        Ok((d.outbox.local.bot_attachment_put(&bot, &id, &name, &bytes), id))
                    }
                    Err(Upload::Failed { why, .. }) => Err(Upload::Failed { bot: bot.clone(), why }),
                    Err(state) => Err(state),
                };
                files.handed(&job, &bot, made);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn new_file_answered(&mut self, request: &str, error: Option<&agents::bots::BotError>, cx: &mut Context<Self>) -> bool {
        let took = self.bot_screens.tasks.form.files.answered(request, error.map(|e| e.message.trim()));
        if took {
            cx.notify();
        }
        took
    }

    fn create_task(&mut self, cx: &mut Context<Self>) {
        if self.agents.work.being_made() {
            return;
        }
        let d = self.store.bots.new_task.clone();
        self.bot_screens.tasks.form.tried = true;
        self.bot_screens.tasks.form.newer = false;
        let criteria = checks(&d.criteria);
        let bot = self.agents.bots.bot(&d.bot);
        let fits = missing(bot, &d.project, &d.text, criteria.len()).is_none() && bot.is_some_and(|b| self.host_unready(&b.host).is_none());
        if let Some(file_ids) = self.bot_screens.tasks.form.files.ready(&d.bot).filter(|_| fits) {
            let work = &mut self.agents.work;
            let new = NewTask { project: d.project, text: d.text.trim().into(), criteria, file_ids, suggestion_id: String::new() };
            match &work.creating {
                Some(c) if c.failed.is_some() && c.bot == d.bot && c.new == new => work.retry_create(&self.outbox.local),
                _ => work.create(&self.outbox.local, &d.bot, new),
            }
        }
        cx.notify();
    }

    pub(super) fn show_created(&mut self, cx: &mut Context<Self>) {
        if self.agents.work.creating.as_ref().is_some_and(|c| c.made.is_some()) {
            self.bot_screens.tasks.form.in_window(cx, |d, window, cx| d.settle_created(window, cx));
        }
    }

    fn settle_created(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.agents.work.creating.as_ref().and_then(|c| c.made.clone()) else { return };
        let Some(made) = self.agents.work.creating.take() else { return };
        if !made.new.suggestion_id.is_empty() {
            if self.overlay.is_none() && asked_from(&made.bot, self.bot_on_screen()) {
                self.open_task_from_chat(key, window, cx);
            }
            return cx.notify();
        }
        let shown = self.overlay == Some(Overlay::BotTask) && matches!(self.bot_screens.tasks.sheet, Some(Sheet::New));
        let (d, f) = (&mut self.store.bots.new_task, &mut self.bot_screens.tasks.form);
        if !asks(d, &f.files, &made.bot, &made.new) {
            f.newer = shown;
            return cx.notify();
        }
        (d.text, d.criteria) = Default::default();
        f.files = Uploads::default();
        self.save_soon(cx);
        if !shown {
            return;
        }
        self.bot_screens.tasks.sheet = None;
        self.open_task_at(key, window, cx);
    }

    pub(super) fn new_task_view(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let f = &self.bot_screens.tasks.form;
        let d = &self.store.bots.new_task;
        let bot = self.agents.bots.bot(&d.bot);
        let creating = self.agents.work.creating.as_ref().filter(|c| c.made.is_none());
        let busy = creating.is_some_and(|c| c.failed.is_none());
        let name = bot.map_or_else(|| "the bot".to_string(), |b| b.name.clone());
        let label = |text: String| div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(text);
        let field = |input: &Entity<TextareaState>, least: f32, cx: &App| {
            let focused = input.read(cx).focus_handle(cx).is_focused(window);
            text_box(input, least, if focused { ui::ring(ACCENT_RING, 2.) } else { ui::ring(SEPARATOR_STRONG, 1.) })
        };
        let ask = label(format!("What should {name} do?"));
        let ask = div().flex().flex_col().gap(px(6.)).child(ask).child(div().id("new-task-request").child(field(&f.text, 96., cx)));
        let bots: Vec<AnyElement> = self
            .agents
            .bots
            .bots
            .iter()
            .zip(self.named_bots())
            .map(|(b, (id, text))| {
                let look = ui::Look::decode(&b.avatar);
                stop(ui::menu_pick(SharedString::from(format!("new-task-bot-{id}")), ui::mascot(look, 18., Mood::Idle), &text, id == d.bot))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.choose_new_task(Some(id.clone()), None, cx)))
                    .into_any_element()
            })
            .collect();
        let mut projects: Vec<AnyElement> = bot
            .into_iter()
            .flat_map(|b| b.projects.iter())
            .map(|p| {
                let path = p.clone();
                stop(ui::menu_pick(SharedString::from(format!("new-task-project-{p}")), icon("folder", 14., TEXT_2), &self.repo_name(p), *p == d.project))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.choose_new_task(None, Some(path.clone()), cx)))
                    .into_any_element()
            })
            .collect();
        let none = bot.filter(|_| projects.is_empty());
        if let Some(b) = none {
            let id = b.id.clone();
            let manage = small("new-task-manage", Variant::Secondary, None, "Manage").on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.bot_screens.tasks.menu = None;
                this.close_overlay(window, cx);
                this.return_to_bot(&id, Tab::Manage, window, cx);
            }));
            let said = note(format!("No projects available for {}.", b.name));
            projects.push(div().p(px(8.)).flex().flex_col().items_start().gap(px(8.)).child(said).child(manage).into_any_element());
        }
        let place =
            if d.project.is_empty() { if none.is_some() { "No project".to_string() } else { "Choose a project".into() } } else { self.repo_name(&d.project) };
        let roomy = window.viewport_size().width >= px(440.);
        let who = div()
            .flex()
            .when(!roomy, |d| d.flex_col())
            .gap(px(12.))
            .child(self.new_task_choice("Bot", Menu::NewBot, bot.map_or_else(|| "Choose a bot".to_string(), |b| b.name.clone()), bots, cx))
            .child(self.new_task_choice("Project", Menu::NewProject, place, projects, cx));
        let rows: Vec<Stateful<Div>> = f.files.files.iter().enumerate().map(|(i, _)| self.new_file_row(i, cx)).collect();
        let files = (!rows.is_empty()).then(|| div().flex().flex_col().children(rows));
        let machine = self.task_machine(bot.map_or("", |b| &b.host));
        let limits = label(format!("Upload to {machine} · Up to 20 files · 20\u{a0}MB\u{a0}each"));
        let uploading = f.files.ready(&d.bot).is_none();
        let criteria = f.criteria_open.then(|| {
            div().flex().flex_col().gap(px(6.)).child(label("Acceptance criteria".into())).child(div().id("new-task-criteria-field").child(field(
                &f.criteria,
                64.,
                cx,
            )))
        });
        let add = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                small("new-task-files", Variant::Secondary, Some("plus"), "Add files")
                    .track_focus(&f.add)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.pick_new_files(cx))),
            )
            .when(roomy, |d| d.child(label("or drop them here".into())))
            .child(div().flex_1())
            .when(!f.criteria_open, |d| {
                d.child(small("new-task-criteria", Variant::Secondary, Some("list-checks"), "Add criteria").on_click(cx.listener(
                    |this, _: &ClickEvent, window, cx| {
                        let f = &mut this.bot_screens.tasks.form;
                        f.criteria_open = true;
                        f.criteria.update(cx, |s, cx| s.focus(window, cx));
                        cx.notify();
                    },
                )))
            });
        let lacks = missing(bot, &d.project, &d.text, checks(&d.criteria).len());
        let told = lacks.filter(|m| f.tried || m.starts_with("Use"));
        let unready = bot.and_then(|b| Some((self.host_unready(&b.host)?, b.host.as_str())));
        let away = unready.is_some();
        let offline = unready.map(|(why, host)| {
            let retry = self.host_offline(host).then(|| self.host_retry_button("new-task-host-retry", host, cx));
            let why = div().flex_1().min_w_0().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_BODY).child(why);
            div().id("new-task-offline").flex().items_center().gap(px(8.)).child(why).children(retry)
        });
        let refused = creating.and_then(|c| c.failed.as_ref()).map(|why| format!("Couldn’t create the task. {}", why.message));
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(ask)
            .child(who)
            .children(criteria)
            .child(div().flex().flex_col().gap(px(6.)).child(add).child(limits).children(files))
            .children(told.map(|m| note(m).id("new-task-incomplete").text_color(FAILED_TEXT)))
            .children(refused.map(|m| note(m).id("new-task-failed").text_color(FAILED_TEXT)));
        let newer = f.newer.then(|| note("Task created. Your edits are in a new draft.").id("new-task-newer").text_color(TEXT_BODY));
        let go = filled_stop(ui::large(ui::button("new-task-create", Variant::Primary, None, if busy { "Creating…" } else { "Create task" })));
        let go =
            if busy || uploading || away || lacks.is_some() { off(go) } else { go.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.create_task(cx))) };
        let zone = drop_zone(cx.listener(|this, paths: &ExternalPaths, _, cx| this.add_new_files(paths.paths().to_vec(), cx)));
        // The title gives its place to what a drop would do; both stand in one slot, so nothing moves. A drag over a
        // group is only noticed by what can be pointed at, which a group of its own makes each label.
        let title = div().relative().child(div().group("task-sheet-title").group_drag_over::<ExternalPaths>(SHEET, |s| s.invisible()).child("New task")).child(
            div().absolute().inset_0().invisible().group("task-sheet-drop").group_drag_over::<ExternalPaths>(SHEET, |s| s.visible()).child("Drop files here"),
        );
        // Under the title, which stays in sight: the body has scrolled to the files that were taken.
        let over =
            f.files.over.then(|| label("Attach up to 20 files.".into()).id("new-task-files-over").font_weight(FontWeight::NORMAL).text_color(FAILED_TEXT));
        let title = div().flex().flex_col().gap(px(8.)).child(title).children(over);
        let state = div().id(if busy { "new-task-creating" } else { "new-task-send" }).child(go);
        let foot = div().flex().flex_col().gap(px(8.)).children(newer).children(offline).child(in_a_row(vec![cancel(cx), state]));
        sheet_frame(title.into_any_element(), 520., body, foot, Some((&f.scroll, zone)), window, cx)
    }

    fn new_file_row(&self, i: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let f = &self.bot_screens.tasks.form.files.files[i];
        let (key, name) = (f.key, SharedString::from(f.file.name()));
        let (id, state) = match &f.state {
            Upload::Sending { .. } => ("upload-sending", Some(("Uploading…".to_string(), TEXT_2))),
            Upload::Ready { .. } => ("upload-ready", None),
            Upload::Failed { why, .. } => ("upload-failed", Some((format!("Upload failed. {why}").trim_end().to_string(), FAILED_TEXT))),
            Upload::TooBig => ("upload-oversize", Some(("This file is over 20 MB.".to_string(), FAILED_TEXT))),
        };
        let retry = matches!(f.state, Upload::Failed { .. }).then(|| {
            small(("new-task-file-retry", i), Variant::Secondary, None, "Retry").flex_none().on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.bot_screens.tasks.form.files.retry(key);
                this.send_new_files(cx);
            }))
        });
        let (stem, ending) = stem_and_ending(&name);
        let short = div().flex().text_size(px(13.)).line_height(px(19.)).text_color(TEXT);
        let short = short.child(div().min_w_0().truncate().child(stem.to_string())).child(div().flex_none().child(ending.to_string()));
        let (tip, removes) = (name.clone(), SharedString::from(format!("Remove file {name}")));
        let said = div()
            .id(id)
            .flex_1()
            .min_w_0()
            .child(short)
            .children(state.map(|(said, ink)| div().text_size(px(12.)).line_height(px(17.)).text_color(ink).child(said)))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx));
        div()
            .id(("new-task-file", key))
            .min_h(px(44.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .when(i > 0, |d| d.border_t_1().border_color(SEPARATOR))
            .child(icon("file", 14., TEXT_2))
            .child(said)
            .children(retry)
            .child(
                small(("new-task-file-remove", i), Variant::Ghost, None, "Remove")
                    .flex_none()
                    .when_some(self.bot_screens.tasks.form.removes.get(&key), |b, f| b.track_focus(f))
                    .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(removes.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.remove_new_file(key, window, cx))),
            )
    }

    fn new_task_choice(&self, label: &'static str, which: Menu, text: String, rows: Vec<AnyElement>, cx: &mut Context<Self>) -> Div {
        let id = if which == Menu::NewBot { "new-task-bot" } else { "new-task-project" };
        let open = self.bot_screens.tasks.menu == Some(which.clone());
        let field = div()
            .id(id)
            .h(px(36.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .bg(SURFACE_SOLID)
            .shadow(vec![ui::ring(SEPARATOR_STRONG, 1.)])
            .text_size(px(14.))
            .text_color(TEXT)
            .cursor_pointer()
            .hover(|s| s.bg(FILL_1))
            .child(div().flex_1().min_w_0().truncate().child(text))
            .child(icon("chevron-down", 13., TEXT_2));
        let field = self.menu_opener(field, which, cx);
        let menu = open.then(|| ui::dropdown(40., self.task_menu("new-task-menu", 232., rows, cx)));
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(chip(label).font_weight(FontWeight::NORMAL))
            .child(div().relative().child(field).children(menu))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BotInfo, DraftFile, MAX_BYTES, NewTask, NewTaskDraft, Tab, Upload, Uploads, asked_from, asks, checks, missing, project_for, read, stem_and_ending,
    };

    fn bot(projects: &[&str]) -> BotInfo {
        BotInfo { projects: projects.iter().map(|p| p.to_string()).collect(), ..Default::default() }
    }

    #[test]
    fn a_long_file_name_keeps_its_ending() {
        assert_eq!(stem_and_ending("postcodes-and-areas.txt"), ("postcodes-and-areas", ".txt"));
        assert_eq!([stem_and_ending(".env"), stem_and_ending("Makefile")], [(".env", ""), ("Makefile", "")]);
    }

    #[test]
    fn a_task_needs_words_a_bot_and_one_of_its_projects() {
        let store = bot(&["/store"]);
        assert_eq!(missing(Some(&store), "/store", "  ", 0), Some("Describe the task."));
        assert_eq!(missing(None, "", "Fix it", 0), Some("Choose a bot."));
        assert_eq!(missing(Some(&store), "", "Fix it", 0), Some("Choose a project."));
        assert_eq!(missing(Some(&bot(&[])), "", "Fix it", 0), None);
        assert_eq!(missing(Some(&store), "/store", &"é".repeat(4_001), 0), Some("Use up to 8,000 bytes for the description."));
        assert_eq!(missing(Some(&store), "/store", "Fix it", 21), Some("Use up to 20 criteria."));
    }

    #[test]
    fn a_suggestions_task_opens_only_while_its_page_is_on_screen() {
        assert!(asked_from("b1", Some(("b1".into(), Tab::Manage))));
        assert!(!asked_from("b1", Some(("b1".into(), Tab::Chat))));
        assert!(!asked_from("b1", Some(("b2".into(), Tab::Manage))));
        assert!(!asked_from("b1", None));
    }

    #[test]
    fn a_draft_is_the_task_it_made_until_something_is_added_to_it() {
        let mut draft = NewTaskDraft { bot: "b1".into(), project: "/store".into(), text: "Fix it\n".into(), criteria: "Tests pass\n".into() };
        let made = NewTask { project: "/store".into(), text: "Fix it".into(), criteria: vec!["Tests pass".into()], ..Default::default() };
        let none = Uploads::default();
        assert!(asks(&draft, &none, "b1", &made));
        assert!(!asks(&NewTaskDraft { bot: "b2".into(), ..draft.clone() }, &none, "b1", &made));
        assert!(!asks(&NewTaskDraft { project: "/web".into(), ..draft.clone() }, &none, "b1", &made));
        assert!(!asks(&NewTaskDraft { criteria: String::new(), ..draft.clone() }, &none, "b1", &made));
        draft.text.push_str("\nAnd the footer");
        assert!(!asks(&draft, &none, "b1", &made));
    }

    #[test]
    fn a_file_added_or_removed_after_create_makes_it_another_draft() {
        let draft = NewTaskDraft { bot: "b1".into(), text: "Fix it".into(), ..Default::default() };
        let mut files = Uploads::default();
        let upload = |files: &mut Uploads, name: &str| {
            files.add([DraftFile::Path(name.into())]);
            let job = files.start("b1").remove(0);
            files.handed(&job, "b1", Ok((name.into(), format!("id-{name}"))));
        };
        upload(&mut files, "a.png");
        files.answered("a.png", None);
        let made = NewTask { text: "Fix it".into(), file_ids: files.ready("b1").unwrap(), ..Default::default() };
        assert!(asks(&draft, &files, "b1", &made));
        upload(&mut files, "b.png");
        assert!(!asks(&draft, &files, "b1", &made), "one still on its way");
        files.answered("b.png", None);
        assert!(!asks(&draft, &files, "b1", &made), "one more than was sent");
        files.remove(files.files[0].key);
        files.remove(files.files[0].key);
        assert!(!asks(&draft, &files, "b1", &made), "none left");
    }

    #[test]
    fn changing_the_bot_keeps_the_project_only_where_it_works() {
        assert_eq!(project_for(&bot(&["/a", "/b"]), "/b"), "/b");
        assert_eq!(project_for(&bot(&["/a"]), "/b"), "/a");
        assert_eq!(project_for(&bot(&[]), "/b"), "");
    }

    #[test]
    fn each_line_is_a_check() {
        assert_eq!(checks(" Loads fast \n\nNo flash\n"), ["Loads fast", "No flash"]);
    }

    #[test]
    fn a_file_of_exactly_the_limit_is_read_and_one_byte_more_is_not() {
        let of = |bytes: u64| {
            let path = std::env::temp_dir().join(format!("zoes-upload-{}-{bytes}", std::process::id()));
            std::fs::File::create(&path).unwrap().set_len(bytes).unwrap();
            let got = read(DraftFile::Path(path.clone()));
            std::fs::remove_file(path).unwrap();
            got
        };
        assert_eq!(of(MAX_BYTES as u64).map(|(_, bytes)| bytes.len()), Ok(MAX_BYTES));
        assert_eq!(of(MAX_BYTES as u64 + 1).err(), Some(Upload::TooBig));
    }
}
