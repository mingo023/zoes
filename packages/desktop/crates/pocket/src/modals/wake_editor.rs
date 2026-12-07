//! The wake editor: one dialog for a bot's four kinds of wake. A schedule saves as an automation and the ticket
//! changes as the bot's `ticketQuiet`; a webhook or a hand-off is made by the bot itself, from its chat.

use crate::automations::logic::{DAYS, DEFAULT_TIME, WEEK};
use crate::bots::soul::settings::TICKET_WAKES;
use crate::bots::wakes::Wake;
use crate::bots::wakes::form::{Form, Kind};
use crate::bots::wakes::logic::{ZONES, schedule_draft, title, zone_label};
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::modals::form::footer;
use crate::util::now_ms;
use agents::automations::{Automation, AutomationDraft, Schedule};
use agents::bots::{BotInfo, BotPatch};
use chrono::Local;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::Variant;

const SHEET_TOP: f32 = 72.;
const WIDTH: f32 = 440.;

pub(crate) enum WakeEditorEvent {
    Close,
    Save(AutomationDraft),
    Patch(String, BotPatch),
}

pub(crate) struct WakeEditor {
    time: Entity<InputState>,
    form: Form,
    bot: BotInfo,
    editing: Option<Automation>,
    zone_open: bool,
    _subs: Vec<Subscription>,
}

impl EventEmitter<WakeEditorEvent> for WakeEditor {}

impl WakeEditor {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let time = cx.new(|cx| InputState::new(window, cx).placeholder("09:00"));
        let subs = vec![cx.subscribe(&time, |this, _, ev: &InputEvent, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.save(cx);
            }
            cx.notify();
        })];
        Self { time, form: Form::default(), bot: BotInfo::default(), editing: None, zone_open: false, _subs: subs }
    }

    pub(crate) fn reset(&mut self, bot: BotInfo, editing: Option<Automation>, ticket: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.form = Form::new(&bot, editing.as_ref(), ticket);
        let time = match editing.as_ref().map(|a| &a.schedule) {
            Some(Schedule::Days { time, .. }) => time.clone(),
            _ => DEFAULT_TIME.to_string(),
        };
        (self.bot, self.editing, self.zone_open) = (bot, editing, false);
        self.time.update(cx, |s, cx| {
            s.set_value(time, window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    fn time(&self, cx: &App) -> String {
        self.time.read(cx).value().to_string()
    }

    fn schedule_draft(&self, cx: &App) -> Result<AutomationDraft, String> {
        let schedule = self.form.schedule(&self.time(cx)).ok_or_else(String::new)?;
        schedule_draft(&self.bot, self.editing.as_ref(), schedule, &self.form)
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        match self.form.kind {
            Kind::Schedule => {
                if let Ok(draft) = self.schedule_draft(cx) {
                    cx.emit(WakeEditorEvent::Save(draft));
                }
            }
            Kind::Ticket => match self.form.ticket_patch(&self.bot) {
                Some(patch) => cx.emit(WakeEditorEvent::Patch(self.bot.id.clone(), patch)),
                None => cx.emit(WakeEditorEvent::Close),
            },
            Kind::Webhook | Kind::Bot => {}
        }
    }

    fn schedule_body(&self, cx: &mut Context<Self>) -> Div {
        if let Some(every_min) = self.form.every {
            return div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(field("Repeats", placeholder(title(&Schedule::Interval { every_min })).text_color(TEXT)))
                .child(div().text_size(px(13.)).text_color(TEXT).child(format!("Ask {} in chat to change how often it runs.", self.bot.name)));
        }
        let days = WEEK.into_iter().map(|d| {
            let on = self.form.days.contains(&d);
            div()
                .id(("wake-day", d as usize))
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
        let problem = self.schedule_draft(cx).err();
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(field("Days", div().flex().gap(px(4.)).children(days)))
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
            .child(note(format!("If This Mac is asleep at {time}, the run starts when it wakes.")))
            .children(problem.map(|p| div().text_size(px(12.)).text_color(FAILED_TEXT).child(p)))
    }

    fn zone_field(&self, cx: &mut Context<Self>) -> Div {
        let open = self.zone_open;
        let trigger = ui::popover_trigger(
            ui::field_box()
                .id("wake-zone")
                .cursor_pointer()
                .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(TEXT).child(zone_label(&self.form.zone)))
                .child(icon("chevron-down", 12., TEXT_4)),
            open,
            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.zone_open = true;
                cx.notify();
            }),
        );
        let options = std::iter::once(("", "This Mac")).chain(ZONES.iter().map(|(id, _, label)| (*id, *label)));
        let rows = options.enumerate().map(|(i, (id, label))| {
            ui::pick_row(("wake-zone-row", i), self.form.zone == id, None::<Div>, div().child(label), None).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.form.zone = id.to_string();
                    this.zone_open = false;
                    cx.notify();
                },
            ))
        });
        let menu = ui::pop(div().occlude().w(px(220.)).max_h(px(260.)).p(px(5.)).flex().flex_col().overflow_hidden().children(rows)).on_mouse_down_out(
            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.zone_open = false;
                cx.notify();
            }),
        );
        div().relative().child(trigger).children(open.then(|| ui::dropdown(42., ui::menu_in("wake-zone-in", menu))))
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
            Some(url) => ui::field_box()
                .child(div().flex_1().min_w_0().truncate().font_family(MONO).text_size(px(12.5)).text_color(TEXT).child(url.clone()))
                .child(ui::button("wake-copy-url", Variant::Secondary, None, "Copy").h(px(26.)).on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                }))),
            None => placeholder(format!("Made when {} sets it up", self.bot.name)),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(field("Webhook URL", address))
            .child(note("Listens on This Mac only. To reach it from GitHub, forward it with your own tunnel — Zoes has no cloud relay."))
            .child(self.ask_in_chat())
    }

    fn bot_body(&self) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(field("When this bot hands off", placeholder("Another bot")))
            .child(field("About", placeholder("What it hands off")))
            .child(self.ask_in_chat())
    }

    fn ticket_body(&self, cx: &mut Context<Self>) -> Div {
        let name = self.bot.name.clone();
        let rows = TICKET_WAKES.iter().enumerate().map(|(i, (change, label))| {
            let on = self.form.wakes(change);
            div()
                .id(("wake-ticket", i))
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
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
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
            .child(ui::switch("wake-found", self.form.only_found).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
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

    fn ask_in_chat(&self) -> Div {
        div().text_size(px(13.)).text_color(TEXT).child(format!("Ask {} in chat to set this one up.", self.bot.name))
    }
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

impl Render for WakeEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.form.kind;
        let title = if self.form.edit { "Edit wake" } else { "New wake" };
        let close = ui::icon_button("wake-close", "x").on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(WakeEditorEvent::Close)));
        let header =
            div().flex().items_center().child(div().flex_1().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(title)).child(close);
        let form = self.form.clone();
        let tabs = ui::segmented_control_with(
            "wake-kind",
            &Kind::ALL,
            kind,
            false,
            move |k| form.may_pick(*k),
            cx.listener(|this, k: &Kind, _, cx| {
                this.form.kind = *k;
                cx.notify();
            }),
        );
        let body = match kind {
            Kind::Schedule => self.schedule_body(cx),
            Kind::Webhook => self.webhook_body(cx),
            Kind::Bot => self.bot_body(),
            Kind::Ticket => self.ticket_body(cx),
        };
        let ready = match kind {
            Kind::Schedule => self.schedule_draft(cx).is_ok(),
            Kind::Ticket => true,
            Kind::Webhook | Kind::Bot => false,
        };
        let label = if self.form.edit { "Save" } else { "Add wake" };
        let cancel = ui::large(ui::button("wake-cancel", Variant::Secondary, None, "Cancel"))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(WakeEditorEvent::Close)));
        let save = ui::large(ui::button("wake-save", Variant::Primary, None, label))
            .when(ready, |d| d.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.save(cx))))
            .when(!ready, |d| d.opacity(0.5).cursor_default());
        ui::sheet(div().w(px(WIDTH)).pt(px(20.)).px(px(24.)).pb(px(20.)).flex().flex_col().gap(px(18.)))
            .id("wake-editor")
            .rounded(px(R_DIALOG))
            .occlude()
            .child(header)
            .child(tabs)
            .child(body)
            .child(self.results_body(cx))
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
        self.open(Overlay::WakeEditor, window, cx);
        self.bot_screens.wake_editor.update(cx, |e, cx| e.reset(bot, editing, ticket, window, cx));
    }

    pub(crate) fn wake_editor_view(&mut self) -> Div {
        div().absolute().top(px(SHEET_TOP)).left_0().right_0().flex().justify_center().child(self.bot_screens.wake_editor.clone())
    }

    pub(crate) fn on_wake_editor_event(&mut self, _: &Entity<WakeEditor>, ev: &WakeEditorEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            WakeEditorEvent::Close => {}
            WakeEditorEvent::Save(draft) => self.outbox.local.automation_save(draft.clone()),
            WakeEditorEvent::Patch(bot, patch) => _ = self.outbox.local.bot_update(bot, patch),
        }
        self.close_overlay(window, cx);
    }
}
