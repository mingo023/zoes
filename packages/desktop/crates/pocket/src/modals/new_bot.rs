pub(crate) mod draft;

use self::draft::{Draft, FromAutomation, Submitted, glyph, request, shuffled, turn_request};
use crate::bots::keys::Roving;
use crate::bots::tasks::ids::segment;
use crate::bots::tasks::{off, small};
use crate::bots::writes::{CHECKING, CUT_OFF, Write, Writes};
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::modals::bot_fields::Choices;
use crate::modals::focus::{filled_stop, mark, stop};
use agents::bots::work::WorkStarter;
use agents::bots::{BotError, BotInfo, NewBot};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::{Acc, Body, Look, Mood, Variant};

const WIDTH: f32 = 520.;
const LOOK_WIDTH: f32 = 440.;
const GAP: f32 = 14.;
/// The ×'s width, kept free on the other side of a centred title.
const CLOSE: f32 = 28.;
/// Below this window width the accessories wrap freely and the colours take two rows.
const NARROW_PICKER: f32 = 432.;
/// In a window this narrow or this low only the starters scroll, and the look picker takes their place.
const COMPACT: (f32, f32) = (500., 740.);
/// Below this window width a starter's schedule takes two lines and Name has no room for its placeholder.
const TINY: f32 = 360.;
const NAME_YOUR_BOT: &str = "Name your bot";
/// What the starters take in two columns, held while they load so the sheet stays put.
const ROLES: f32 = 262.;

/// Where the sheet's `bot.create` stands. One asked for and not yet sent already holds off a second.
#[derive(Default, PartialEq)]
enum Sending {
    #[default]
    Idle,
    Asked,
    Sent(String),
    /// The connection dropped before the answer.
    Unsure(String),
}

/// Where reading the starters stands; a pocketd from before them offers none.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Came {
    Unoffered,
    Loading,
    Failed,
    Listed,
}

impl Came {
    fn of(offered: bool, listed: bool, failed: bool) -> Self {
        match (offered, listed, failed) {
            (false, ..) => Came::Unoffered,
            (_, true, _) => Came::Listed,
            (_, _, true) => Came::Failed,
            _ => Came::Loading,
        }
    }
}

pub(crate) enum NewBotEvent {
    Close,
    ReadStarters,
    Create(Box<NewBot>, Box<Submitted>),
}

fn look_key(bot: &str) -> String {
    format!("look-{bot}")
}

fn tile_at(look: Look) -> (usize, usize) {
    (Acc::ALL.iter().position(|a| *a == look.acc).unwrap_or_default(), Body::ALL.iter().position(|b| *b == look.body).unwrap_or_default())
}

pub(crate) struct NewBotForm {
    name: Entity<InputState>,
    draft: Draft,
    pub(crate) choices: Choices,
    /// The automation the sheet turns into a bot; none makes a new one.
    from: Option<FromAutomation>,
    bots: Vec<BotInfo>,
    /// What pocketd offers to start a bot from.
    starters: Vec<WorkStarter>,
    came: Came,
    starters_scroll: ScrollHandle,
    picker_scroll: ScrollHandle,
    tiny: bool,
    /// The look's picker shows.
    picking: bool,
    /// Name takes the focus at the next render.
    to_name: bool,
    acc: Roving,
    body: Roving,
    writes: Writes,
    sending: Sending,
    error: Option<String>,
    /// pocketd refused the last create.
    failed: bool,
    _subs: Vec<Subscription>,
}

impl EventEmitter<NewBotEvent> for NewBotForm {}

impl NewBotForm {
    pub(crate) fn new(writes: Writes, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(NAME_YOUR_BOT));
        let typed = |this: &mut Self, _, ev: &InputEvent, cx: &mut Context<Self>| {
            if let InputEvent::Change = ev {
                (this.error, this.failed) = (None, false);
                cx.notify();
            }
        };
        let subs = vec![cx.subscribe(&name, typed)];
        Self {
            name,
            draft: Draft::default(),
            choices: Choices::default(),
            from: None,
            bots: Vec::new(),
            starters: Vec::new(),
            came: Came::Unoffered,
            starters_scroll: ScrollHandle::new(),
            picker_scroll: ScrollHandle::new(),
            tiny: false,
            picking: false,
            to_name: false,
            acc: Roving::new(cx),
            body: Roving::new(cx),
            writes,
            sending: Sending::Idle,
            error: None,
            failed: false,
            _subs: subs,
        }
    }

    fn name(&self, cx: &App) -> String {
        self.name.read(cx).value().to_string()
    }

    /// Whether Edit look is open in a new bot's sheet.
    pub(crate) fn picking(&self) -> bool {
        self.picking
    }

    /// Shuts Edit look, back to Name.
    pub(crate) fn stop_picking(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.picking) {
            self.to_name = true;
            cx.notify();
        }
    }

    /// The connection dropped, and with it the answer to a create.
    pub(crate) fn cut_off(&mut self, cx: &mut Context<Self>) {
        if let Sending::Sent(id) = &self.sending {
            self.sending = Sending::Unsure(id.clone());
        }
        cx.notify();
    }

    /// Opens on a new bot with a fresh look, landing in `folder` if a folder's + opened it.
    pub(crate) fn reset(&mut self, folder: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let harness = self.choices.default_harness();
        self.start(Draft { look: Look { body: Body::Mint, acc: Acc::None }, folder, harness, ..Draft::default() }, "", window, cx);
        self.from = None;
    }

    /// Opens on bot `bot`'s look and name, to change them.
    pub(crate) fn reset_edit(&mut self, bot: &BotInfo, window: &mut Window, cx: &mut Context<Self>) {
        self.start(Draft { look: Look::decode(&bot.avatar), editing: Some(bot.id.clone()), ..Draft::default() }, &bot.name.clone(), window, cx);
        self.from = None;
        self.writes.forget(&look_key(&bot.id));
        self.acc.focus(window, cx);
    }

    /// Opens on turning `from` into a bot, named as the automation is.
    pub(crate) fn reset_from(&mut self, from: FromAutomation, window: &mut Window, cx: &mut Context<Self>) {
        self.start(Draft { look: shuffled(seed()), ..Draft::default() }, &from.name.clone(), window, cx);
        self.from = Some(from);
    }

    fn start(&mut self, draft: Draft, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = draft;
        self.sending = Sending::Idle;
        (self.error, self.failed, self.picking, self.to_name) = (None, false, false, false);
        let (acc, body) = tile_at(self.draft.look);
        self.acc.go(acc);
        self.body.go(body);
        self.starters_scroll.set_offset(Point::default());
        self.picker_scroll.set_offset(Point::default());
        self.name.update(cx, |s, cx| {
            s.set_value(name.to_string(), window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sending != Sending::Idle || self.writes.down() {
            return;
        }
        (self.error, self.failed) = (None, false);
        let name = self.name(cx);
        if let Some(bot) = self.draft.editing.as_ref().and_then(|id| self.bots.iter().find(|b| b.id == *id)) {
            match draft::edit(bot, self.draft.look, &name, &self.bots) {
                Ok(Some(patch)) => {
                    let (of, held, wants) = (bot.id.clone(), bot.id.clone(), patch.clone());
                    let has = move |b: &BotInfo| wants.name.as_ref().is_none_or(|n| *n == b.name) && wants.avatar.as_ref().is_none_or(|a| *a == b.avatar);
                    let write = Write::new(look_key(&of), format!("save {}’s look", bot.name), move |out| out.bot_update(&of, &patch))
                        .on(Overlay::NewBot)
                        .landed(move |a| a.bots.bot(&held).is_some_and(&has));
                    self.writes.send(write, cx);
                }
                Ok(None) => cx.emit(NewBotEvent::Close),
                Err(e) => self.error = Some(e),
            }
            cx.notify();
            return;
        }
        if let Some(e) = draft::too_long(&name).filter(|_| self.from.is_none()) {
            self.error = Some(e);
            cx.notify();
            return;
        }
        if self.from.is_none() && self.draft.harness.is_none() {
            self.error = Some("Connect an installed agent that supports bots first.".into());
            cx.notify();
            return;
        }
        let req = match &self.from {
            Some(from) => turn_request(&self.draft, &name, from, &self.bots),
            None => request(&self.draft, &name, &self.bots),
        };
        match req {
            Ok(req) => {
                self.sending = Sending::Asked;
                self.name.update(cx, |s, cx| s.focus(window, cx));
                cx.emit(NewBotEvent::Create(Box::new(req), Box::new(Submitted::of(&self.draft, &name))));
            }
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }

    fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        self.draft.look = look;
        cx.notify();
    }

    fn accessories(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let look = self.draft.look;
        let mut tiles = Acc::ALL.into_iter().enumerate().map(|(i, acc)| {
            let on = look.acc == acc;
            self.acc
                .row(i, div().id(SharedString::from(format!("new-bot-accessory-{}", acc.key()))))
                .size(px(50.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .when(on, |d| d.bg(ACCENT_TINT).border_1().border_color(ACCENT_RING))
                .when(!on, |d| d.hover(|s| s.bg(FILL_2)))
                .child(ui::mascot(Look { acc, ..look }, 40., Mood::Idle))
                .tooltip(move |window, cx| Tooltip::new(acc.label()).build(window, cx))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.acc.go(i);
                    this.set_look(Look { acc, ..this.draft.look }, cx)
                }))
        });
        let row = || div().flex().flex_wrap().gap(px(if narrow { 3. } else { 4. })).justify_center();
        let rows = if narrow {
            row().children(tiles)
        } else {
            div().flex().flex_col().gap(px(8.)).child(row().children(tiles.by_ref().take(7))).child(row().children(tiles))
        };
        let scroll = self.picker_scroll.clone();
        self.acc.keys(rows, Acc::ALL.len(), move |_| scroll.scroll_to_top_of_item(0))
    }

    fn colours(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let look = self.draft.look;
        let mut swatches = Body::ALL.into_iter().enumerate().map(|(i, body)| {
            self.body
                .row(i, div().id(SharedString::from(format!("new-bot-colour-{}", body.key()))))
                .size(px(28.))
                .rounded_full()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(look.body == body, |d| d.border_2().border_color(ACCENT_RING))
                .child(div().size(px(22.)).rounded_full().bg(body.tint()))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.body.go(i);
                    this.set_look(Look { body, ..this.draft.look }, cx)
                }))
        });
        let across = if narrow { Body::ALL.len() / 2 } else { Body::ALL.len() };
        let rows: Vec<Div> = (0..Body::ALL.len() / across)
            .map(|_| div().flex().children(swatches.by_ref().take(across).map(|s| div().flex_1().flex().justify_center().child(s)).collect::<Vec<_>>()))
            .collect();
        let rows = div().mt(px(12.)).pt(px(12.)).border_t_1().border_color(SEPARATOR).flex().flex_col().gap(px(4.)).children(rows);
        let scroll = self.picker_scroll.clone();
        self.body.keys(rows, Body::ALL.len(), move |_| scroll.scroll_to_bottom())
    }

    fn picker(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let narrow = window.viewport_size().width < px(NARROW_PICKER);
        div().flex_none().p(px(12.)).rounded(px(12.)).bg(FILL_1).child(self.accessories(narrow, cx)).child(self.colours(narrow, cx))
    }

    /// The jobs to start from, in two columns, one under the other while `narrow`.
    fn roles(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let picked = self.starters.iter().find(|s| Some(&s.key) == self.draft.starter.as_ref());
        let card = |row: usize, s: &WorkStarter, cx: &mut Context<Self>| {
            let (key, on) = (s.key.clone(), picked.is_some_and(|p| p.key == s.key));
            stop(div().id(SharedString::from(format!("new-bot-role-{}", segment(&s.key)))))
                .flex_1()
                .min_w_0()
                .p(px(11.))
                .rounded(px(12.))
                .border_1()
                .cursor_pointer()
                .map(|d| if on { d.bg(ACCENT_TINT).border_color(ACCENT_RING) } else { d.bg(FILL_1).border_color(HAIRLINE).hover(|s| s.bg(FILL_2)) })
                .child(div().flex().items_center().gap(px(8.)).child(icon(glyph(&s.key), 16., TEXT)).child(
                    div().min_w_0().truncate().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(s.name.clone()),
                ))
                .child(div().mt(px(4.)).text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(s.purpose.clone()))
                .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                    this.draft.toggle_starter(&key);
                    this.starters_scroll.scroll_to_item(row);
                    if matches!(ev, ClickEvent::Mouse(_)) {
                        this.name.update(cx, |s, cx| s.focus(window, cx));
                    }
                    cx.notify();
                }))
        };
        let rows = self.starters.chunks(if narrow { 1 } else { 2 });
        let rows: Vec<Div> =
            rows.enumerate().map(|(i, row)| div().flex().flex_none().gap(px(8.)).children(row.iter().map(|s| card(i, s, cx)).collect::<Vec<_>>())).collect();
        let schedule =
            picked.filter(|s| !s.schedule.is_empty()).map(|s| format!("{} · Off.{}Turn it on in Automations.", s.schedule, if self.tiny { "\n" } else { " " }));
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .text_size(px(13.))
            .line_height(px(19.))
            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child("Choose a starter"))
            .child(div().text_size(px(12.)).text_color(TEXT_2).child("Optional"));
        let row = || div().flex_none().h(px(32.)).flex().items_center().justify_between().gap(px(8.)).text_size(px(13.)).text_color(TEXT_2);
        let instead = match self.came {
            Came::Loading => Some(row().h(px(ROLES)).justify_center().child("Loading starters…").child(mark("new-bot-roles-loading"))),
            Came::Failed => {
                let retry = small("new-bot-roles-retry", Variant::Secondary, None, "Retry");
                let retry = self.writes.press(
                    "",
                    retry,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.to_name = true;
                        cx.emit(NewBotEvent::ReadStarters)
                    }),
                );
                Some(row().text_color(FAILED_TEXT).child("Couldn’t load starters.").child(retry).child(mark("new-bot-roles-failed")))
            }
            _ => None,
        };
        let cards = div().id("new-bot-roles").min_h_0().overflow_y_scroll().track_scroll(&self.starters_scroll).flex().flex_col().gap(px(8.)).children(rows);
        div()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(head)
            .map(|d| match instead {
                Some(row) => d.child(row),
                None => d.child(cards),
            })
            .child(div().flex_none().h(px(if self.tiny { 34. } else { 17. })).text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).children(schedule))
    }

    fn name_field(&self) -> Div {
        let looking = self.draft.editing.is_some();
        div().flex_1().min_w_0().child(div().mb(px(6.)).text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child("Name")).child(
            ui::field_box()
                .id("new-bot-name")
                .h(px(38.))
                .px(px(12.))
                .flex()
                .items_center()
                .when(looking, |d| d.shadow(vec![ui::ring(SEPARATOR_STRONG, 1.)]))
                .child(Input::new(&self.name).appearance(false).p_0().text_size(px(14.)).text_color(TEXT)),
        )
    }

    fn mood(&self) -> Mood {
        let refused = self.error.is_some() || self.draft.editing.as_ref().is_some_and(|b| self.writes.failed(&look_key(b)));
        match (refused, self.sending != Sending::Idle) {
            (true, _) => Mood::Oops,
            (_, true) => Mood::Thinking,
            _ => Mood::Idle,
        }
    }

    /// A new bot's job, then its name beside its look, which opens the picker.
    fn new_body(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let size = window.viewport_size();
        let (narrow, compact) = (size.width.as_f32() < COMPACT.0, size.width.as_f32() <= COMPACT.0 || size.height.as_f32() <= COMPACT.1);
        let toggle = |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
            if this.picking {
                this.stop_picking(cx);
            } else {
                this.picking = true;
            }
            cx.notify();
        };
        let roles =
            (!(self.starters.is_empty() && matches!(self.came, Came::Unoffered | Came::Listed)) && !(compact && self.picking)).then(|| self.roles(narrow, cx));
        let face = div().id("new-bot-face").flex_none().cursor_pointer().child(ui::mascot(self.draft.look, 50., self.mood())).on_click(cx.listener(toggle));
        let edit = small("new-bot-look", Variant::Ghost, None, if self.picking { "Done" } else { "Edit look" })
            .h(px(38.))
            .rounded(px(19.))
            .on_click(cx.listener(toggle));
        let name = div().flex().flex_none().items_end().gap(px(12.)).child(face).child(self.name_field()).child(edit);
        let picker = self.picking.then(|| self.picker(window, cx));
        let body = div().min_h_0().flex().flex_col().gap(px(12.)).children(roles);
        if compact {
            let picker = picker.map(|p| div().id("new-bot-picker").min_h_0().overflow_y_scroll().track_scroll(&self.picker_scroll).child(p));
            body.children(picker).child(name)
        } else {
            body.child(name).children(picker)
        }
    }

    /// A bot's look and name alone. The scroller starts right under the title, or it would cut the antenna's glow.
    fn look_body(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let preview = ui::mascot::preview("new-bot-preview", self.draft.look, 100., self.mood(), cx.reduce_motion());
        let note = self.from.as_ref().map(|f| {
            div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(format!(
                "Its prompt becomes the first draft of its instructions and the {} becomes its automation, so it doesn’t run twice.",
                if f.webhook { "webhook" } else { "schedule" }
            ))
        });
        let body = div()
            .pt(px(if self.draft.editing.is_some() { GAP + 8. } else { GAP }))
            .px(px(1.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().flex().justify_center().child(preview))
            .child(div().flex().child(self.name_field()));
        div()
            .min_h_0()
            .flex()
            .flex_col()
            .child(div().id("new-bot-scroll").min_h_0().mt(px(-GAP)).mx(px(-1.)).overflow_y_scroll().child(body.child(self.picker(window, cx)).children(note)))
    }
}

/// A seed for the starting look that differs sheet to sheet.
fn seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as u64 / 1000)
}

impl Render for NewBotForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.to_name) {
            self.name.update(cx, |s, cx| s.focus(window, cx));
        }
        let tiny = window.viewport_size().width < px(TINY);
        if std::mem::replace(&mut self.tiny, tiny) != tiny {
            self.name.update(cx, |s, cx| s.set_placeholder(if tiny { "" } else { NAME_YOUR_BOT }, window, cx));
        }
        let look = self.draft.editing.as_ref().map(|b| look_key(b));
        let saving = look.as_ref().is_some_and(|k| self.writes.pending(k));
        let failed = self.failed || look.as_ref().is_some_and(|k| self.writes.failed(k));
        let busy = saving || self.sending != Sending::Idle;
        let new = self.from.is_none() && self.draft.editing.is_none();
        let looking = self.draft.editing.is_some();
        let title = match (&self.from, &self.draft.editing) {
            (Some(f), _) => format!("Turn “{}” into a bot", f.name),
            (None, Some(_)) => "Edit look".into(),
            (None, None) => "New bot".into(),
        };
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .when(looking, |d| d.child(div().flex_none().w(px(CLOSE))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(looking, |d| d.text_center())
                    .text_size(px(17.))
                    .line_height(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(TEXT)
                    .child(title),
            )
            .child(stop(ui::icon_button("new-bot-close", "x")).on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewBotEvent::Close))));
        let go = match (&self.from, &self.draft.editing) {
            _ if saving => "Saving…",
            _ if busy => "Creating…",
            _ if failed => "Retry",
            (Some(_), _) => "Turn into bot",
            (None, Some(_)) => "Save",
            (None, None) => "Create bot",
        };
        let ready = !busy && !self.writes.down() && !self.name(cx).trim().is_empty();
        let slot = |b: Stateful<Div>| if looking { b.flex_1().h(px(32.)).justify_center() } else { b };
        let submit = slot(ui::button("new-bot-create", Variant::Primary, None, go));
        let submit = if ready { filled_stop(submit).on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.submit(window, cx))) } else { off(submit) };
        let cancel = stop(slot(ui::button("new-bot-cancel", if looking { Variant::Secondary } else { Variant::Ghost }, None, "Cancel")))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewBotEvent::Close)));
        let said = |text: String, color: Token| div().text_size(px(12.)).line_height(px(17.)).text_color(color).child(text);
        let error = match (&self.error, &self.sending) {
            (Some(e), _) => Some(said(e.clone(), FAILED_TEXT)),
            (_, Sending::Unsure(_)) => Some(said(CHECKING.into(), TEXT_2)),
            _ => self.writes.sheet_note(look.as_deref().unwrap_or("new-bot")),
        };
        let state = if busy {
            Some("new-bot-creating")
        } else if failed {
            Some("new-bot-failed")
        } else {
            self.name(cx).trim().is_empty().then_some("new-bot-incomplete")
        };
        let body = if new { self.new_body(window, cx) } else { self.look_body(window, cx) };
        let size = window.viewport_size();
        ui::sheet(div().id(if looking { "bot-edit-look-sheet" } else { "new-bot-sheet" }))
            .w(px(if new { WIDTH } else { LOOK_WIDTH }).min(size.width - px(32.)))
            .max_h(size.height - px(32.))
            .p(px(if looking { 16. } else { 20. }))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .rounded(px(20.))
            .occlude()
            .child(head)
            .child(body)
            .children(error.map(|e| e.flex_none()))
            .child(div().flex().flex_none().justify_end().gap(px(8.)).child(cancel).child(submit))
            .children(state.map(mark))
            .when(self.writes.down(), |d| d.child(mark("new-bot-offline")))
    }
}

impl Desktop {
    pub(crate) fn reset_new_bot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tasks_available() {
            self.agents.work.read_starters(&self.outbox.local);
        }
        let choices = self.bot_choices();
        self.bot_screens.new_bot.update(cx, |f, cx| {
            f.choices = choices;
            f.reset(None, window, cx)
        });
    }

    /// New bot from a folder's +: the bot lands in that folder.
    pub(crate) fn open_new_bot_in(&mut self, folder: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.open(Overlay::NewBot, window, cx);
        self.bot_screens.new_bot.update(cx, |f, _| f.draft.folder = folder);
    }

    pub(crate) fn open_edit_look(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bot) = self.agents.bots.bot(bot).cloned() else { return };
        self.close_menus(cx);
        self.open(Overlay::NewBot, window, cx);
        self.bot_screens.new_bot.update(cx, |f, cx| {
            f.bots = self.agents.bots.bots.clone();
            f.reset_edit(&bot, window, cx)
        });
    }

    /// The sheet that turns automation `id` into a bot.
    pub(crate) fn open_turn_into_bot(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.agents.automations.items.iter().find(|a| a.id == id) else { return };
        let from = FromAutomation { id: a.id.clone(), name: a.name.clone(), webhook: a.webhook };
        self.close_menus(cx);
        self.open(Overlay::NewBot, window, cx);
        self.bot_screens.new_bot.update(cx, |f, cx| f.reset_from(from, window, cx));
    }

    pub(crate) fn new_bot_view(&mut self, cx: &mut Context<Self>) -> Div {
        let form = self.bot_screens.new_bot.clone();
        let (bots, work) = (&self.agents.bots.bots, &self.agents.work);
        let came = Came::of(self.tasks_available(), work.starters_listed, work.starters_failed.is_some());
        form.update(cx, |f, cx| {
            if f.starters != work.starters || f.came != came {
                (f.starters, f.came) = (work.starters.clone(), came);
                cx.notify();
            }
            f.bots.clone_from(bots);
        });
        div().absolute().inset_0().flex().items_center().justify_center().child(form)
    }

    pub(crate) fn on_new_bot_event(&mut self, form: &Entity<NewBotForm>, ev: &NewBotEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            NewBotEvent::Close => self.close_overlay(window, cx),
            NewBotEvent::ReadStarters => {
                self.agents.work.read_starters(&self.outbox.local);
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

    /// Takes pocketd's answer to the sheet's `bot.create`: an ack selects the bot once listed and moves it into its
    /// folder, and closes the sheet if it still shows that create; a refusal shows under the name, or as a toast once
    /// the sheet moved on. False when the answer isn't the sheet's.
    pub(crate) fn new_bot_reply(&mut self, request: &str, error: Option<&BotError>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let form = self.bot_screens.new_bot.clone();
        let here = matches!(&form.read(cx).sending, Sending::Sent(id) if id == request);
        if error.is_some() && !here {
            self.bot_screens.creating.remove(request);
            return false;
        }
        let Some(submitted) = self.bot_screens.creating.remove(request) else { return false };
        self.create_answered(submitted, here, error.map(crate::bots::reply_message), window, cx);
        true
    }

    /// A create came to an end: with `error` when the bot wasn't made, `here` when the sheet still shows it.
    fn create_answered(&mut self, submitted: Submitted, here: bool, error: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let made = error.is_none();
        let said = error.map(|why| format!("Couldn’t create {}. {why}", submitted.name));
        if here {
            self.bot_screens.new_bot.update(cx, |f, cx| {
                f.sending = Sending::Idle;
                f.failed = !made;
                f.error = said;
                cx.notify();
            });
        } else if let Some(said) = said {
            self.fail(said, cx);
        }
        if made {
            if here && self.overlay == Some(Overlay::NewBot) {
                self.close_overlay(window, cx);
            }
            self.await_created_bot(submitted, window, cx);
        }
        cx.notify();
    }

    /// The bots came afresh after a drop: a create it cut off made its bot if one of its name is there.
    pub(crate) fn settle_new_bot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (id, submitted) in std::mem::take(&mut self.bot_screens.creating) {
            let here = matches!(&self.bot_screens.new_bot.read(cx).sending, Sending::Unsure(asked) if *asked == id);
            let made = draft::created(&self.agents.bots.bots, &submitted.name).is_some();
            self.create_answered(submitted, here, (!made).then(|| CUT_OFF.into()), window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Came;

    #[test]
    fn starters_load_until_they_come_or_fail_and_an_older_pocketd_offers_none() {
        assert_eq!(Came::of(true, false, false), Came::Loading);
        assert_eq!(Came::of(true, false, true), Came::Failed);
        assert_eq!(Came::of(true, true, true), Came::Listed, "ones read before stay when a later read fails");
        assert_eq!(Came::of(false, false, false), Came::Unoffered);
    }
}
