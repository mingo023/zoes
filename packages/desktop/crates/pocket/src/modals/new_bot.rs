pub(crate) mod avatar;
pub(crate) mod draft;
pub(crate) mod proposal;

use self::draft::{Draft, Identity, Outcome, Problem, problems, request};
use self::proposal::Proposal;
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::modals::add_project::{group, heading, more_below, plate_row};
use crate::modals::form::footer;
use crate::modals::github_identity::{GithubIdentity, github_identity};
use agents::bots::{BotError, BotInfo, NewBot, TemplateInfo};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;
use theme::*;

const SHEET_TOP: f32 = 48.;
const WIDTH: f32 = 560.;
/// The name field's height.
const NAME_H: f32 = 36.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Menu {
    Avatar,
    Host,
    Project,
}

/// What the dialog is handed each frame.
#[derive(Clone, Default)]
pub(crate) struct Side {
    /// (host id, name); `None` is this Mac, listed first.
    pub hosts: Vec<(Option<String>, String)>,
    /// (path on the picked host, name) of that host's projects.
    pub projects: Vec<(String, String)>,
    pub bots: Vec<BotInfo>,
    /// The template the form was seeded from, for its "Comes with" rows.
    pub template: Option<TemplateInfo>,
    pub agent: String,
}

pub(crate) enum NewBotEvent {
    Close,
    Create(NewBot),
    /// Create on a bot proposal: `draft.accept` with the owner's edits (W's `DraftBody`).
    Accept {
        draft: String,
        edits: Value,
    },
    /// The footer's "Template" link: open the template gallery.
    Templates,
}

pub(crate) struct NewBotForm {
    name: Entity<InputState>,
    job: Entity<TextareaState>,
    pub(crate) draft: Draft,
    /// The bot draft being edited, when [Edit] on a proposal card opened the form.
    proposal: Option<Proposal>,
    menu: Option<Menu>,
    side: Side,
    scroll: ScrollHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<NewBotEvent> for NewBotForm {}

impl NewBotForm {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name"));
        let job = cx.new(|cx| TextareaState::new(window, cx).placeholder("Who it is and what it does").auto_grow(3, 8));
        let subs = vec![
            cx.subscribe(&name, |this, _, ev: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.submit(cx);
                }
                cx.notify();
            }),
            cx.subscribe(&job, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        Self { name, job, draft: Draft::default(), proposal: None, menu: None, side: Side::default(), scroll: ScrollHandle::new(), _subs: subs }
    }

    pub(crate) fn hand(&mut self, side: Side) {
        self.side = side;
    }

    pub(crate) fn host(&self) -> Option<&str> {
        self.draft.host.as_deref()
    }

    pub(crate) fn name(&self, cx: &App) -> String {
        self.name.read(cx).value().to_string()
    }

    fn texts(&self, cx: &App) -> (String, String) {
        (self.name(cx), self.job.read(cx).value().to_string())
    }

    /// Starts over from `draft`, with `name` typed in and the Name field focused.
    pub(crate) fn reset(&mut self, draft: Draft, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = draft;
        self.proposal = None;
        self.menu = None;
        self.scroll = ScrollHandle::new();
        self.name.update(cx, |s, cx| {
            s.set_value(name, window, cx);
            s.focus(window, cx);
        });
        self.job.update(cx, |s, cx| s.set_value(String::new(), window, cx));
        cx.notify();
    }

    /// Starts over on bot proposal `p`, its `name` and `soul` filled in; Create then accepts it.
    pub(crate) fn propose(&mut self, p: Proposal, name: String, soul: String, window: &mut Window, cx: &mut Context<Self>) {
        self.reset(Draft::default(), name, window, cx);
        self.job.update(cx, |s, cx| s.set_value(soul, window, cx));
        self.proposal = Some(p);
        cx.notify();
    }

    /// What keeps the form from sending; on a proposal only the name can.
    fn check(&self, name: &str, job: &str) -> Vec<Problem> {
        let all = problems(&self.draft, name, job, &self.side.bots);
        if self.proposal.is_some() { proposal::blocking(all) } else { all }
    }

    /// Fills the text fields, for capture states.
    pub(crate) fn fill(&mut self, name: &str, job: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.name.update(cx, |s, cx| s.set_value(name.to_string(), window, cx));
        self.job.update(cx, |s, cx| s.set_value(job.to_string(), window, cx));
        cx.notify();
    }

    /// Create: shows what is missing, or asks the Desktop to send `bot.create` (`draft.accept` on a proposal).
    pub(crate) fn submit(&mut self, cx: &mut Context<Self>) {
        if self.draft.pending.is_some() {
            return;
        }
        let (name, job) = self.texts(cx);
        self.draft.tried = true;
        if self.check(&name, &job).is_empty() {
            cx.emit(match &self.proposal {
                Some(p) => NewBotEvent::Accept { draft: p.draft_id.clone(), edits: proposal::edits(p, &name, &job) },
                None => NewBotEvent::Create(request(&self.draft, &name, &job)),
            });
        }
        cx.notify();
    }

    pub(crate) fn sent(&mut self, request_id: String, cx: &mut Context<Self>) {
        self.draft.pending = Some(request_id);
        cx.notify();
    }

    pub(crate) fn reply(&mut self, request: &str, error: Option<&BotError>, cx: &mut Context<Self>) -> Outcome {
        let name = self.name(cx);
        let outcome = draft::on_reply(&mut self.draft, &name, request, error);
        if outcome != Outcome::NotMine {
            cx.notify();
        }
        outcome
    }

    pub(crate) fn set_menu(&mut self, menu: Option<Menu>, cx: &mut Context<Self>) {
        self.menu = menu;
        cx.notify();
    }

    fn shown(&self, cx: &App) -> Vec<Problem> {
        if !self.draft.tried {
            return Vec::new();
        }
        let (name, job) = self.texts(cx);
        self.check(&name, &job)
    }

    fn hero(&self, problems: &[Problem], cx: &mut Context<Self>) -> Div {
        let name = self.name(cx);
        let tile = self.proposal.is_none();
        // Beside the tile the error line floats under the name, so it never grows the header; with a proposal it flows.
        let error = problems
            .iter()
            .find(|p| p.on_name())
            .map(|p| error_line(p.text()).when(tile, |d| d.absolute().top(px((avatar::MARK - NAME_H) / 2. + NAME_H + 4.)).left_0().right_0()));
        let field = div()
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(4.))
            .when(tile, |d| d.pt(px((avatar::MARK - NAME_H) / 2.)))
            .child(Input::new(&self.name).appearance(false).p_0().h(px(NAME_H)).line_height(px(30.)).text_size(px(22.)).font_weight(FontWeight::BOLD))
            .children(error);
        // Top-aligned, the name stays put when an error line shows under it.
        div().flex().items_start().gap(px(16.)).when(self.proposal.is_none(), |d| d.child(self.avatar_picker(&name, cx))).child(field)
    }

    fn identity(&self, problems: &[Problem]) -> Div {
        let error = problems.iter().find(|p| matches!(p, Problem::JobTooLong(_))).map(|p| error_line(p.text()));
        let area = Textarea::new(&self.job).appearance(false).text_size(px(13.5)).line_height(px(20.));
        div()
            .flex()
            .flex_col()
            .child(heading("Identity"))
            // The textarea's built-in padding, which its style can't reach, pulled back out (as `board::parts::flush_textarea`).
            .child(ui::field_box().mt(px(7.)).h_auto().py(px(9.)).items_start().child(div().flex_1().mx(px(-10.)).my(px(-8.)).child(area)))
            .children(error.map(|e| e.mt(px(6.))))
    }

    fn picker(&self, id: &'static str, menu: Menu, label: String, cx: &mut Context<Self>) -> Div {
        let open = self.menu == Some(menu);
        let face = div().flex().items_center().gap(px(6.)).child(div().max_w(px(220.)).truncate().child(label)).child(icon("chevron-down", 11., TEXT_3));
        let trigger = ui::popover_trigger(
            ui::button(id, ui::Variant::Secondary, None, face),
            open,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| this.set_menu(Some(menu), cx)),
        );
        let list = open.then(|| ui::dropdown_right(34., ui::menu_in(id, self.options(menu, cx))));
        div().relative().child(trigger).children(list)
    }

    fn options(&self, menu: Menu, cx: &mut Context<Self>) -> Stateful<Div> {
        let close = cx.listener(|this, _: &MouseDownEvent, _, cx| this.set_menu(None, cx));
        let rows: Vec<Stateful<Div>> = match menu {
            Menu::Host => self
                .side
                .hosts
                .iter()
                .enumerate()
                .map(|(i, (id, name))| {
                    let id = id.clone();
                    let chosen = self.draft.host == id;
                    ui::menu_pick(("new-bot-host", i), icon("laptop", 14., TEXT_3), name, chosen).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if this.draft.host != id {
                            this.draft.project = None;
                        }
                        this.draft.host = id.clone();
                        this.set_menu(None, cx);
                    }))
                })
                .collect(),
            Menu::Project => std::iter::once((None, "No project".to_string()))
                .chain(self.side.projects.iter().map(|(path, name)| (Some(path.clone()), name.clone())))
                .enumerate()
                .map(|(i, (path, name))| {
                    let chosen = self.draft.project == path;
                    ui::menu_pick(("new-bot-project", i), icon("folder", 14., TEXT_3), &name, chosen).on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.draft.project = path.clone();
                            this.set_menu(None, cx);
                        },
                    ))
                })
                .collect(),
            Menu::Avatar => Vec::new(),
        };
        ui::pop(div().id("new-bot-options"))
            .w(px(260.))
            .max_h(px(320.))
            .overflow_y_scroll()
            .p(px(4.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(rows)
            .occlude()
            .on_mouse_down_out(close)
    }

    fn runs_on(&self, cx: &mut Context<Self>) -> Div {
        let host = self.side.hosts.iter().find(|(id, _)| *id == self.draft.host).map_or_else(|| "This Mac".to_string(), |(_, n)| n.clone());
        let project = self
            .draft
            .project
            .as_ref()
            .and_then(|p| self.side.projects.iter().find(|(path, _)| path == p))
            .map_or_else(|| "No project".to_string(), |(_, n)| n.clone());
        let agent = div().text_size(px(13.)).text_color(TEXT_2).child(format!("{} \u{b7} chat default", self.side.agent));
        group(
            Some("Runs on"),
            vec![
                labelled("Computer", self.picker("new-bot-host", Menu::Host, host, cx).into_any_element()),
                labelled("Project", self.picker("new-bot-project", Menu::Project, project, cx).into_any_element()),
                labelled("Agent", agent.into_any_element()),
            ],
            None,
        )
    }

    fn github(&self, problems: &[Problem], cx: &mut Context<Self>) -> Div {
        let block = GithubIdentity {
            label: "GitHub",
            choices: vec![(Identity::App, "GitHub App".into()), (Identity::Owner, "My login".into())],
            chosen: self.draft.identity,
            own_login: self.draft.identity == Identity::Owner,
            hint: match self.draft.identity {
                Identity::App => "Pushes and pull requests go out as the Anywhere app.",
                Identity::Owner => "Pushes and pull requests go out as you.",
            },
            tick: Some(("new-bot-ack", self.draft.acked)),
            missing: problems.contains(&Problem::NotAcknowledged),
        };
        github_identity(
            block,
            |this: &mut Self, v, cx| {
                this.draft.identity = v;
                this.draft.acked = false;
                cx.notify();
            },
            |this: &mut Self, cx| {
                this.draft.acked = !this.draft.acked;
                cx.notify();
            },
            cx,
        )
    }

    /// What a template brings with it (Orca's "comes with" rows).
    fn comes_with(&self) -> Option<Div> {
        let t = self.side.template.as_ref()?;
        let mut lines: Vec<String> = crate::modals::bot_templates::logic::parts(t);
        lines.push("Set up in first chat".into());
        let rows =
            lines.into_iter().map(|l| div().flex().items_center().gap(px(8.)).text_size(px(13.)).text_color(TEXT_2).child(icon("check", 12., TEXT_3)).child(l));
        Some(div().flex().flex_col().child(heading("Comes with")).child(div().mt(px(7.)).flex().flex_col().gap(px(5.)).children(rows)))
    }
}

fn error_line(text: String) -> Div {
    div().text_size(px(12.)).text_color(FAILED_TEXT).child(text)
}

/// `body` between the fixed header and footer, as the Add project dialog does it: a scrollbar, and a line over the footer
/// while the form runs on below it. A sheet just opened has no layout to tell by until its next frame.
pub(crate) fn scroll_area(body: Stateful<Div>, handle: &ScrollHandle, window: &mut Window) -> Div {
    if handle.bounds().size.height <= px(0.) {
        window.request_animation_frame();
    }
    let more = more_below(f32::from(handle.offset().y), f32::from(handle.max_offset().y));
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .border_b(px(0.5))
        .border_color(if more { SEPARATOR.into() } else { transparent_black() })
        .child(body)
        .vertical_scrollbar(handle)
}

fn labelled(label: &'static str, control: AnyElement) -> AnyElement {
    plate_row().child(div().flex_1().text_size(px(13.)).child(label)).child(control).into_any_element()
}

impl Render for NewBotForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let problems = self.shown(cx);
        let busy = self.draft.pending.is_some();
        let close = ui::icon_button("new-bot-close", "x").on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewBotEvent::Close)));
        let origin = self.side.template.as_ref().map(|t| div().text_size(px(12.)).text_color(TEXT_3).child(format!("From the {} template", t.name)));
        let header = div()
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT_3).child("New bot"))
                    .children(origin),
            )
            .child(close);
        let body = div()
            .id("new-bot-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(24.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(self.hero(&problems, cx))
            .child(self.identity(&problems))
            .when(self.proposal.is_none(), |d| d.child(self.runs_on(cx)).child(self.github(&problems, cx)))
            .children(self.comes_with());
        let cancel = ui::large(ui::button("new-bot-cancel", ui::Variant::Secondary, None, "Cancel"))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewBotEvent::Close)));
        let submit = ui::large(ui::button("new-bot-create", ui::Variant::Primary, None, if busy { "Creating\u{2026}" } else { "Create" }))
            .when(!busy, |d| d.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.submit(cx))))
            .when(busy, |d| d.opacity(0.5).cursor_default());
        let max_h = window.viewport_size().height - px(2. * SHEET_TOP);
        let body = scroll_area(body, &self.scroll, window);
        ui::sheet(div().w(px(WIDTH)).max_h(max_h).pt(px(14.)).pb(px(20.)).flex().flex_col().gap(px(14.)))
            .id("new-bot")
            .rounded(px(R_DIALOG))
            .occlude()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "enter" && ev.keystroke.modifiers.platform {
                    this.submit(cx);
                }
            }))
            .child(header.px(px(18.)))
            .child(body)
            .child(
                footer(
                    ui::link("new-bot-templates", "Template").on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewBotEvent::Templates))),
                    cancel,
                    submit,
                )
                .px(px(24.)),
            )
    }
}

/// The bot create dialogs' state: the New bot form, and the name of a bot just made, selected once pocketd lists it.
pub(crate) struct BotForms {
    pub(crate) new_bot: Entity<NewBotForm>,
    pub(crate) templates: Entity<crate::modals::bot_templates::TemplateGallery>,
}

impl BotForms {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let new_bot = cx.new(|cx| NewBotForm::new(window, cx));
        let templates = cx.new(|cx| crate::modals::bot_templates::TemplateGallery::new(window, cx));
        let subs = vec![cx.subscribe_in(&new_bot, window, Desktop::on_new_bot_event), cx.subscribe_in(&templates, window, Desktop::on_gallery_event)];
        (Self { new_bot, templates }, subs)
    }
}

impl Desktop {
    /// Empties the New bot form, or fills it from a one-member template.
    pub(crate) fn reset_new_bot(&mut self, seed: Option<&TemplateInfo>, window: &mut Window, cx: &mut Context<Self>) {
        let (draft, name) = seed.map(draft::seed).unwrap_or_default();
        self.bot_screens.bot_forms.new_bot.update(cx, |f, cx| f.reset(draft, name, window, cx));
    }

    pub(crate) fn new_bot_view(&mut self, cx: &mut Context<Self>) -> Div {
        let form = self.bot_screens.bot_forms.new_bot.clone();
        let (host, template) = {
            let f = form.read(cx);
            (f.host().map(str::to_string), f.draft.template.clone())
        };
        let side = Side {
            hosts: std::iter::once((None, "This Mac".to_string())).chain(self.host_choices().into_iter().map(|h| (Some(h.id), h.name))).collect(),
            projects: self.store.projects_on(host.as_deref()),
            bots: self.agents.bots.bots.clone(),
            template: template.and_then(|id| self.agents.bots.templates.iter().find(|t| t.id == id).cloned()),
            agent: self.agent_name("claude"),
        };
        form.update(cx, |f, _| f.hand(side));
        div().absolute().top(px(SHEET_TOP)).left_0().right_0().flex().justify_center().child(form)
    }

    fn on_new_bot_event(&mut self, form: &Entity<NewBotForm>, ev: &NewBotEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            NewBotEvent::Close => self.close_overlay(window, cx),
            NewBotEvent::Create(req) => {
                let id = self.outbox.local.bot_create(req);
                form.update(cx, |f, cx| f.sent(id, cx));
            }
            NewBotEvent::Accept { draft, edits } => {
                let id = self.outbox.local.draft_accept(draft, edits.clone());
                form.update(cx, |f, cx| f.sent(id, cx));
            }
            NewBotEvent::Templates => self.open(Overlay::BotTemplates, window, cx),
        }
    }

    /// [Edit] on a proposal card (task 47): opens the proposal in its create form, as Orca does. A bot draft opens New
    /// bot filled from it, a group draft New group; a draft no longer open does nothing, its card says why.
    pub(crate) fn edit_draft(&mut self, draft_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let roster = self.agents.bots.clone();
        let Some(draft) = roster.drafts.iter().find(|d| d.id == draft_id && d.status == "open") else { return };
        if let Some((p, name, soul)) = proposal::open(draft) {
            self.open(Overlay::NewBot, window, cx);
            self.bot_screens.bot_forms.new_bot.update(cx, |f, cx| f.propose(p, name, soul, window, cx));
        } else if let Some((p, d, name)) = crate::modals::new_group::proposal::open(draft, &roster.bots) {
            self.bot_screens.bot_groups.form.update(cx, |f, cx| f.propose(p, d, name, window, cx));
            self.open(Overlay::NewGroup, window, cx);
        }
    }

    /// Takes pocketd's reply when it answers the New bot form's request; false leaves it to the bots.v2 error toasts.
    pub(crate) fn bot_form_reply(&mut self, request: &str, error: Option<&BotError>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.first_chat_reply(request, error, cx) {
            return true;
        }
        let form = self.bot_screens.bot_forms.new_bot.clone();
        let name = form.read(cx).name(cx);
        match form.update(cx, |f, cx| f.reply(request, error, cx)) {
            Outcome::NotMine => return false,
            Outcome::Created => {
                self.bot_screens.bot_list.update(cx, |l, _| l.await_created(&name));
                if self.overlay == Some(Overlay::NewBot) {
                    self.close_overlay(window, cx);
                }
                self.select_created_bot(cx);
            }
            Outcome::Shown => {}
            Outcome::Failed(message) => self.fail(message, cx),
        }
        cx.notify();
        true
    }
}
