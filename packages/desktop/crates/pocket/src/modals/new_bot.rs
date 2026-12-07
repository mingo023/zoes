//! The New bot dialog: a starting point, a face, a name and a job, and where its code work lands.

pub(crate) mod draft;

use self::draft::{Draft, FromAutomation, Submitted, TEMPLATES, Template, request, shuffled, turn_request};
use crate::bots::soul::settings::CodeWork;
use crate::desktop::Desktop;
use crate::modals::form::footer;
use agents::bots::{BotError, BotInfo, NewBot};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::{Eyes, Face, FaceTone, Light, Variant};

const SHEET_TOP: f32 = 48.;
const WIDTH: f32 = 600.;

/// Where the dialog's `bot.create` stands. Enter reaches both the name field and the sheet, so a create asked for and
/// not yet sent already holds off a second.
#[derive(Default, PartialEq)]
enum Sending {
    #[default]
    Idle,
    Asked,
    Sent(String),
}

pub(crate) enum NewBotEvent {
    Close,
    Create(Box<NewBot>, Box<Submitted>),
}

pub(crate) struct NewBotForm {
    name: Entity<InputState>,
    job: Entity<TextareaState>,
    draft: Draft,
    /// The automation the dialog turns into a bot; none makes a new one.
    from: Option<FromAutomation>,
    bots: Vec<BotInfo>,
    sending: Sending,
    error: Option<String>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<NewBotEvent> for NewBotForm {}

impl NewBotForm {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
        let job = cx.new(|cx| TextareaState::new(window, cx).placeholder("What it does, in a sentence or two").auto_grow(3, 6));
        let subs = vec![
            cx.subscribe(&name, |this, _, ev: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.submit(cx);
                } else {
                    this.error = None;
                }
                cx.notify();
            }),
            cx.subscribe(&job, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        Self { name, job, draft: Draft::default(), from: None, bots: Vec::new(), sending: Sending::Idle, error: None, _subs: subs }
    }

    fn name(&self, cx: &App) -> String {
        self.name.read(cx).value().to_string()
    }

    pub(crate) fn reset(&mut self, start: Option<&Template>, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = Draft::default();
        self.from = None;
        self.sending = Sending::Idle;
        self.error = None;
        match start {
            Some(t) => self.start_from(t, window, cx),
            None => self.fill("", "", window, cx),
        }
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    /// Opens the dialog on turning `from` into a bot, named as the automation is, with a shuffled face.
    pub(crate) fn reset_from(&mut self, from: FromAutomation, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = Draft { face: shuffled(seed()), ..Draft::default() };
        self.sending = Sending::Idle;
        self.error = None;
        self.fill(&from.name, "", window, cx);
        self.from = Some(from);
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    fn start_from(&mut self, t: &Template, window: &mut Window, cx: &mut Context<Self>) {
        self.draft.template = TEMPLATES.iter().position(|card| card.name == t.name);
        self.draft.face = t.face;
        self.error = None;
        self.fill(t.name, t.job, window, cx);
    }

    fn fill(&mut self, name: &str, job: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.name.update(cx, |s, cx| s.set_value(name.to_string(), window, cx));
        self.job.update(cx, |s, cx| s.set_value(job.to_string(), window, cx));
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.sending != Sending::Idle {
            return;
        }
        let job = self.job.read(cx).value().to_string();
        let name = self.name(cx);
        let req = match &self.from {
            Some(from) => turn_request(&self.draft, &name, from, &self.bots),
            None => request(&self.draft, &name, &job, &self.bots),
        };
        match req {
            Ok(req) => {
                self.sending = Sending::Asked;
                cx.emit(NewBotEvent::Create(Box::new(req), Box::new(Submitted::of(&self.draft, &name))));
            }
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }

    fn set_face(&mut self, face: Face, cx: &mut Context<Self>) {
        self.draft.face = face;
        cx.notify();
    }

    fn templates(&self, cx: &mut Context<Self>) -> Div {
        let cards = TEMPLATES.iter().enumerate().map(|(i, t)| {
            let on = self.draft.template == Some(i);
            div()
                .id(("new-bot-template", i))
                .flex_1()
                .min_w_0()
                .px(px(10.))
                .py(px(9.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .rounded(px(10.))
                .cursor_pointer()
                .bg(SURFACE)
                .shadow(vec![ui::ring(if on { TEXT } else { HAIRLINE }, if on { 1.5 } else { 1. })])
                .when(!on, |d| d.hover(|s| s.bg(FILL_1)))
                .child(div().text_size(px(12.5)).line_height(px(16.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(t.title))
                .child(div().text_size(px(11.5)).line_height(px(15.)).text_color(TEXT_3).child(t.line))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.start_from(&TEMPLATES[i], window, cx)))
        });
        div().flex().gap(px(8.)).children(cards)
    }

    fn face_block(&self, cx: &mut Context<Self>) -> Div {
        let face = self.draft.face;
        let eyes = Eyes::ALL.into_iter().enumerate().map(|(i, e)| {
            let on = face.eyes == e;
            div()
                .id(("new-bot-eyes", i))
                .size(px(36.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(10.))
                .cursor_pointer()
                .when(on, |d| d.bg(SURFACE).shadow(vec![ui::ring(TEXT, 1.5)]))
                .when(!on, |d| d.hover(|s| s.bg(FILL_2)))
                .child(ui::bot_face(Face { eyes: e, tone: face.tone }, 28., Light::Off, false))
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(e.label()).build(window, cx))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_face(Face { eyes: e, ..this.draft.face }, cx)))
        });
        let tones = FaceTone::ALL.into_iter().enumerate().map(|(i, t)| {
            let on = face.tone == t;
            div()
                .id(("new-bot-tone", i))
                .size(px(24.))
                .rounded_full()
                .cursor_pointer()
                .bg(rgb(t.hex()))
                .when(on, |d| d.shadow(vec![ui::ring(SURFACE, 2.), ui::ring(TEXT, 3.5)]))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_face(Face { tone: t, ..this.draft.face }, cx)))
        });
        let label = |s: &'static str| div().w(px(44.)).flex_none().text_size(px(12.)).text_color(TEXT_2).child(s);
        let shuffle = self.from.is_some().then(|| {
            ui::button("new-bot-shuffle", Variant::Ghost, Some("sparkle"), "Shuffle mark")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_face(shuffled(seed()), cx)))
        });
        let preview = div().flex().flex_col().items_center().gap(px(6.)).child(ui::bot_face(face, 64., Light::Off, false)).children(shuffle);
        div().flex().items_center().gap(px(18.)).child(preview).child(
            div().flex().flex_col().gap(px(10.)).child(div().flex().items_center().child(label("Eyes")).child(div().flex().gap(px(2.)).children(eyes))).child(
                div()
                    .flex()
                    .items_center()
                    .child(label("Tone"))
                    .child(div().flex().items_center().gap(px(8.)).children(tones))
                    .child(div().ml(px(10.)).text_size(px(12.)).text_color(TEXT_2).child(face.tone.label())),
            ),
        )
    }

    fn code_work(&self, cx: &mut Context<Self>) -> Div {
        let work = self.draft.code_work;
        let picker = ui::segmented_control(
            "new-bot-code-work",
            &CodeWork::ALL,
            work,
            false,
            cx.listener(|this, w: &CodeWork, _, cx| {
                this.draft.code_work = *w;
                cx.notify();
            }),
        );
        field("When it needs code changed", picker)
    }
}

/// A seed for Shuffle that differs press to press.
fn seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as u64 / 1000)
}

/// What turning `from` into a bot keeps, as the dialog lists it.
fn carries_over(from: &FromAutomation) -> Div {
    let trigger = if from.webhook {
        "The webhook becomes a wake, with the same URL \u{2014} nothing to change where it's called from."
    } else {
        "The schedule becomes a wake, at the same times."
    };
    let lines = [
        "The prompt becomes the first draft of its soul. You'll go over it together in the first chat.",
        trigger,
        "Memory starts empty. Past runs aren't turned into facts.",
    ];
    field(
        "What carries over",
        div().flex().flex_col().gap(px(6.)).children(lines.map(|l| {
            div()
                .flex()
                .gap(px(8.))
                .text_size(px(13.))
                .text_color(TEXT_2)
                .child(div().text_color(TEXT_3).child("\u{2022}"))
                .child(div().flex_1().min_w_0().child(l))
        })),
    )
}

fn field(label: &'static str, control: impl IntoElement) -> Div {
    div().flex().flex_col().gap(px(6.)).child(ui::field_label(label)).child(control)
}

impl Render for NewBotForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.sending != Sending::Idle;
        let from = self.from.clone();
        let (title, line) = match &from {
            Some(f) => (
                format!("Turn \u{201c}{}\u{201d} into a bot", f.name),
                format!("It keeps the prompt and the {}, and gains a name, a soul, a memory and a home chat.", if f.webhook { "webhook" } else { "schedule" }),
            ),
            None => ("New bot".into(), "Pick a starting point and a face. You'll write its soul together in the first chat.".into()),
        };
        let close = ui::icon_button("new-bot-close", "x").on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewBotEvent::Close)));
        let header = div()
            .flex()
            .items_start()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(title))
                    .child(div().text_size(px(13.)).text_color(TEXT_2).child(line)),
            )
            .child(close);
        let name = field("Name", ui::field_box().child(Input::new(&self.name).appearance(false).flex_1().mx(px(-10.))))
            .children(self.error.clone().map(|e| div().text_size(px(12.)).text_color(FAILED_TEXT).child(e)));
        let job = field(
            "What it does",
            ui::field_box().h_auto().py(px(9.)).items_start().child(div().flex_1().mx(px(-10.)).my(px(-8.)).child(Textarea::new(&self.job).appearance(false))),
        );
        let runs_on = div()
            .flex()
            .items_center()
            .child(div().flex_1().text_size(px(13.)).text_color(TEXT).child("Runs on"))
            .child(div().flex().items_center().gap(px(6.)).text_size(px(13.)).text_color(TEXT_2).child(icon("laptop", 14., TEXT_3)).child("This Mac"));
        let max_h = window.viewport_size().height - px(2. * SHEET_TOP);
        let body = div().id("new-bot-scroll").flex_1().min_h_0().overflow_y_scroll().px(px(24.)).flex().flex_col().gap(px(18.));
        let body = match &from {
            Some(f) => body.child(self.face_block(cx)).child(name).child(carries_over(f)).child(self.code_work(cx)),
            None => body.child(self.templates(cx)).child(self.face_block(cx)).child(name).child(job).child(runs_on).child(self.code_work(cx)),
        };
        let (go, going) = if from.is_some() { ("Turn into bot", "Turning\u{2026}") } else { ("Create and chat", "Creating\u{2026}") };
        let note = from.is_some().then(|| {
            div()
                .flex_1()
                .text_size(px(12.))
                .text_color(TEXT_3)
                .child("The automation becomes the bot's wake, so it doesn't run twice. There's no way back: pause or delete the bot instead.")
        });
        let cancel = ui::large(ui::button("new-bot-cancel", Variant::Secondary, None, "Cancel"))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewBotEvent::Close)));
        let submit = ui::large(ui::button("new-bot-create", Variant::Primary, None, if busy { going } else { go }))
            .when(!busy, |d| d.child(ui::button_kbd("⌘↵")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.submit(cx))))
            .when(busy, |d| d.opacity(0.5).cursor_default());
        ui::sheet(div().w(px(WIDTH)).max_h(max_h).pt(px(20.)).pb(px(20.)).flex().flex_col().gap(px(18.)))
            .id("new-bot")
            .rounded(px(R_DIALOG))
            .occlude()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "enter" && ev.keystroke.modifiers.platform {
                    this.submit(cx);
                }
            }))
            .child(header.px(px(24.)))
            .child(body)
            .child(footer(div().children(note), cancel, submit).px(px(24.)))
    }
}

impl Desktop {
    pub(crate) fn reset_new_bot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.bot_screens.new_bot.update(cx, |f, cx| f.reset(None, window, cx));
    }

    pub(crate) fn open_new_bot_from(&mut self, start: &'static Template, window: &mut Window, cx: &mut Context<Self>) {
        self.open(crate::desktop::chrome::Overlay::NewBot, window, cx);
        self.bot_screens.new_bot.update(cx, |f, cx| f.reset(Some(start), window, cx));
    }

    /// The dialog that turns automation `id` into a bot.
    pub(crate) fn open_turn_into_bot(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.agents.automations.items.iter().find(|a| a.id == id) else { return };
        let from = FromAutomation { id: a.id.clone(), name: a.name.clone(), webhook: a.webhook };
        self.close_menus(cx);
        self.open(crate::desktop::chrome::Overlay::NewBot, window, cx);
        self.bot_screens.new_bot.update(cx, |f, cx| f.reset_from(from, window, cx));
    }

    pub(crate) fn new_bot_view(&mut self, cx: &mut Context<Self>) -> Div {
        let form = self.bot_screens.new_bot.clone();
        let bots = self.agents.bots.bots.clone();
        form.update(cx, |f, _| f.bots = bots);
        div().absolute().top(px(SHEET_TOP)).left_0().right_0().flex().justify_center().child(form)
    }

    pub(crate) fn on_new_bot_event(&mut self, form: &Entity<NewBotForm>, ev: &NewBotEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            NewBotEvent::Close => self.close_overlay(window, cx),
            NewBotEvent::Create(req, submitted) => {
                let id = self.outbox.local.bot_create(req);
                self.bot_screens.creating.insert(id.clone(), (**submitted).clone());
                form.update(cx, |f, cx| {
                    f.sending = Sending::Sent(id);
                    cx.notify();
                });
            }
        }
    }

    /// Takes pocketd's answer to the dialog's `bot.create`: an ack selects the bot once listed, with the choices the
    /// create was submitted with, and closes the dialog if it still shows that create; a refusal shows under the name,
    /// or as a toast once the dialog moved on. False when the answer isn't the dialog's.
    pub(crate) fn new_bot_reply(&mut self, request: &str, error: Option<&BotError>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let form = self.bot_screens.new_bot.clone();
        let here = matches!(&form.read(cx).sending, Sending::Sent(id) if id == request);
        if error.is_some() && !here {
            self.bot_screens.creating.remove(request);
            return false;
        }
        let Some(submitted) = self.bot_screens.creating.remove(request) else { return false };
        if here {
            form.update(cx, |f, cx| {
                f.sending = Sending::Idle;
                f.error = error.map(crate::bots::reply_message);
                cx.notify();
            });
        }
        if error.is_none() {
            if here && self.overlay == Some(crate::desktop::chrome::Overlay::NewBot) {
                self.close_overlay(window, cx);
            }
            self.await_created_bot(submitted.name, submitted.follow_up, window, cx);
        }
        cx.notify();
        true
    }
}
