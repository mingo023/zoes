//! The wake editor: one dialog for a bot's four kinds of wake. A schedule or a webhook saves as an automation, the ticket
//! changes as the bot's `ticketQuiet` and a hand-off as one of the bot's `botWakes`.

use crate::automations::logic::{DAYS, DEFAULT_TIME, WEEK};
use crate::bots::keys::{MenuKeys, choices, choices_with};
use crate::bots::soul::settings::TICKET_WAKES;
use crate::bots::tasks::off;
use crate::bots::wakes::Wake;
use crate::bots::wakes::form::{Form, Kind};
use crate::bots::wakes::logic::{ANSWER_HOURS, INTERVALS, NO_PROJECT, ZONES, hours_label, rule_patch, saved, schedule_draft, senders, title, zone_label};
use crate::bots::writes::{Write, Writes};
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::modals::focus::{filled_stop, restore, stop};
use crate::modals::form::footer;
use crate::util::now_ms;
use agents::automations::{Automation, AutomationDraft, Schedule};
use agents::bots::{BotInfo, BotPatch};
use chrono::Local;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::Variant;

const WIDTH: f32 = 440.;
const INSET: f32 = 24.;

const SAVE: &str = "wake-save";
/// What a wake moved from days to an interval starts at, in minutes.
const HOURLY: u32 = 60;

pub(crate) struct Close;

/// The dropdown that is open.
#[derive(Clone, Copy, PartialEq)]
enum Drop {
    Kind,
    Project,
    Every,
    Zone,
    Sender,
    Hours,
}

pub(crate) struct WakeEditor {
    name: Entity<InputState>,
    prompt: Entity<TextareaState>,
    time: Entity<InputState>,
    about: Entity<InputState>,
    form: Form,
    bot: BotInfo,
    editing: Option<Automation>,
    /// The automations there were as the sheet opened.
    before: Vec<String>,
    /// The bots a hand-off rule may be for, as (id, name).
    senders: Vec<(String, String)>,
    /// The projects a wake may run in, as (folder, name).
    projects: Vec<(String, String)>,
    open: Option<Drop>,
    writes: Writes,
    keys: MenuKeys,
    /// The first control of the ticket wake, which has no field to type in.
    first: FocusHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<Close> for WakeEditor {}

impl WakeEditor {
    pub(crate) fn new(writes: Writes, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let prompt = cx.new(|cx| TextareaState::new(window, cx).placeholder("Leave empty to do its usual job").auto_grow(2, 6));
        let time = cx.new(|cx| InputState::new(window, cx).placeholder("09:00"));
        let about = cx.new(|cx| InputState::new(window, cx).placeholder("What it hands off"));
        let mut subs: Vec<_> = [&name, &time, &about].map(|input| cx.subscribe(input, |_, _, _: &InputEvent, cx| cx.notify())).into();
        subs.push(cx.subscribe(&prompt, |_, _, _: &InputEvent, cx| cx.notify()));
        Self {
            name,
            prompt,
            time,
            about,
            form: Form::default(),
            bot: BotInfo::default(),
            editing: None,
            before: Vec::new(),
            senders: Vec::new(),
            projects: Vec::new(),
            open: None,
            writes,
            keys: MenuKeys::new(cx),
            first: cx.focus_handle().tab_stop(true),
            _subs: subs,
        }
    }

    pub(crate) fn menu_open(&self) -> bool {
        self.open.is_some()
    }

    pub(crate) fn shut_menu(&mut self, cx: &mut Context<Self>) {
        if self.open.take().is_some() {
            self.keys.shut(cx);
            cx.notify();
        }
    }

    pub(crate) fn reset(
        &mut self,
        bot: BotInfo,
        editing: Option<Automation>,
        form: Form,
        senders: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let time = match editing.as_ref().map(|a| &a.schedule) {
            Some(Schedule::Days { time, .. }) => time.clone(),
            _ => DEFAULT_TIME.to_string(),
        };
        self.form = form;
        (self.bot, self.editing, self.senders, self.open) = (bot, editing, senders, None);
        let about = self.form.about.clone();
        self.about.update(cx, |s, cx| s.set_value(about, window, cx));
        self.time.update(cx, |s, cx| s.set_value(time, window, cx));
        let (name, prompt) = (self.form.name.clone(), self.form.prompt.clone());
        self.name.update(cx, |s, cx| s.set_value(name, window, cx));
        self.prompt.update(cx, |s, cx| restore(s, prompt, window, cx));
        match self.form.kind {
            Kind::Schedule | Kind::Webhook => self.name.update(cx, |s, cx| s.focus(window, cx)),
            Kind::Bot => self.about.update(cx, |s, cx| s.focus(window, cx)),
            Kind::Ticket => window.focus(&self.first, cx),
        }
        self.writes.forget(SAVE);
        cx.notify();
    }

    pub(crate) fn capture_tab(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.form.kind = kind;
        cx.notify();
    }

    /// Opens the time zone list, or the sender list.
    pub(crate) fn capture_open(&mut self, zone: bool, cx: &mut Context<Self>) {
        self.open = Some(if zone { Drop::Zone } else { Drop::Sender });
        cx.notify();
    }

    /// The Bot tab filled in: the first sender and an About.
    pub(crate) fn capture_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form.kind = Kind::Bot;
        self.form.from = self.senders.first().map(|(id, _)| id.clone()).unwrap_or_default();
        self.about.update(cx, |s, cx| s.set_value("a test that fails after a bump", window, cx));
        cx.notify();
    }

    fn time(&self, cx: &App) -> String {
        self.time.read(cx).value().to_string()
    }

    fn schedule(&self, cx: &App) -> Schedule {
        if self.form.kind == Kind::Webhook { Schedule::Webhook } else { self.form.schedule(&self.time(cx)) }
    }

    fn schedule_draft(&self, cx: &App) -> Result<AutomationDraft, String> {
        let form = Form { name: self.name.read(cx).value().to_string(), prompt: self.prompt.read(cx).value().to_string(), ..self.form.clone() };
        schedule_draft(&self.bot, self.editing.as_ref(), self.schedule(cx), &form)
    }

    fn rule_patch(&self, cx: &App) -> Result<BotPatch, String> {
        rule_patch(&self.bot, &self.form.from, &self.about.read(cx).value(), self.form.hours)
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let what = "save the automation";
        let write = match self.form.kind {
            Kind::Schedule | Kind::Webhook => {
                let Ok(draft) = self.schedule_draft(cx) else { return };
                let (asked, before) = (draft.clone(), self.before.clone());
                Write::new(SAVE, what, move |out| out.bot_schedule(draft.clone())).landed(move |a| saved(&asked, &before, &a.automations.items))
            }
            Kind::Bot | Kind::Ticket => {
                let patch = if self.form.kind == Kind::Bot { self.rule_patch(cx).ok() } else { self.form.ticket_patch(&self.bot) };
                let Some(patch) = patch else { return cx.emit(Close) };
                let (bot, held, asked) = (self.bot.id.clone(), self.bot.id.clone(), patch.clone());
                Write::new(SAVE, what, move |out| out.bot_update(&bot, &patch)).landed(move |a| {
                    a.bots.bot(&held).is_some_and(|b| {
                        asked.bot_wakes.as_ref().is_none_or(|w| *w == b.bot_wakes)
                            && asked.ticket_quiet.as_ref().is_none_or(|q| *q == b.ticket_quiet)
                            && asked.ticket_only_found.is_none_or(|on| on == b.ticket_only_found)
                    })
                })
            }
        };
        self.writes.send(write.on(Overlay::WakeEditor), cx);
        cx.notify();
    }

    /// What a schedule and a webhook both have: a name, what the bot does and where it runs.
    fn job_body(&self, cx: &mut Context<Self>) -> Div {
        let picked = self.projects.iter().find(|(folder, _)| *folder == self.form.folder);
        let project = self.pick_field(
            "wake-project",
            Drop::Project,
            picked.map_or_else(|| if self.form.folder.is_empty() { "Choose a project".into() } else { self.form.folder.clone() }, |(_, name)| name.clone()),
            self.projects.clone(),
            &self.form.folder,
            true,
            |this, folder| this.form.folder = folder.into(),
            cx,
        );
        let name = Input::new(&self.name).appearance(false).flex_1().mx(px(-10.));
        let name = ui::field_box().relative().child(name).when(self.name.read(cx).value().is_empty(), |d| {
            let schedule = title(&self.schedule(cx));
            d.child(div().absolute().left(px(10.)).text_size(px(13.)).text_color(TEXT_3).child(schedule))
        });
        let prompt = ui::field_box().h_auto().px(px(2.)).child(Textarea::new(&self.prompt).appearance(false).text_size(px(13.)).text_color(TEXT));
        column().child(field("Name", name)).child(field("Instructions", prompt)).child(field("Project", project))
    }

    fn repeats_field(&self, cx: &mut Context<Self>) -> Div {
        let pick = cx.listener(|this, every: &bool, _, cx| {
            this.form.every = every.then_some(this.form.every.unwrap_or(HOURLY));
            cx.notify();
        });
        field("Repeats", div().flex().child(choices("wake-repeats", &[(false, "On days"), (true, "At an interval")], self.form.every.is_some(), true, pick)))
    }

    fn every_field(&self, every: u32, cx: &mut Context<Self>) -> Div {
        let mut offered = INTERVALS.to_vec();
        if !offered.contains(&every) {
            offered.push(every);
            offered.sort_unstable();
        }
        let label = |every_min: u32| title(&Schedule::Interval { every_min });
        let options = offered.into_iter().map(|m| (m.to_string(), label(m))).collect();
        self.pick_field("wake-every", Drop::Every, label(every), options, &every.to_string(), true, |this, m| this.form.every = m.parse().ok(), cx)
    }

    fn schedule_body(&self, cx: &mut Context<Self>) -> Div {
        let body = column().child(self.job_body(cx)).child(self.repeats_field(cx));
        let problem = self.schedule_draft(cx).err().filter(|p| p != NO_PROJECT).map(|p| div().text_size(px(12.)).text_color(FAILED_TEXT).child(p));
        if let Some(every) = self.form.every {
            return body.child(self.every_field(every, cx)).children(self.next_run().map(note)).children(problem);
        }
        let days = WEEK.into_iter().map(|d| {
            let on = self.form.days.contains(&d);
            stop(div().id(("wake-day", d as usize)))
                .w(px(40.))
                .h(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .cursor_pointer()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .when(on, |e| e.bg(TEXT).text_color(ON_TEXT))
                .when(!on, |e| e.bg(FILL_2).text_color(TEXT_2).hover(|s| s.bg(FILL_3)))
                .child(DAYS[d as usize])
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.form.toggle_day(d);
                    cx.notify();
                }))
        });
        let time = self.time(cx);
        let time = if time.trim().is_empty() { DEFAULT_TIME.to_string() } else { time.trim().to_string() };
        body.child(field("Days", div().flex().gap(px(4.)).children(days)))
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_none()
                            .w(px(92.))
                            .child(field("Time", ui::field_box().child(Input::new(&self.time).appearance(false).flex_1().mx(px(-10.))))),
                    )
                    .child(div().flex_1().min_w_0().child(field("Time zone", self.zone_field(cx)))),
            )
            .children(self.next_run().map(note))
            .child(note(format!("If {} is asleep at {time}, the run starts when it wakes.", channel::this_machine!(lower))))
            .children(problem)
    }

    fn zone_field(&self, cx: &mut Context<Self>) -> Div {
        let options = std::iter::once(("", channel::this_machine!()))
            .chain(ZONES.iter().map(|(id, _, label)| (*id, *label)))
            .map(|(id, label)| (id.to_string(), label.to_string()));
        self.pick_field(
            "wake-zone",
            Drop::Zone,
            zone_label(&self.form.zone),
            options.collect(),
            &self.form.zone,
            true,
            |this, zone| this.form.zone = zone.into(),
            cx,
        )
    }

    /// A field that opens a list of (value, label) options, `selected` marked; `choose` takes the value picked. Without
    /// `enabled` it only shows `current`.
    #[expect(clippy::too_many_arguments, reason = "a dropdown is its id, state, options, selection and what a pick does")]
    fn pick_field(
        &self,
        id: &'static str,
        drop: Drop,
        current: String,
        options: Vec<(String, String)>,
        selected: &str,
        enabled: bool,
        choose: fn(&mut Self, &str),
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self.open == Some(drop);
        let face = ui::field_box()
            .id(id)
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(if enabled { TEXT } else { TEXT_2 }).child(current))
            .when(enabled, |f| f.cursor_pointer().child(icon("chevron-down", 12., TEXT_4)));
        if !enabled {
            return div().child(face);
        }
        let view = cx.weak_entity();
        let trigger = self.keys.opener(face, open, cx, move |_, cx| {
            _ = view.update(cx, |this, cx| {
                this.open = Some(drop);
                cx.notify();
            });
        });
        let rows = options.into_iter().enumerate().map(|(i, (value, label))| {
            stop(ui::pick_row((id, i), selected == value, None::<Div>, div().child(label), None)).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                choose(this, &value);
                this.open = None;
                cx.notify();
            }))
        });
        let list = div().id((id, usize::MAX - 1)).max_h(px(250.)).overflow_y_scroll().flex().flex_col().children(rows);
        let menu = ui::pop(div().occlude().w(px(220.)).p(px(5.)).child(list)).on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
            this.open = None;
            cx.notify();
        }));
        div().relative().child(trigger).children(open.then(|| ui::dropdown(42., ui::menu_in((id, usize::MAX), self.keys.menu((id, usize::MAX - 2), menu)))))
    }

    /// When the wake runs next, on this Mac's clock: pocketd knows its zone's rules, this app does not.
    fn next_run(&self) -> Option<String> {
        let at = self.editing.as_ref().filter(|a| a.enabled && a.next_run_at > 0 && self.form.zone == a.time_zone)?.next_run_at;
        let when = crate::bots::wakes::logic::next_run_line(at, now_ms(), &Local, !self.form.zone.is_empty());
        Some(when)
    }

    fn webhook_body(&self, cx: &mut Context<Self>) -> Div {
        let url = self.editing.as_ref().map(|a| a.webhook_url.clone()).filter(|u| !u.is_empty());
        let address = match url.clone() {
            Some(url) => {
                ui::field_box().child(div().flex_1().min_w_0().truncate().font_family(MONO).text_size(px(12.5)).text_color(TEXT).child(url.clone())).child(
                    stop(ui::button("wake-copy-url", Variant::Secondary, None, "Copy")).h(px(26.)).on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                    })),
                )
            }
            None => placeholder("Made when you save"),
        };
        column().child(self.job_body(cx)).child(field("Webhook URL", address)).child(note(concat!(
            "Listens on ",
            channel::this_machine!(lower),
            " only. To reach it from GitHub, forward it with your own tunnel — Zoes has no cloud relay."
        )))
    }

    fn bot_body(&self, cx: &mut Context<Self>) -> Div {
        let from = self.senders.iter().find(|(id, _)| *id == self.form.from).map(|(_, name)| name.clone());
        let sender = self.pick_field(
            "wake-sender",
            Drop::Sender,
            from.clone().unwrap_or_else(|| "Pick a bot".into()),
            self.senders.clone(),
            &self.form.from,
            !self.form.edit && !self.senders.is_empty(),
            |this, id| this.form.from = id.into(),
            cx,
        );
        let mut hours = ANSWER_HOURS.to_vec();
        if !hours.contains(&self.form.hours) {
            hours.push(self.form.hours);
            hours.sort_unstable();
        }
        let hours = hours.into_iter().map(|h| (h.to_string(), hours_label(h))).collect();
        let wait = self.pick_field(
            "wake-hours",
            Drop::Hours,
            hours_label(self.form.hours),
            hours,
            &self.form.hours.to_string(),
            true,
            |this, h| this.form.hours = h.parse().unwrap_or(this.form.hours),
            cx,
        );
        let about = self.about.read(cx).value().trim().to_string();
        let sees = from.as_ref().filter(|_| !about.is_empty()).map(|from| note(format!("{from} sees “{} takes {about}” in its own soul.", self.bot.name)));
        column()
            .child(field("When this bot hands off", sender))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field("About", ui::field_box().child(Input::new(&self.about).appearance(false).flex_1().mx(px(-10.)))))
                    .children(sees),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(field("Answer within", wait))
                    .children(from.map(|from| note(format!("Then {from} sees “No answer”.")))),
            )
    }

    fn ticket_body(&self, cx: &mut Context<Self>) -> Div {
        let name = self.bot.name.clone();
        let rows = TICKET_WAKES.iter().enumerate().map(|(i, (change, label))| {
            let on = self.form.wakes(change);
            stop(div().id(("wake-ticket", i)))
                .when(i == 0, |d| d.track_focus(&self.first))
                .h(px(32.))
                .flex()
                .items_center()
                .gap(px(10.))
                .cursor_pointer()
                .child(ui::checkbox(on))
                .child(div().text_size(px(13.)).text_color(TEXT).child(*label))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.form.toggle_change(change);
                    cx.notify();
                }))
        });
        column()
            .child(field("Which tickets", placeholder(format!("Ones {name} filed")).text_color(TEXT)))
            .child(field("When a ticket becomes", div().flex().flex_col().children(rows)))
    }

    /// The same for every kind of wake. The ticket wake's results always go to the home chat, so a new chat is not on offer.
    fn results_body(&self, cx: &mut Context<Self>) -> Div {
        let ticket = self.form.kind == Kind::Ticket;
        let option = |id: &'static str, home: bool, label: &'static str| {
            let on = self.form.home() == home;
            let off = ticket && !home;
            div()
                .id(id)
                .when(!off, stop)
                .h(px(30.))
                .flex()
                .items_center()
                .gap(px(10.))
                .when(!off, |d| d.cursor_pointer())
                .when(off, |d| d.opacity(0.45))
                .child(ui::radio(on))
                .child(div().text_size(px(13.)).text_color(TEXT).child(label))
                .when(!off, |d| {
                    d.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.form.results_to = if home { "home" } else { "new" }.into();
                        cx.notify();
                    }))
                })
        };
        let found = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(13.)).text_color(TEXT).child("Only when something is found"))
                    .child(note("Quiet runs stay in Activity.")),
            )
            .child(stop(ui::switch("wake-found", self.form.only_found)).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.form.only_found = !this.form.only_found;
                cx.notify();
            })));
        field(
            "Send results to",
            div()
                .flex()
                .flex_col()
                .child(option("wake-results-home", true, "The home chat"))
                .child(option("wake-results-new", false, "A new chat each time"))
                .child(div().pt(px(6.)).child(found)),
        )
    }
}

fn column() -> Div {
    div().flex().flex_col().gap(px(12.))
}

fn field(label: &'static str, control: impl IntoElement) -> Div {
    div().flex().flex_col().gap(px(6.)).child(ui::field_label(label)).child(control)
}

fn note(text: impl Into<SharedString>) -> Div {
    div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_3).child(text.into())
}

fn placeholder(text: impl Into<SharedString>) -> Div {
    ui::field_box().text_size(px(13.)).text_color(TEXT_3).child(text.into())
}

/// The room the four kinds need side by side, as `ui::segmented_control` draws them.
fn tabs_width(window: &Window) -> Pixels {
    let mut style = window.text_style();
    style.font_weight = FontWeight::MEDIUM;
    let text = |label: &'static str| window.text_system().shape_line(label.into(), px(13.), &[style.to_run(label.len())], None).width;
    Kind::ALL.iter().map(|(_, label)| text(label) + px(20.)).sum::<Pixels>() + px(2. * 3. + 2. * 2.)
}

impl Render for WakeEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.form.kind;
        let title = if self.form.edit { "Edit wake" } else { "New wake" };
        let close = stop(ui::icon_button("wake-close", "x")).on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Close)));
        let header =
            div().flex().items_center().child(div().flex_1().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(title)).child(close);
        let form = self.form.clone();
        let size = window.viewport_size();
        let width = px(WIDTH).min(size.width - px(32.));
        let tabs = if tabs_width(window) > width - px(2. * INSET) {
            let current = Kind::ALL.iter().find(|(k, _)| *k == kind).map_or("", |(_, label)| *label);
            let kinds = Kind::ALL.map(|(_, label)| (label.to_string(), label.to_string())).to_vec();
            let pick =
                |this: &mut Self, picked: &str| this.form.kind = Kind::ALL.iter().find(|(_, label)| *label == picked).map_or(this.form.kind, |(k, _)| *k);
            self.pick_field("wake-kind", Drop::Kind, current.into(), kinds, current, !self.form.edit, pick, cx).into_any_element()
        } else {
            let pick = cx.listener(|this, k: &Kind, _, cx| {
                this.form.kind = *k;
                cx.notify();
            });
            choices_with("wake-kind", &Kind::ALL, kind, false, move |k| form.may_pick(*k), pick).into_any_element()
        };
        let body = match kind {
            Kind::Schedule => self.schedule_body(cx),
            Kind::Webhook => self.webhook_body(cx),
            Kind::Bot => self.bot_body(cx),
            Kind::Ticket => self.ticket_body(cx),
        };
        let ready = match kind {
            Kind::Schedule | Kind::Webhook => self.schedule_draft(cx).is_ok(),
            Kind::Bot => self.rule_patch(cx).is_ok(),
            Kind::Ticket => true,
        };
        let label = if self.writes.failed(SAVE) { "Retry" } else { self.writes.label(SAVE, "Save", "Saving…") };
        let cancel =
            stop(ui::large(ui::button("wake-cancel", Variant::Secondary, None, "Cancel"))).on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(Close)));
        let save = ui::large(ui::button("wake-save", Variant::Primary, None, label));
        let save = if ready { self.writes.press(SAVE, filled_stop(save), cx.listener(|this, _: &ClickEvent, _, cx| this.save(cx))) } else { off(save) };
        let said = self.writes.sheet_note(SAVE);
        // The fields' rings stand outside them, where the scrolling body would cut them off.
        let form = div().p(px(2.)).flex().flex_col().gap(px(12.)).child(body).when(kind != Kind::Bot, |d| d.child(self.results_body(cx)));
        let form = div().id("wake-form").min_h_0().mx(px(-2.)).overflow_y_scroll().child(form);
        ui::sheet(div().w(width).max_h(size.height - px(32.)).py(px(20.)).px(px(INSET)).flex().flex_col().gap(px(14.)))
            .id("wake-editor")
            .rounded(px(R_DIALOG))
            .occlude()
            .child(header)
            .child(tabs)
            .child(form)
            .children(said)
            .child(footer(div(), cancel, save))
    }
}

impl Desktop {
    pub(crate) fn open_wake_editor(&mut self, bot: &str, wake: Option<Wake>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bot) = self.agents.bots.bot(bot).cloned() else { return };
        let editing = match &wake {
            Some(Wake::Automation(id)) => self.agents.automations.items.iter().find(|a| &a.id == id).cloned(),
            _ => None,
        };
        let ticket = wake == Some(Wake::Ticket);
        let rule = match &wake {
            Some(Wake::Bot(from)) => bot.bot_wakes.iter().find(|w| &w.from == from).cloned(),
            _ => None,
        };
        let senders = senders(&bot, &self.agents.bots.bots, rule.as_ref());
        let form = Form::new(&bot, editing.as_ref(), ticket, rule.as_ref());
        let projects = self.store.projects.iter().filter(|p| hosts::split(p).0.is_none()).map(|p| (p.clone(), self.repo_name(p))).collect();
        self.open(Overlay::WakeEditor, window, cx);
        let before = self.agents.automations.items.iter().map(|a| a.id.clone()).collect();
        self.bot_screens.wake_editor.update(cx, |e, cx| {
            (e.before, e.projects) = (before, projects);
            e.reset(bot, editing, form, senders, window, cx);
        });
    }

    pub(crate) fn wake_editor_view(&mut self) -> Div {
        div().absolute().inset_0().flex().items_center().justify_center().child(self.bot_screens.wake_editor.clone())
    }

    pub(crate) fn on_wake_editor_event(&mut self, _: &Entity<WakeEditor>, _: &Close, window: &mut Window, cx: &mut Context<Self>) {
        self.close_overlay(window, cx);
    }
}
