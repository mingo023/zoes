use super::{Desktop, Overlay};
use crate::bots::tasks::{cancel, note, off, small, task_sheet};
use crate::bots::writes::Write;
use crate::modals::focus::{filled_stop, stop};
use agents::bots::BotInfo;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

const START: &str = "thread-start";

pub(super) struct Form {
    name: Entity<InputState>,
    brief: Entity<TextareaState>,
    _changes: [Subscription; 2],
    bot: String,
    project: String,
    picker: Option<bool>,
    /// Made once, so a start asked for again after a drop is the same thread.
    task: String,
}

impl Form {
    pub(super) fn picking(&self) -> bool {
        self.picker.is_some()
    }

    pub(super) fn shut(&mut self) {
        self.picker = None;
    }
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
        let brief = cx.new(|cx| TextareaState::new(window, cx).placeholder("Describe the task and what you want back.").auto_grow(4, 4));
        let changes = [cx.subscribe(&name, |_, _, _: &InputEvent, cx| cx.notify()), cx.subscribe(&brief, |_, _, _: &InputEvent, cx| cx.notify())];
        name.update(cx, |s, cx| s.focus(window, cx));
        let task = agents::Outbox::bot_file_id();
        self.bot_screens.writes.forget(START);
        self.bot_screens.threads.form = Some(Form { name, brief, _changes: changes, bot: bot.id, project: bot.project, picker: None, task });
    }

    fn create_thread(&mut self, cx: &mut Context<Self>) {
        let Some(f) = &self.bot_screens.threads.form else { return };
        let Some(bot) = self.agents.bots.bot(&f.bot) else { return };
        let Some(home) = self.live_chat(bot) else { return self.tell("Open this bot’s chat first", cx) };
        let (title, text) = (f.name.read(cx).value().trim().to_string(), f.brief.read(cx).value().trim().to_string());
        if !can_start(self.has_tasks(bot), &title, &text, &f.project) {
            return cx.notify();
        }
        let (bot, project, task) = (bot.id.clone(), f.project.clone(), f.task.clone());
        let (of, thread) = (bot.clone(), format!("thread-{task}"));
        let write = Write::new(START, "start this thread", move |out| out.bot_thread(&bot, &home, &task, &title, &text, &project))
            .on(Overlay::NewThread)
            .then(move |this, window, cx| this.thread_started(&of, &thread, window, cx));
        self.write_bot(write, cx);
    }

    fn thread_started(&mut self, bot: &str, thread: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_bot_thread(bot, thread, window, cx);
        if let Some(home) = self.shown_bot().and_then(|b| self.live_chat(&b)) {
            self.delegated_ask(vec![home]);
        }
    }

    /// The bot has tasks now: its New task sheet opens on what was written here.
    fn thread_to_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.bot_screens.threads.form.take() else { return };
        let text = as_task(&f.name.read(cx).value(), &f.brief.read(cx).value());
        self.close_overlay(window, cx);
        self.open_new_task_with(&f.bot, text, window, cx);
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
            let rows: Vec<AnyElement> = if project {
                let paths = self.store.projects.iter().filter(|key| hosts::split(key).0.is_none());
                paths
                    .enumerate()
                    .map(|(i, path)| {
                        let on = f.is_some_and(|f| f.project == *path);
                        let row = ui::menu_pick(("thread-project-pick", i), icon("folder", 14., TEXT_2), &self.repo_name(path), on);
                        let path = path.clone();
                        stop(row).on_click(Self::change_form(cx, move |f| (f.project, f.picker) = (path.clone(), None))).into_any_element()
                    })
                    .collect()
            } else {
                let bots = takers(&self.agents.bots.bots, |b| self.has_tasks(b)).into_iter().enumerate();
                bots.map(|(i, b)| {
                    let face = ui::mascot(ui::Look::decode(&b.avatar), 18., ui::Mood::Idle);
                    let row = ui::menu_pick(("thread-bot-pick", i), face, &b.name, f.is_some_and(|f| f.bot == b.id));
                    let (bot, project) = (b.id.clone(), b.project.clone());
                    stop(row).on_click(Self::change_form(cx, move |f| (f.bot, f.project, f.picker) = (bot.clone(), project.clone(), None))).into_any_element()
                })
                .collect()
            };
            let list = ui::pop(div().id("thread-choices").occlude().w(px(232.)).max_h(px(320.)).overflow_y_scroll().p(px(4.)))
                .flex()
                .flex_col()
                .when(rows.is_empty(), |d| d.child(ui::menu_label("Add a project to Zoes first")))
                .children(rows)
                .on_mouse_down_out(shut);
            ui::dropdown(40., ui::menu_in("thread-choices-in", keys.menu("thread-choices-trap", list)))
        });
        named(label, div().relative().child(keys.opener(field, open, move |window, cx| show(&(), window, cx))).children(menu)).flex_1().min_w_0()
    }

    pub(crate) fn thread_form(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(f) = &self.bot_screens.threads.form else { return div() };
        let Some(bot) = self.agents.bots.bot(&f.bot) else { return div() };
        let writes = &self.bot_screens.writes;
        let away = (!writes.down() && !self.bot_reachable(bot)).then(|| self.offline_line(&bot.host));
        let tasks = self.has_tasks(bot);
        let ready = away.is_none() && can_start(tasks, &f.name.read(cx).value(), &f.brief.read(cx).value(), &f.project);
        let moved = tasks.then(|| {
            let go = small("thread-as-task", ui::Variant::Secondary, None, "New task")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.thread_to_task(window, cx)));
            div().flex().items_center().gap(px(8.)).child(note(format!("{} now uses tasks.", bot.name)).flex_1()).child(go)
        });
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
                    .gap(px(12.))
                    .child(self.thread_choice(false, bot.name.clone(), cx))
                    .when(bot.project.is_empty(), |d| d.child(self.thread_choice(true, place, cx))),
            )
            .children(moved.or(away).or_else(|| writes.sheet_note(START)));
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
    use super::{as_task, can_start, takers};
    use agents::bots::BotInfo;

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
