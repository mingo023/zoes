pub(crate) mod draft;
pub(crate) mod proposal;

use self::draft::{Draft, Mode, Outcome, Problem, Send, needs_ack, on_reply, picked, problems, request, suggested, toggle};
use self::proposal::Proposal;
use crate::bots::reply::GROUP_GONE;
use crate::desktop::Desktop;
use crate::desktop::chrome::Overlay;
use crate::modals::add_project::group;
use crate::modals::form::footer;
use crate::modals::github_identity::{GithubIdentity, github_identity};
use crate::modals::new_bot::draft::Identity;
use crate::modals::new_bot::scroll_area;
use agents::bots::{BotError, BotInfo, TemplateInfo};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;
use theme::*;

const SHEET_TOP: f32 = 48.;
const WIDTH: f32 = 560.;
/// Orca's Name placeholder while nothing is picked.
const NAME_HINT: &str = "Name your group";

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Menu {
    Lead,
    Project,
}

/// What the dialog is handed each frame.
#[derive(Clone, Default)]
pub(crate) struct Side {
    pub bots: Vec<BotInfo>,
    /// The template a template form was opened from.
    pub template: Option<TemplateInfo>,
    /// (path, name) of this Mac's projects.
    pub projects: Vec<(String, String)>,
}

pub(crate) enum NewGroupEvent {
    Close,
    Send(Send),
    /// Create group on a group proposal: `draft.accept` with the owner's edits (W's `DraftBody`).
    Accept {
        draft: String,
        edits: Value,
    },
}

/// One member the picker offers: a bot, or a template's member by key.
struct Choice {
    id: String,
    name: String,
    face: String,
}

pub(crate) struct NewGroupForm {
    name: Entity<InputState>,
    filter: Entity<InputState>,
    pub(crate) draft: Draft,
    /// The group draft being edited, when [Edit] on a proposal card opened the form; `draft.picked` then holds keys.
    proposal: Option<Proposal>,
    menu: Option<Menu>,
    side: Side,
    scroll: ScrollHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<NewGroupEvent> for NewGroupForm {}

impl NewGroupForm {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(NAME_HINT));
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter bots"));
        let subs = vec![
            cx.subscribe(&name, |this, _, ev: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.submit(cx);
                }
                cx.notify();
            }),
            cx.subscribe(&filter, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        Self { name, filter, draft: Draft::default(), proposal: None, menu: None, side: Side::default(), scroll: ScrollHandle::new(), _subs: subs }
    }

    pub(crate) fn hand(&mut self, side: Side) {
        self.side = side;
    }

    /// Starts over from `draft` with `name` typed in, the filter empty and the Name field focused.
    pub(crate) fn reset(&mut self, draft: Draft, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = draft;
        self.proposal = None;
        self.menu = None;
        self.scroll = ScrollHandle::new();
        self.filter.update(cx, |s, cx| s.set_value(String::new(), window, cx));
        self.name.update(cx, |s, cx| {
            s.set_value(name, window, cx);
            s.set_placeholder(NAME_HINT, window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    /// Starts over on group proposal `p`, its members ticked as `draft` says and `name` typed in.
    pub(crate) fn propose(&mut self, p: Proposal, draft: Draft, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.reset(draft, name, window, cx);
        self.proposal = Some(p);
        cx.notify();
    }

    /// The ticked members: keys on a proposal, else what task 60's `picked` keeps.
    fn picks(&self) -> Vec<&str> {
        match &self.proposal {
            Some(_) => self.draft.picked.iter().map(String::as_str).collect(),
            None => picked(&self.draft, &self.side.bots),
        }
    }

    /// What keeps the form from sending; a proposal asks only for two members.
    fn check(&self) -> Vec<Problem> {
        match &self.proposal {
            Some(_) => proposal::problems(&self.draft),
            None => problems(&self.draft, &self.side.bots),
        }
    }

    /// The members the picker offers: a proposal's or a template's members, else every bot pocketd lists.
    fn choices(&self) -> Vec<Choice> {
        let face = |name: &str, avatar: &str| if avatar.is_empty() { crate::util::initials(name) } else { avatar.to_string() };
        if let Some(p) = &self.proposal {
            return p.members.iter().map(|m| Choice { id: m.key.clone(), name: m.name.clone(), face: face(&m.name, &m.avatar) }).collect();
        }
        match &self.side.template {
            Some(t) if matches!(self.draft.mode, Mode::Template { .. }) => {
                t.members.iter().map(|m| Choice { id: m.key.clone(), name: m.name.clone(), face: face(&m.name, "") }).collect()
            }
            _ => self.side.bots.iter().map(|b| Choice { id: b.id.clone(), name: b.name.clone(), face: face(&b.name, &b.avatar) }).collect(),
        }
    }

    fn name_of(&self, id: &str) -> Option<String> {
        self.choices().into_iter().find(|c| c.id == id).map(|c| c.name)
    }

    /// The name typed, else the one suggested from the picks.
    fn group_name(&self, cx: &App) -> String {
        let typed = self.name.read(cx).value().trim().to_string();
        if !typed.is_empty() {
            return typed;
        }
        let names: Vec<String> = self.picks().into_iter().filter_map(|id| self.name_of(id)).collect();
        suggested(&names.iter().map(String::as_str).collect::<Vec<_>>())
    }

    /// Picks or drops a member, and suggests a name from the picks in the Name field's placeholder.
    pub(crate) fn toggle_pick(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        toggle(&mut self.draft, id);
        let names: Vec<String> = self.picks().into_iter().filter_map(|id| self.name_of(id)).collect();
        let hint = suggested(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let hint = if hint.is_empty() { NAME_HINT.to_string() } else { hint };
        self.name.update(cx, |s, cx| s.set_placeholder(hint, window, cx));
        cx.notify();
    }

    /// Create / Save: shows what is missing, closes when nothing changed, or asks the Desktop to send.
    pub(crate) fn submit(&mut self, cx: &mut Context<Self>) {
        if self.draft.pending.is_some() {
            return;
        }
        self.draft.tried = true;
        if self.check().is_empty() {
            let name = self.group_name(cx);
            cx.emit(match &self.proposal {
                Some(p) => NewGroupEvent::Accept { draft: p.draft_id.clone(), edits: proposal::edits(p, &self.draft, &name) },
                None => match request(&self.draft, &name, &self.side.bots) {
                    Send::Nothing => NewGroupEvent::Close,
                    send => NewGroupEvent::Send(send),
                },
            });
        }
        cx.notify();
    }

    pub(crate) fn sent(&mut self, request_id: String, cx: &mut Context<Self>) {
        self.draft.pending = Some(request_id);
        cx.notify();
    }

    pub(crate) fn reply(&mut self, request: &str, error: Option<&BotError>, cx: &mut Context<Self>) -> Outcome {
        let outcome = on_reply(&mut self.draft, request, error);
        if outcome != Outcome::NotMine {
            cx.notify();
        }
        outcome
    }

    pub(crate) fn set_menu(&mut self, menu: Option<Menu>, cx: &mut Context<Self>) {
        self.menu = menu;
        cx.notify();
    }

    fn shown(&self) -> Vec<Problem> {
        if self.draft.tried { self.check() } else { Vec::new() }
    }

    fn hero(&self) -> Div {
        div().child(Input::new(&self.name).appearance(false).p_0().h(px(36.)).line_height(px(30.)).text_size(px(22.)).font_weight(FontWeight::BOLD))
    }

    fn members(&self, problems: &[Problem], cx: &mut Context<Self>) -> Div {
        let filter = self.filter.read(cx).value().to_string();
        let lead = self.draft.lead.clone();
        let chips = self.choices().into_iter().filter(|c| draft::matches(&c.name, &filter)).enumerate().map(|(i, c)| {
            let on = self.draft.picked.contains(&c.id);
            let face = if c.face.chars().all(char::is_alphanumeric) { ui::avatar(&c.face, 16.).into_any_element() } else { ui::emoji(&c.face, 13.) };
            let leads = (lead.as_deref() == Some(c.id.as_str())).then(|| ui::tag("Lead"));
            let id = c.id.clone();
            ui::chip(("new-group-member", i), on)
                .h(px(24.))
                .px(px(9.))
                .rounded(px(12.))
                .child(face)
                .child(c.name)
                .children(leads)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.toggle_pick(&id, window, cx)))
        });
        let count = self.picks().len();
        let error = problems.iter().find(|p| matches!(p, Problem::TooFew | Problem::Gone)).map(|p| error_line(p.text()));
        let head = div()
            .flex()
            .items_center()
            .child(div().flex_1().child(ui::field_label("Members")))
            .child(div().text_size(px(12.)).text_color(TEXT_3).child(format!("{count} picked")));
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(head)
            .child(ui::field_box().child(Input::new(&self.filter).appearance(false).p_0()))
            .child(div().flex().flex_wrap().gap(px(6.)).children(chips))
            .children(error)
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
        let entries: Vec<(Option<String>, String, &'static str)> = match menu {
            Menu::Lead => std::iter::once((None, "No lead".to_string(), "minus"))
                .chain(self.picks().into_iter().filter_map(|id| self.name_of(id).map(|n| (Some(id.to_string()), n, "bot"))))
                .collect(),
            Menu::Project => std::iter::once((None, "No project".to_string(), "folder"))
                .chain(self.side.projects.iter().map(|(path, name)| (Some(path.clone()), name.clone(), "folder")))
                .collect(),
        };
        let rows: Vec<Stateful<Div>> = entries
            .into_iter()
            .enumerate()
            .map(|(i, (value, label, glyph))| {
                let chosen = match menu {
                    Menu::Lead => self.draft.lead == value,
                    Menu::Project => self.draft.project == value,
                };
                ui::menu_pick(("new-group-pick", i), icon(glyph, 14., TEXT_3), &label, chosen).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    match menu {
                        Menu::Lead => this.draft.lead = value.clone(),
                        Menu::Project => this.draft.project = value.clone(),
                    }
                    this.set_menu(None, cx);
                }))
            })
            .collect();
        ui::pop(div().id("new-group-options"))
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

    /// Lead and project; a template brings its own lead, and Manage members leaves the project as it is.
    fn setup(&self, cx: &mut Context<Self>) -> Div {
        let lead_name = self.draft.lead.as_deref().and_then(|id| self.name_of(id));
        let hint = match &lead_name {
            Some(name) => format!("{name} takes your messages and hands work to the others."),
            None => "No lead: you talk to each bot yourself.".to_string(),
        };
        let mut items: Vec<AnyElement> = Vec::new();
        if !matches!(self.draft.mode, Mode::Template { .. }) {
            let label = lead_name.unwrap_or_else(|| "No lead".to_string());
            items.push(labelled("Lead", self.picker("new-group-lead", Menu::Lead, label, cx).into_any_element()));
        }
        if !matches!(self.draft.mode, Mode::Edit(_)) && self.proposal.is_none() {
            let project = self
                .draft
                .project
                .as_ref()
                .and_then(|p| self.side.projects.iter().find(|(path, _)| path == p))
                .map_or_else(|| "No project".to_string(), |(_, n)| n.clone());
            items.push(labelled("Project", self.picker("new-group-project", Menu::Project, project, cx).into_any_element()));
        }
        if items.is_empty() {
            return div().flex().flex_col().gap(px(6.)).child(ui::field_label("Works as")).child(div().text_size(px(12.)).text_color(TEXT_3).child(hint));
        }
        group(Some("Works as"), items, Some(hint.as_str()))
    }

    fn github(&self, problems: &[Problem], cx: &mut Context<Self>) -> Div {
        let block = GithubIdentity {
            label: "GitHub",
            choices: vec![(Identity::App, "GitHub App".into()), (Identity::Owner, "My login".into())],
            chosen: self.draft.identity,
            own_login: self.draft.identity == Identity::Owner,
            hint: match self.draft.identity {
                Identity::App => "Its bots push and open pull requests as the Anywhere app.",
                Identity::Owner => "Its bots push and open pull requests as you.",
            },
            tick: needs_ack(&self.draft).then_some(("new-group-ack", self.draft.acked)),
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
}

fn error_line(text: &'static str) -> Div {
    div().text_size(px(12.)).text_color(FAILED_TEXT).child(text)
}

fn labelled(label: &'static str, control: AnyElement) -> AnyElement {
    div().h(px(40.)).px(px(12.)).flex().items_center().gap(px(12.)).child(div().flex_1().text_size(px(13.)).child(label)).child(control).into_any_element()
}

impl Render for NewGroupForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let problems = self.shown();
        let busy = self.draft.pending.is_some();
        let editing = matches!(self.draft.mode, Mode::Edit(_));
        let title = if editing { "Manage members" } else { "New group" };
        let close = ui::icon_button("new-group-close", "x").on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewGroupEvent::Close)));
        let origin = match (&self.draft.mode, &self.side.template) {
            (Mode::Template { .. }, Some(t)) => Some(format!("From the {} template", t.name)),
            _ => None,
        }
        .map(|line| div().text_size(px(12.)).text_color(TEXT_3).child(line));
        let header = div()
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT_3).child(title))
                    .children(origin),
            )
            .child(close);
        let body = div()
            .id("new-group-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(24.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(self.hero())
            .child(self.members(&problems, cx))
            .child(self.setup(cx))
            .when(self.proposal.is_none(), |d| d.child(self.github(&problems, cx)));
        let (label, busy_label) = if editing { ("Save", "Saving\u{2026}") } else { ("Create group", "Creating\u{2026}") };
        let cancel = ui::large(ui::button("new-group-cancel", ui::Variant::Secondary, None, "Cancel"))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NewGroupEvent::Close)));
        let submit = ui::large(ui::button("new-group-create", ui::Variant::Primary, None, if busy { busy_label } else { label }))
            .when(!busy, |d| d.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.submit(cx))))
            .when(busy, |d| d.opacity(0.5).cursor_default());
        let note = problems.iter().find(|p| **p == Problem::NotAcknowledged).map(|p| error_line(p.text()));
        let max_h = window.viewport_size().height - px(2. * SHEET_TOP);
        let body = scroll_area(body, &self.scroll, window);
        ui::sheet(div().w(px(WIDTH)).max_h(max_h).pt(px(14.)).pb(px(20.)).flex().flex_col().gap(px(14.)))
            .id("new-group")
            .rounded(px(R_DIALOG))
            .occlude()
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "enter" && ev.keystroke.modifiers.platform {
                    this.submit(cx);
                }
            }))
            .child(header.px(px(18.)))
            .child(body)
            .child(footer(div().children(note), cancel, submit).px(px(24.)))
    }
}

impl Desktop {
    /// Opens New group, empty, or with template `template`'s members ticked (Decision 15).
    pub(crate) fn open_new_group(&mut self, template: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let roster = self.agents.bots.clone();
        let (draft, name) = match template.and_then(|id| roster.templates.iter().find(|t| t.id == id)) {
            Some(t) => draft::from_template(t),
            None => (Draft::default(), String::new()),
        };
        self.bot_screens.bot_groups.form.update(cx, |f, cx| f.reset(draft, name, window, cx));
        self.open(Overlay::NewGroup, window, cx);
    }

    /// Opens Manage members on group `group_id` as it stands.
    pub(crate) fn manage_group(&mut self, group_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(group) = self.agents.bots.group(group_id).cloned() else {
            self.fail(GROUP_GONE, cx);
            return;
        };
        let (draft, name) = draft::edit(&group);
        self.bot_screens.bot_groups.form.update(cx, |f, cx| f.reset(draft, name, window, cx));
        self.open(Overlay::NewGroup, window, cx);
    }

    pub(crate) fn new_group_view(&mut self, cx: &mut Context<Self>) -> Div {
        let form = self.bot_screens.bot_groups.form.clone();
        let roster = self.agents.bots.clone();
        let template = match &form.read(cx).draft.mode {
            Mode::Template { id, .. } => roster.templates.iter().find(|t| &t.id == id).cloned(),
            _ => None,
        };
        let side = Side {
            bots: roster.bots.clone(),
            template,
            projects: self
                .store
                .repos
                .iter()
                .filter(|(key, _)| crate::accounts::host_of(Some(key.as_str())).is_none())
                .map(|(key, cfg)| (hosts::split(key).1.to_string(), cfg.name.clone()))
                .collect(),
        };
        form.update(cx, |f, _| f.hand(side));
        div().absolute().top(px(SHEET_TOP)).left_0().right_0().flex().justify_center().child(form)
    }

    pub(crate) fn on_new_group_event(&mut self, form: &Entity<NewGroupForm>, ev: &NewGroupEvent, window: &mut Window, cx: &mut Context<Self>) {
        let id = match ev {
            NewGroupEvent::Close | NewGroupEvent::Send(Send::Nothing) => return self.close_overlay(window, cx),
            NewGroupEvent::Send(Send::Create(new)) => self.outbox.local.group_create(new),
            NewGroupEvent::Send(Send::Update { group, patch, ack }) => self.outbox.local.group_update(group, patch, *ack),
            NewGroupEvent::Accept { draft, edits } => self.outbox.local.draft_accept(draft, edits.clone()),
        };
        form.update(cx, |f, cx| f.sent(id, cx));
    }

    /// Takes pocketd's reply when it answers the group form's request; false leaves it to the toasts.
    pub(crate) fn group_form_reply(&mut self, request: &str, error: Option<&BotError>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let form = self.bot_screens.bot_groups.form.clone();
        match form.update(cx, |f, cx| f.reply(request, error, cx)) {
            Outcome::NotMine => return false,
            Outcome::Done => {
                if self.overlay == Some(Overlay::NewGroup) {
                    self.close_overlay(window, cx);
                }
            }
            Outcome::Shown => {}
            Outcome::Failed(message) => self.fail(message, cx),
        }
        cx.notify();
        true
    }
}
