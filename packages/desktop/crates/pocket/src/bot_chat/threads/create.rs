use super::{Desktop, Overlay};
use crate::bots::keys::Roving;
use crate::bots::tasks::{cancel, note, off, small, task_sheet};
use crate::bots::writes::Write;
use crate::modals::focus::filled_stop;
use agents::bots::BotInfo;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::ops::Range;
use theme::*;

const START: &str = "thread-start";
/// How tall a menu grows before it scrolls.
const MENU: f32 = 320.;

pub(super) struct Form {
    name: Entity<InputState>,
    brief: Entity<TextareaState>,
    _changes: [Subscription; 2],
    bot: String,
    project: String,
    picker: Option<bool>,
    rows: UniformListScrollHandle,
    keys: Roving,
    /// Names the thread, so a start asked for again after a drop is the same one; what was asked keeps it.
    task: String,
    asked: Option<Asked>,
    /// The thread pocketd took and hasn't shown yet.
    opening: Option<String>,
}

#[derive(Clone, PartialEq)]
struct Asked {
    bot: String,
    project: String,
    title: String,
    text: String,
}

impl Form {
    pub(super) fn picking(&self) -> bool {
        self.picker.is_some()
    }

    pub(super) fn shut(&mut self) {
        self.picker = None;
    }

    /// Takes what is asked for now, under a new name when that isn't what was asked before.
    fn ask(&mut self, asked: Asked) -> String {
        rename(&mut self.task, self.asked.as_ref(), &asked);
        self.asked = Some(asked);
        self.task.clone()
    }
}

fn rename(task: &mut String, before: Option<&Asked>, asked: &Asked) {
    if before.is_some_and(|b| b != asked) {
        *task = agents::Outbox::bot_file_id();
    }
}

/// Why `bot` can't take a thread now.
fn held_back(bot: &BotInfo, chat: bool) -> Option<String> {
    if bot.paused {
        return Some(format!("{} is paused. Wake it to start a thread.", bot.name));
    }
    (!chat).then(|| "Open this bot’s chat first".into())
}

/// The bots a thread can go to: one whose computer has tasks is given those instead.
fn takers(bots: &[BotInfo], has_tasks: impl Fn(&BotInfo) -> bool) -> Vec<&BotInfo> {
    bots.iter().filter(|b| !has_tasks(b)).collect()
}

/// Whether the sheet can be sent to its bot, which may have got tasks since it was chosen.
fn can_start(has_tasks: bool, title: &str, text: &str, project: &str) -> bool {
    !has_tasks && ![title, text, project].iter().any(|s| s.trim().is_empty())
}

/// A thread's name and request as what a task is asked to do.
fn as_task(title: &str, text: &str) -> String {
    [title.trim(), text.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n")
}

impl Desktop {
    pub(crate) fn new_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bot) = self.shown_bot() else { return };
        let name = cx.new(|cx| InputState::new(window, cx));
        let brief = cx.new(|cx| TextareaState::new(window, cx).placeholder("Describe the work and what you want back.").auto_grow(4, 4));
        let changes = [
            cx.subscribe_in(&name, window, |this, _, ev: &InputEvent, window, cx| {
                if let (InputEvent::PressEnter { .. }, Some(f)) = (ev, &this.bot_screens.threads.form) {
                    f.brief.update(cx, |s, cx| s.focus(window, cx));
                }
                cx.notify();
            }),
            cx.subscribe(&brief, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        name.update(cx, |s, cx| s.focus(window, cx));
        self.bot_screens.writes.forget(START);
        self.bot_screens.threads.form = Some(Form {
            name,
            brief,
            _changes: changes,
            bot: bot.id,
            project: bot.project,
            picker: None,
            rows: UniformListScrollHandle::new(),
            keys: Roving::new(cx),
            task: agents::Outbox::bot_file_id(),
            asked: None,
            opening: None,
        });
    }

    fn thread_text(&self, cx: &App) -> (String, String) {
        let f = self.bot_screens.threads.form.as_ref();
        f.map(|f| (f.name.read(cx).value().trim().to_string(), f.brief.read(cx).value().trim().to_string())).unwrap_or_default()
    }

    fn create_thread(&mut self, cx: &mut Context<Self>) {
        let (title, text) = self.thread_text(cx);
        let Some(f) = &self.bot_screens.threads.form else { return };
        let Some(bot) = self.agents.bots.bot(&f.bot) else { return };
        let home = self.live_chat(bot);
        if held_back(bot, home.is_some()).is_some() || !can_start(self.has_tasks(bot), &title, &text, &f.project) {
            return cx.notify();
        }
        let (Some(home), bot, project) = (home, bot.id.clone(), f.project.clone()) else { return };
        let Some(f) = &mut self.bot_screens.threads.form else { return };
        let task = f.ask(Asked { bot: bot.clone(), project: project.clone(), title: title.clone(), text: text.clone() });
        let thread = format!("thread-{task}");
        let write = Write::new(START, "start this thread", move |out| out.bot_thread(&bot, &home, &task, &title, &text, &project))
            .on(Overlay::NewThread)
            .stays()
            .then(move |this, window, cx| this.thread_started(&thread, window, cx));
        self.write_bot(write, cx);
    }

    fn thread_started(&mut self, thread: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay != Some(Overlay::NewThread) {
            return;
        }
        let Some(f) = &mut self.bot_screens.threads.form else { return };
        f.opening = Some(thread.into());
        let bot = f.bot.clone();
        if let Some(home) = self.agents.bots.bot(&bot).and_then(|b| self.live_chat(b)) {
            self.delegated_ask(vec![home]);
        }
        self.settle_new_thread(window, cx);
    }

    /// Opens the thread just started once pocketd shows it, unless the owner left the sheet.
    pub(crate) fn settle_new_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((bot, thread)) = self.bot_screens.threads.form.as_ref().and_then(|f| Some((f.bot.clone(), f.opening.clone()?))) else { return };
        if self.overlay != Some(Overlay::NewThread) {
            self.bot_screens.threads.form = None;
            return;
        }
        let came = self.agents.bots.bot(&bot).is_some_and(|b| self.thread_list(b).iter().any(|d| d.task_id == thread));
        if came {
            self.bot_screens.threads.form = None;
            self.close_overlay(window, cx);
            self.open_bot_thread(&bot, &thread, window, cx);
            self.came_from_page(&bot);
        }
    }

    /// The bot takes tasks now: its New task sheet opens on what was written here.
    fn thread_to_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (title, text) = self.thread_text(cx);
        let Some(f) = self.bot_screens.threads.form.take() else { return };
        self.close_overlay(window, cx);
        self.open_new_task_with(&f.bot, as_task(&title, &text), window, cx);
    }

    fn change_form<E, F: Fn(&mut Form) + 'static>(cx: &mut Context<Self>, change: F) -> impl Fn(&E, &mut Window, &mut App) + use<E, F> {
        let desktop = cx.weak_entity();
        move |_, _, cx| {
            _ = desktop.update(cx, |d, cx| {
                if let Some(f) = &mut d.bot_screens.threads.form {
                    change(f);
                }
                cx.notify();
            })
        }
    }

    fn thread_choice(&self, project: bool, value: String, cx: &mut Context<Self>) -> Div {
        let (id, label) = if project { ("thread-project", "Project") } else { ("thread-bot", "Bot") };
        let f = self.bot_screens.threads.form.as_ref();
        let open = f.is_some_and(|f| f.picker == Some(project));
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
            .child(div().flex_1().min_w_0().truncate().child(value))
            .child(icon("chevron-down", 13., TEXT_2));
        let keys = &self.bot_screens.keys;
        let show = Self::change_form(cx, move |f| f.picker = Some(project));
        let shut = Self::change_form(cx, Form::shut);
        let menu = open.then(|| {
            // What a row picks: its value, its label, and the project a bot brings.
            let picks: Vec<(String, String, String)> = if project {
                let paths = self.store.projects.iter().filter(|key| hosts::split(key).0.is_none());
                paths.map(|p| (p.clone(), self.repo_name(p), p.clone())).collect()
            } else {
                takers(&self.agents.bots.bots, |b| self.has_tasks(b)).into_iter().map(|b| (b.id.clone(), b.name.clone(), b.project.clone())).collect()
            };
            let chosen = f.map(|f| if project { f.project.clone() } else { f.bot.clone() });
            let (count, scroll, roving) = (picks.len(), f.map(|f| f.rows.clone()).unwrap_or_default(), f.map(|f| f.keys.clone()));
            let rows = cx.processor(move |this: &mut Self, range: Range<usize>, _, cx| {
                let row = |i: usize| {
                    let (value, label, brings) = picks.get(i)?.clone();
                    let on = chosen.as_ref() == Some(&value);
                    let row = if project {
                        ui::menu_pick(("thread-project-pick", i), icon("folder", 14., TEXT_2), &label, on)
                    } else {
                        let look = this.agents.bots.bot(&value).map(|b| ui::Look::decode(&b.avatar)).unwrap_or_default();
                        ui::menu_pick(("thread-bot-pick", i), ui::mascot(look, 18., ui::Mood::Idle), &label, on)
                    };
                    let row = match &roving {
                        Some(keys) => keys.row(i, row.w_full()),
                        None => row.w_full(),
                    };
                    Some(row.on_click(Self::change_form(cx, move |f| {
                        (f.project, f.picker) = (brings.clone(), None);
                        if !project {
                            f.bot.clone_from(&value);
                        }
                    })))
                };
                range.filter_map(row).collect::<Vec<_>>()
            });
            let height = (count as f32 * 32.).min(MENU - 8.);
            let list = div().h(px(height)).child(uniform_list("thread-picks", count, rows).track_scroll(&scroll).size_full());
            let list = match f {
                Some(f) => f.keys.keys(list, count, move |i| scroll.scroll_to_item(i, ScrollStrategy::Nearest)),
                None => list,
            };
            let list = ui::pop(div().id("thread-choices").occlude().w(px(232.)).p(px(4.)))
                .flex()
                .flex_col()
                .when(count == 0, |d| d.child(ui::menu_label("Add a project to Zoes first")))
                .when(count > 0, |d| d.child(list))
                .on_mouse_down_out(shut);
            // Over the field: under it the menu would cover the sheet's buttons.
            let above = anchored().anchor(Anchor::BottomLeft).snap_to_window_with_margin(px(8.));
            div()
                .absolute()
                .top(px(-4.))
                .left_0()
                .child(deferred(above.child(ui::menu_in("thread-choices-in", keys.menu("thread-choices-trap", list)))).with_priority(1))
        });
        named(label, div().relative().child(keys.opener(field, open, cx, move |window, cx| show(&(), window, cx))).children(menu)).flex_1().min_w(px(160.))
    }

    pub(crate) fn thread_form(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(f) = &self.bot_screens.threads.form else { return div() };
        let Some(bot) = self.agents.bots.bot(&f.bot) else { return div() };
        let writes = &self.bot_screens.writes;
        let away = (!writes.down() && !self.bot_reachable(bot)).then(|| self.offline_line(&bot.host));
        let tasks = self.has_tasks(bot);
        let held = (!tasks && away.is_none() && !writes.down()).then(|| held_back(bot, self.live_chat(bot).is_some())).flatten();
        let (title, text) = self.thread_text(cx);
        let opening = f.opening.is_some();
        let ready = !opening && away.is_none() && held.is_none() && can_start(tasks, &title, &text, &f.project);
        let moved = tasks.then(|| {
            let go = small("thread-as-task", ui::Variant::Secondary, None, "New task")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.thread_to_task(window, cx)));
            div().flex().items_center().gap(px(8.)).child(note(format!("{} now uses tasks.", bot.name)).flex_1()).child(go)
        });
        let said = moved.or(away).or_else(|| held.map(note)).or_else(|| opening.then(|| note("Opening thread…"))).or_else(|| writes.sheet_note(START));
        let field = |focused: bool| {
            let ring = if focused { ui::ring(ACCENT_RING, 2.) } else { ui::ring(SEPARATOR_STRONG, 1.) };
            div().px(px(10.)).rounded(px(8.)).bg(SURFACE_SOLID).shadow(vec![ring]).text_size(px(14.)).line_height(px(21.))
        };
        let name = field(f.name.read(cx).focus_handle(cx).is_focused(window)).h(px(38.)).flex().items_center();
        // The text area brings its own padding.
        let brief = field(f.brief.read(cx).focus_handle(cx).is_focused(window)).px_0().min_h(px(96.));
        let place = if f.project.is_empty() { "Choose a project".to_string() } else { self.repo_name(&f.project) };
        // The rings stand outside the fields, where the scrolling body would cut them off.
        let body = div()
            .p(px(2.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(named("Thread name", name.child(Input::new(&f.name).appearance(false).p_0().text_size(px(14.)))))
            .child(named("What needs doing?", brief.child(Textarea::new(&f.brief).appearance(false).text_size(px(14.)).text_color(TEXT))))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(12.))
                    .child(self.thread_choice(false, bot.name.clone(), cx))
                    .when(bot.project.is_empty(), |d| d.child(self.thread_choice(true, place, cx))),
            )
            .children(said);
        let label = if writes.failed(START) { "Retry" } else { writes.label(START, "Start thread", "Starting…") };
        let start = ui::large(ui::button("thread-create", ui::Variant::Primary, None, label));
        let start = if ready { writes.press(START, filled_stop(start), cx.listener(|this, _: &ClickEvent, _, cx| this.create_thread(cx))) } else { off(start) };
        task_sheet("New thread".into(), 520., body, vec![cancel(cx), start], window, cx)
    }
}

fn named(label: &'static str, field: Div) -> Div {
    div().flex().flex_col().gap(px(6.)).child(div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(label)).child(field)
}

#[cfg(test)]
mod tests {
    use super::{Asked, as_task, can_start, held_back, rename, takers};
    use agents::bots::BotInfo;

    #[test]
    fn asking_again_for_the_same_thread_keeps_its_name_and_a_changed_one_takes_a_new_one() {
        let asked = |text: &str| Asked { bot: "scout".into(), project: "/site".into(), title: "Retry".into(), text: text.into() };
        let mut task = "one".to_string();
        rename(&mut task, None, &asked("Run it"));
        rename(&mut task, Some(&asked("Run it")), &asked("Run it"));
        assert_eq!(task, "one");
        rename(&mut task, Some(&asked("Run it")), &asked("Run it twice"));
        assert_ne!(task, "one");
    }

    #[test]
    fn a_paused_bot_or_one_without_a_chat_says_what_to_do_first() {
        let scout = |paused| BotInfo { name: "Scout".into(), paused, ..Default::default() };
        assert_eq!(held_back(&scout(false), true), None);
        assert_eq!(held_back(&scout(true), true).as_deref(), Some("Scout is paused. Wake it to start a thread."));
        assert_eq!(held_back(&scout(false), false).as_deref(), Some("Open this bot’s chat first"));
    }

    fn bot(name: &str, host: &str) -> BotInfo {
        BotInfo { name: name.into(), host: host.into(), ..Default::default() }
    }

    #[test]
    fn a_thread_is_offered_only_to_bots_whose_computer_has_no_tasks() {
        let bots = [bot("Pip", ""), bot("Mira", "devbox")];
        let names = |older: &str| takers(&bots, |b| b.host != older).iter().map(|b| b.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("devbox"), ["Mira"]);
        assert_eq!(names(""), ["Pip"]);
        assert!(names("studio").is_empty());
    }

    #[test]
    fn a_bot_that_got_tasks_since_it_was_chosen_is_sent_no_thread() {
        assert!(can_start(false, "Check retries", "Count retries", "/store"));
        assert!(!can_start(true, "Check retries", "Count retries", "/store"));
        assert!(!can_start(false, " ", "Count retries", "/store"));
    }

    #[test]
    fn a_thread_becomes_a_task_as_two_paragraphs() {
        assert_eq!(as_task("Check the retry", " Run it ten times. "), "Check the retry\n\nRun it ten times.");
        assert_eq!(as_task("", "Run it"), "Run it");
    }
}
