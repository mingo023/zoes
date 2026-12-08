//! The Create bot screen in the Bots page's chat pane: a face, a name and a job, the project it belongs to, and where
//! its code work lands; under it, cards that fill the form.

pub(crate) mod draft;

use self::draft::{Draft, FromAutomation, Submitted, TEMPLATES, Template, card_of, request, shuffled, turn_request};
use crate::bots::soul::settings::CodeWork;
use crate::desktop::Desktop;
use agents::bots::{BotError, BotInfo, NewBot};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::{Eyes, Face, FaceTone, Light, Variant};

const EDITOR_WIDTH: f32 = 420.;
const STRIP_HEIGHT: f32 = 38.;
const CARD_WIDTH: f32 = 256.;
const CARD_HEIGHT: f32 = 112.;
const NO_NAME: &str = "New bot";

/// Where the screen's `bot.create` stands. Enter reaches both the name field and the screen, so a create asked for and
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
    /// The automation the screen turns into a bot; none makes a new one.
    from: Option<FromAutomation>,
    bots: Vec<BotInfo>,
    /// The projects on this Mac a bot can belong to, as (path, name).
    projects: Vec<(String, String)>,
    pub(crate) project_menu: bool,
    sending: Sending,
    pub(crate) error: Option<String>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<NewBotEvent> for NewBotForm {}

impl NewBotForm {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
        let job = cx.new(|cx| TextareaState::new(window, cx).placeholder("What it does, in a sentence or two").auto_grow(2, 10));
        let subs = vec![
            cx.subscribe(&name, |this, _, ev: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.submit(cx);
                } else {
                    this.error = None;
                }
                this.edited(cx);
            }),
            cx.subscribe(&job, |this, _, _: &InputEvent, cx| this.edited(cx)),
        ];
        Self {
            name,
            job,
            draft: Draft::default(),
            from: None,
            bots: Vec::new(),
            projects: Vec::new(),
            project_menu: false,
            sending: Sending::Idle,
            error: None,
            _subs: subs,
        }
    }

    fn name(&self, cx: &App) -> String {
        self.name.read(cx).value().to_string()
    }

    fn job(&self, cx: &App) -> String {
        self.job.read(cx).value().to_string()
    }

    /// A field changed: the card picked stays picked only while the fields are still its own.
    fn edited(&mut self, cx: &mut Context<Self>) {
        self.draft.template = self.draft.selection(&self.name(cx), &self.job(cx));
        cx.notify();
    }

    pub(crate) fn reset(&mut self, start: Option<&Template>, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = Draft::default();
        self.from = None;
        self.sending = Sending::Idle;
        self.error = None;
        self.project_menu = false;
        match (start, start.and_then(card_of)) {
            (_, Some(card)) => self.pick_card(card, window, cx),
            (Some(t), None) => {
                self.draft.face = t.face;
                self.draft.code_work = t.code_work;
                self.fill(t.name, t.job, window, cx);
            }
            (None, None) => self.fill("", "", window, cx),
        }
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    /// Opens the screen on turning `from` into a bot, named as the automation is, with a shuffled face.
    pub(crate) fn reset_from(&mut self, from: FromAutomation, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = Draft { face: shuffled(seed()), ..Draft::default() };
        self.sending = Sending::Idle;
        self.error = None;
        self.project_menu = false;
        self.fill(&from.name, "", window, cx);
        self.from = Some(from);
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    fn pick_card(&mut self, card: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = self.draft.picked(card);
        self.error = None;
        self.fill(TEMPLATES[card].name, TEMPLATES[card].job, window, cx);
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
        let job = self.job(cx);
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
        self.edited(cx);
    }

    fn set_project(&mut self, project: Option<String>, cx: &mut Context<Self>) {
        self.draft.project = project;
        self.project_menu = false;
        cx.notify();
    }

    /// The strip on top: the face and name as they stand, and Cancel when there is a bot to go back to.
    fn strip(&self, cx: &mut Context<Self>) -> Div {
        let name = self.name(cx);
        let name = name.trim();
        let cancel = (!self.bots.is_empty()).then(|| {
            ui::button("create-bot-cancel", Variant::Ghost, None, "Cancel").h(px(28.)).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                if this.sending == Sending::Idle {
                    cx.emit(NewBotEvent::Close);
                }
            }))
        });
        div()
            .h(px(STRIP_HEIGHT))
            .flex_none()
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_b(px(0.5))
            .border_color(SEPARATOR)
            .child(ui::bot_face(self.draft.face, 18., Light::Off, false))
            .child(div().flex_1().min_w_0().truncate().text_size(px(14.)).text_color(if name.is_empty() { TEXT_3 } else { TEXT }).child(if name.is_empty() {
                NO_NAME.to_string()
            } else {
                name.to_string()
            }))
            .children(cancel)
    }

    fn tone_row(&self, cx: &mut Context<Self>) -> Div {
        let tones = FaceTone::ALL.into_iter().enumerate().map(|(i, t)| {
            let on = self.draft.face.tone == t;
            div()
                .id(("create-bot-tone", i))
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(
                    div()
                        .size(px(24.))
                        .p(px(2.))
                        .rounded_full()
                        .border_1()
                        .border_color(if on { Hsla::from(TEXT) } else { gpui_kit::transparent_black() })
                        .child(div().size_full().rounded_full().bg(rgb(t.hex()))),
                )
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(t.label()).build(window, cx))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_face(Face { tone: t, ..this.draft.face }, cx)))
        });
        div().flex().justify_center().gap(px(4.)).children(tones)
    }

    fn eyes_row(&self, cx: &mut Context<Self>) -> Div {
        let face = self.draft.face;
        let eyes = Eyes::ALL.into_iter().enumerate().map(|(i, e)| {
            let on = face.eyes == e;
            div()
                .id(("create-bot-eyes", i))
                .size(px(33.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(9.))
                .cursor_pointer()
                .when(on, |d| d.bg(FILL_2).shadow(vec![ui::ring(TEXT, 1.5)]))
                .when(!on, |d| d.hover(|s| s.bg(FILL_2)))
                .child(ui::bot_face(Face { eyes: e, tone: face.tone }, 24., Light::Off, false))
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(e.label()).build(window, cx))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_face(Face { eyes: e, ..this.draft.face }, cx)))
        });
        div().flex().flex_wrap().justify_center().gap(px(2.)).children(eyes)
    }

    fn project_field(&self, cx: &mut Context<Self>) -> Div {
        let open = self.project_menu;
        let chosen = self.draft.project.as_deref();
        let label = chosen.and_then(|p| self.projects.iter().find(|(path, _)| path == p)).map(|(_, name)| name.clone());
        let name = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(px(13.5))
            .text_color(if label.is_some() { TEXT } else { TEXT_3 })
            .child(label.unwrap_or_else(|| "No project".into()));
        let trigger = ui::popover_trigger(
            ui::field_box().cursor_pointer().child(icon("folder", 14., TEXT_3)).child(name).child(icon("chevron-down", 13., TEXT_3)),
            open,
            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.project_menu = true;
                cx.notify();
            }),
        );
        let rows = std::iter::once((None, "No project".to_string()))
            .chain(self.projects.iter().map(|(path, name)| (Some(path.clone()), name.clone())))
            .enumerate()
            .map(|(i, (path, name))| {
                let on = path.as_deref() == chosen;
                ui::menu_pick(("create-bot-project", i), icon("folder", 14., TEXT_3), &name, on)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_project(path.clone(), cx)))
            });
        let menu = ui::pop(div().id("create-bot-project-menu"))
            .w(px(280.))
            .max_h(px(280.))
            .overflow_y_scroll()
            .p(px(5.))
            .flex()
            .flex_col()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.project_menu = false;
                cx.notify();
            }))
            .children(rows);
        field("Project", trigger).relative().children(open.then(|| ui::dropdown(64., menu)))
    }

    fn code_work(&self, cx: &mut Context<Self>) -> Div {
        let picker = ui::segmented_control(
            "create-bot-code-work",
            &CodeWork::ALL,
            self.draft.code_work,
            false,
            cx.listener(|this, w: &CodeWork, _, cx| {
                this.draft.code_work = *w;
                this.edited(cx);
            }),
        );
        field("When it needs code changed", picker)
    }

    fn starts(&self, cx: &mut Context<Self>) -> Div {
        let cards = TEMPLATES.iter().enumerate().map(|(i, t)| {
            let on = self.draft.template == Some(i);
            div()
                .id(("create-bot-start", i))
                .w(px(CARD_WIDTH))
                .h(px(CARD_HEIGHT))
                .flex_none()
                .p(px(16.))
                .flex()
                .gap(px(16.))
                .rounded(px(12.))
                .cursor_pointer()
                .border_1()
                .border_color(if on { ACCENT_RING } else { HAIRLINE })
                .when(on, |d| d.bg(ACCENT_BG))
                .when(!on, |d| d.hover(|s| s.bg(FILL_1)))
                .child(div().flex_none().child(ui::bot_face(t.face, 42., Light::Off, false)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().text_size(px(16.)).line_height(px(22.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(t.title))
                        .child(div().text_size(px(14.)).line_height(px(20.)).text_color(TEXT_2).child(t.line)),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.pick_card(i, window, cx)))
        });
        div()
            .flex_none()
            .pb(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().px(px(24.)).text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(TEXT_3).child("Start from"))
            .child(div().id("create-bot-starts").px(px(24.)).overflow_x_scroll().flex().gap(px(12.)).children(cards))
    }
}

/// A seed for Shuffle that differs press to press.
fn seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as u64 / 1000)
}

/// What turning `from` into a bot keeps, as the screen lists it.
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.sending != Sending::Idle;
        let from = self.from.clone();
        let heading = from.as_ref().map(|f| {
            let kept = if f.webhook { "webhook" } else { "schedule" };
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .text_center()
                .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(format!("Turn \u{201c}{}\u{201d} into a bot", f.name)))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(TEXT_2)
                        .child(format!("It keeps the prompt and the {kept}, and gains a name, a soul, a memory and a home chat.")),
                )
        });
        let shuffle = from.is_some().then(|| {
            ui::button("create-bot-shuffle", Variant::Ghost, Some("sparkle"), "Shuffle mark")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_face(shuffled(seed()), cx)))
        });
        let face = div().flex().flex_col().items_center().gap(px(6.)).pb(px(4.)).child(ui::bot_face(self.draft.face, 72., Light::Off, false)).children(shuffle);
        let name = field("Name", ui::field_box().child(Input::new(&self.name).appearance(false).flex_1().mx(px(-10.))));
        let job = field(
            "What should it do",
            ui::field_box()
                .h_auto()
                .min_h(px(64.))
                .py(px(9.))
                .items_start()
                .child(div().flex_1().mx(px(-10.)).my(px(-8.)).child(Textarea::new(&self.job).appearance(false))),
        );
        let error = self.error.clone().map(|e| div().text_center().text_size(px(12.)).text_color(FAILED_TEXT).child(e));
        let (go, going) = if from.is_some() { ("Turn into bot", "Turning\u{2026}") } else { ("Create", "Creating\u{2026}") };
        let submit = ui::large(ui::button("create-bot-create", Variant::Primary, None, if busy { going } else { go }))
            .min_w(px(132.))
            .justify_center()
            .when(!busy, |d| d.child(ui::button_kbd("⌘↵")).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.submit(cx))))
            .when(busy, |d| d.opacity(0.5).cursor_default());
        let note = from.is_some().then(|| {
            div()
                .text_center()
                .text_size(px(12.))
                .text_color(TEXT_3)
                .child("The automation becomes the bot's wake, so it doesn't run twice. There's no way back: pause or delete the bot instead.")
        });
        let editor = div()
            .w_full()
            .max_w(px(EDITOR_WIDTH))
            .flex()
            .flex_col()
            .gap(px(14.))
            .children(heading)
            .child(face)
            .child(self.tone_row(cx))
            .child(self.eyes_row(cx))
            .child(name)
            .when(from.is_none(), |d| d.child(job))
            .when(from.is_none() && !self.projects.is_empty(), |d| d.child(self.project_field(cx)))
            .when_some(from.as_ref(), |d, f| d.child(carries_over(f)))
            .child(self.code_work(cx))
            .children(error)
            .child(div().flex().justify_center().child(submit))
            .children(note);
        let scroll = div().id("create-bot-scroll").flex_1().min_h_0().overflow_y_scroll().child(
            div()
                .min_h_full()
                .w_full()
                .flex()
                .flex_col()
                .child(div().flex_1().w_full().p(px(24.)).flex().flex_col().items_center().justify_center().child(editor))
                .when(from.is_none(), |d| d.child(self.starts(cx))),
        );
        div()
            .id("create-bot")
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "enter" && ev.keystroke.modifiers.platform {
                    this.submit(cx);
                }
            }))
            .child(self.strip(cx))
            .child(scroll)
    }
}

impl Desktop {
    /// Shows Create bot in the Bots page's chat pane, blank or filled from `start`.
    pub(crate) fn open_create_bot(&mut self, start: Option<&'static Template>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.show_create_bot(window, cx) {
            return;
        }
        self.bot_screens.new_bot.update(cx, |f, cx| f.reset(start, window, cx));
    }

    fn show_create_bot(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.agents.bots_v2_offered() {
            return false;
        }
        (self.bot_screens.create, self.bot_screens.focused) = (true, None);
        self.open_bots(window, cx);
        cx.notify();
        true
    }

    /// Create bot on turning automation `id` into a bot.
    pub(crate) fn open_turn_into_bot(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.agents.automations.items.iter().find(|a| a.id == id) else { return };
        let from = FromAutomation { id: a.id.clone(), name: a.name.clone(), webhook: a.webhook };
        self.close_menus(cx);
        if !self.show_create_bot(window, cx) {
            return;
        }
        self.bot_screens.new_bot.update(cx, |f, cx| f.reset_from(from, window, cx));
    }

    /// The Bots page's chat pane while Create bot shows.
    pub(crate) fn create_bot_pane(&mut self, cx: &mut Context<Self>) -> Div {
        let form = self.bot_screens.new_bot.clone();
        let bots = self.agents.bots.bots.clone();
        let projects = self.store.projects_on(None);
        form.update(cx, |f, _| (f.bots, f.projects) = (bots, projects));
        div().flex_1().min_h_0().child(form)
    }

    /// Esc on Create bot: shuts the project menu, else goes back to the bots when there are some and no create is
    /// pending. False when the screen has no use for it.
    pub(crate) fn escape_create_bot(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.bot_screens.create {
            return false;
        }
        let form = self.bot_screens.new_bot.clone();
        if form.read(cx).project_menu {
            form.update(cx, |f, cx| {
                f.project_menu = false;
                cx.notify();
            });
            return true;
        }
        if self.agents.bots.bots.is_empty() {
            return false;
        }
        form.update(cx, |f, cx| {
            if f.sending == Sending::Idle {
                cx.emit(NewBotEvent::Close);
            }
        });
        true
    }

    pub(crate) fn on_new_bot_event(&mut self, form: &Entity<NewBotForm>, ev: &NewBotEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            NewBotEvent::Close => {
                self.bot_screens.create = false;
                self.settle_shown_bot(window, cx);
                cx.notify();
            }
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

    /// Takes pocketd's answer to the screen's `bot.create`: an ack selects the bot once listed, with the choices the
    /// create was submitted with, and leaves Create bot if it still shows that create; a refusal shows above the button,
    /// or as a toast once the screen moved on. False when the answer isn't the screen's.
    pub(crate) fn new_bot_reply(&mut self, request: &str, error: Option<&BotError>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let form = self.bot_screens.new_bot.clone();
        let here = self.bot_screens.create && matches!(&form.read(cx).sending, Sending::Sent(id) if id == request);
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
            if here {
                self.bot_screens.create = false;
                form.update(cx, |f, cx| {
                    (f.draft, f.from) = (Draft::default(), None);
                    f.fill("", "", window, cx);
                });
            }
            self.await_created_bot(submitted.name, submitted.follow_up, window, cx);
        }
        cx.notify();
        true
    }
}
