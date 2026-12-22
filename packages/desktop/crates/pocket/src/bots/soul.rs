//! What the bot is told and the skills it has, as Manage shows them: SOUL.md to edit and save, and each skill with its
//! text and the ones waiting on the owner's approval.

pub(crate) mod file_doc;
pub(crate) mod settings;

use super::keys::named;
use super::manage::{line, record};
use super::tasks::{off, small};
use super::writes::{CHECKING, Write, Writes};
use crate::modals::focus::{restore, stop};
use agents::bots::{BotError, BotFile, BotInfo, Draft, Skill};
use file_doc::{DocStatus, FileDoc};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::Value;
use settings::{SkillRow, SkillState};
use std::collections::HashMap;
use theme::*;
use ui::Variant;

const SOUL: &str = "SOUL.md";

/// What the owner did, each naming its bot: an event is handled after the view may have moved on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SoulEvent {
    Read {
        bot: String,
        path: String,
    },
    Write {
        bot: String,
        path: String,
        content: String,
        base: String,
    },
    /// The instructions were saved, or their edits dropped.
    Close,
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Frame {
    pub bot: BotInfo,
    pub skills: Vec<Skill>,
    pub drafts: Vec<Draft>,
}

/// Which of the two the view draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Part {
    #[default]
    Soul,
    Skills,
}

pub(crate) struct SoulView {
    frame: Frame,
    part: Part,
    /// Each bot's SOUL.md, kept with its unsaved text while another bot shows.
    docs: HashMap<String, FileDoc>,
    text: Entity<TextareaState>,
    /// The bot whose text the field holds.
    holds: String,
    /// The skill whose file shows.
    skill: Option<FileDoc>,
    /// The proposed skill whose text shows.
    draft: Option<String>,
    writes: Writes,
    /// Holds the focus while the instructions are edited.
    form: FocusHandle,
    _sub: Subscription,
}

impl EventEmitter<SoulEvent> for SoulView {}

impl SoulView {
    pub(crate) fn new(writes: Writes, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(6, 24));
        let sub = cx.subscribe(&text, |this, text, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                let text = text.read(cx).value().to_string();
                if let Some(doc) = this.docs.get_mut(&this.holds) {
                    doc.edit(&text);
                    cx.notify();
                }
            }
        });
        Self {
            frame: Frame::default(),
            part: Part::Soul,
            docs: HashMap::new(),
            text,
            holds: String::new(),
            skill: None,
            draft: None,
            writes,
            form: cx.focus_handle(),
            _sub: sub,
        }
    }

    /// The text takes it from the form once it has loaded.
    pub(crate) fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.form, cx);
    }

    pub(crate) fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.form.contains_focused(window, cx)
    }

    /// Reads again what the connection took the answer to; it tells whether a save made it.
    pub(crate) fn reconnected(&mut self, cx: &mut Context<Self>) {
        let cut_off: Vec<_> = self.open_docs().filter(|d| d.in_flight()).map(|d| (d.bot_id.clone(), d.path.clone())).collect();
        for (bot, path) in cut_off {
            cx.emit(SoulEvent::Read { bot, path });
        }
    }

    pub(crate) fn set(&mut self, frame: Frame, part: Part, cx: &mut Context<Self>) {
        self.draft = settings::open_draft(self.draft.take(), &frame.drafts);
        if self.frame.bot.id != frame.bot.id {
            (self.skill, self.draft) = (None, None);
        }
        if self.frame != frame || self.part != part {
            (self.frame, self.part) = (frame, part);
            cx.notify();
        }
        if part == Part::Soul && !self.docs.contains_key(&self.frame.bot.id) {
            let bot = self.bot();
            self.docs.insert(bot.clone(), FileDoc::new(&bot, SOUL));
            cx.emit(SoulEvent::Read { bot, path: SOUL.into() });
        }
    }

    /// Reads SOUL.md again, as the bot may have rewritten it while it was hidden, unless the owner's text isn't saved.
    pub(crate) fn reread(&mut self, cx: &mut Context<Self>) {
        if self.docs.get(&self.frame.bot.id).is_some_and(|d| d.status() == DocStatus::Saved) {
            cx.emit(SoulEvent::Read { bot: self.bot(), path: SOUL.into() });
        }
    }

    /// Leaving the bot: only text not yet saved is kept.
    pub(crate) fn leave(&mut self) {
        self.docs.retain(|_, d| d.status() != DocStatus::Saved);
        (self.skill, self.draft) = (None, None);
    }

    fn bot(&self) -> String {
        self.frame.bot.id.clone()
    }

    fn open_docs(&mut self) -> impl Iterator<Item = &mut FileDoc> {
        self.docs.values_mut().chain(&mut self.skill)
    }

    pub(crate) fn owns(&self, request: &str) -> bool {
        self.docs.values().chain(&self.skill).any(|d| d.owns(request))
    }

    pub(crate) fn reading(&mut self, bot: &str, path: &str, request: &str) {
        if let Some(doc) = self.open_docs().find(|d| d.bot_id == bot && d.path == path) {
            doc.reading(request);
        }
    }

    pub(crate) fn writing(&mut self, bot: &str, request: &str, content: &str, cx: &mut Context<Self>) {
        if let Some(doc) = self.docs.get_mut(bot) {
            doc.writing(request, content);
        }
        cx.notify();
    }

    pub(crate) fn on_file(&mut self, request: &str, file: &BotFile, window: &mut Window, cx: &mut Context<Self>) {
        let here = self.bot();
        let Some(doc) = self.open_docs().find(|d| d.owns(request)) else { return };
        let saving = doc.status() == DocStatus::Saving;
        let shown = doc.on_file(request, file).filter(|_| doc.path == SOUL && doc.bot_id == here);
        let closes = saving && doc.status() == DocStatus::Saved && doc.bot_id == here;
        if let Some(text) = shown {
            self.fill(text, window, cx);
        }
        if closes {
            cx.emit(SoulEvent::Close);
        }
        cx.notify();
    }

    pub(crate) fn on_error(&mut self, err: &BotError, cx: &mut Context<Self>) {
        let Some(doc) = self.open_docs().find(|d| d.owns(&err.request)) else { return };
        if doc.on_error(&err.request, &err.code, &err.message, &err.detail).is_some() {
            let read = SoulEvent::Read { bot: doc.bot_id.clone(), path: doc.path.clone() };
            cx.emit(read);
        }
        cx.notify();
    }

    fn fill(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.holds = self.bot();
        self.text.update(cx, |s, cx| restore(s, text, window, cx));
    }

    fn write(&mut self, write: impl FnOnce(&mut FileDoc) -> Option<file_doc::Write>, cx: &mut Context<Self>) {
        let Some(doc) = self.docs.get_mut(&self.frame.bot.id) else { return };
        if let Some(w) = write(doc) {
            cx.emit(SoulEvent::Write { bot: doc.bot_id.clone(), path: doc.path.clone(), content: w.content, base: w.base });
        }
        cx.notify();
    }

    /// Puts back the text the file has.
    fn replace(&mut self, text: impl FnOnce(&mut FileDoc) -> Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.docs.get_mut(&self.frame.bot.id).and_then(text) {
            self.fill(text, window, cx);
        }
        cx.notify();
    }

    fn retry_read(&mut self, cx: &mut Context<Self>) {
        self.docs.remove(&self.frame.bot.id);
        cx.notify();
    }

    /// Shows the row's text, or hides it when shown.
    fn toggle_skill(&mut self, row: &SkillRow, cx: &mut Context<Self>) {
        let shown = self.shows(row);
        (self.skill, self.draft) = (None, None);
        match (&row.state, row.path()) {
            _ if shown => {}
            (SkillState::Proposed { draft, .. }, _) => self.draft = Some(draft.clone()),
            (_, Some(path)) => {
                self.skill = Some(FileDoc::new(&self.frame.bot.id, &path));
                cx.emit(SoulEvent::Read { bot: self.bot(), path });
            }
            _ => {}
        }
        cx.notify();
    }

    fn shows(&self, row: &SkillRow) -> bool {
        match &row.state {
            SkillState::Proposed { draft, .. } => self.draft.as_ref() == Some(draft),
            _ => row.path().is_some_and(|p| self.skill.as_ref().is_some_and(|d| d.path == p)),
        }
    }
}

fn mono(text: String) -> Div {
    div()
        .mx(px(10.))
        .mb(px(8.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(8.))
        .bg(FILL_2)
        .font_family(MONO)
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(TEXT_BODY)
        .child(text)
}

impl SoulView {
    fn soul(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.instructions(window, cx).track_focus(&self.form)
    }

    fn instructions(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(doc) = self.docs.get(&self.frame.bot.id).cloned() else { return line("Loading instructions…").px(px(0.)) };
        let status = doc.status();
        if !doc.loaded() {
            let DocStatus::Failed(why) = status else { return line("Loading instructions…").px(px(0.)) };
            let retry = small("soul-reload", Variant::Secondary, None, "Retry").on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.retry_read(cx)));
            let text = div().flex_1().min_w_0().child(format!("Couldn’t load the instructions. {why}"));
            return div().flex().items_center().gap(px(8.)).text_size(px(13.)).text_color(FAILED_TEXT).child(text).child(retry);
        }
        if self.holds != self.frame.bot.id {
            self.fill(doc.text().to_string(), window, cx);
        }
        if self.form.is_focused(window) {
            self.text.update(cx, |s, cx| s.focus(window, cx));
        }
        let conflict = (status == DocStatus::Conflict).then(|| {
            let keep = small("soul-keep", Variant::Secondary, None, "Keep mine");
            let keep = self.writes.press("", keep, cx.listener(|this, _: &ClickEvent, _, cx| this.write(FileDoc::keep_mine, cx)));
            let theirs = small("soul-theirs", Variant::Secondary, None, "Use theirs")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.replace(FileDoc::use_theirs, window, cx)));
            div()
                .px(px(10.))
                .py(px(8.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .rounded(px(8.))
                .bg(FILL_2)
                .text_size(px(13.))
                .text_color(TEXT)
                .child(div().flex_1().min_w(px(160.)).child("The instructions changed since you opened them."))
                .when(doc.theirs_ready(), |d| d.child(keep).child(theirs))
        });
        let field = ui::field_box()
            .id("field-purpose")
            .h_auto()
            .items_start()
            .px_0()
            .text_size(px(13.))
            .line_height(px(20.))
            .child(Textarea::new(&self.text).appearance(false).text_color(TEXT));
        let said = match &status {
            DocStatus::Failed(why) => Some(div().text_color(FAILED_TEXT).child(format!("Couldn’t save the instructions. {why}"))),
            DocStatus::Saving => Some(div().child(if self.writes.down() { CHECKING } else { "Saving…" })),
            _ => None,
        };
        let ready = doc.save().is_some() && !self.writes.down();
        let save = small("soul-save", Variant::Primary, None, if matches!(status, DocStatus::Failed(_)) { "Retry" } else { "Save" });
        let save = if ready { save.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.write(|d| d.save(), cx))) } else { off(save) };
        let cancel = small("soul-cancel", Variant::Ghost, None, "Cancel").on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.replace(|d| Some(d.revert()), window, cx);
            cx.emit(SoulEvent::Close);
        }));
        let foot = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().min_w_0().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).children(said))
            .child(cancel)
            .child(save);
        div().flex().flex_col().gap(px(8.)).children(conflict).child(field).child(foot)
    }

    fn skills(&self, cx: &mut Context<Self>) -> Div {
        let rows = settings::skill_rows(&self.frame.bot.id, &self.frame.skills, &self.frame.drafts);
        if rows.is_empty() {
            return line("No skills of its own yet.");
        }
        div().children(rows.into_iter().map(|r| self.skill_row(r, cx)))
    }

    fn skill_row(&self, r: SkillRow, cx: &mut Context<Self>) -> Stateful<Div> {
        let of = format!("skill-{}-{}", self.frame.bot.id, r.name);
        let buttons = self.skill_answers(&of, &r).map(|(yes, no)| {
            let writes = &self.writes;
            let button = |id: &'static str, v: Variant, rest: &'static str, doing: &'static str, write: Write| {
                let sends = writes.clone();
                writes.press(&of, small(id, v, None, writes.label(write.key(), rest, doing)), move |_, _, cx| sends.send(write.clone(), cx))
            };
            div().flex().flex_none().gap(px(4.)).child(button("skill-dismiss", Variant::Ghost, "Dismiss", "Dismissing…", no)).child(button(
                "skill-approve",
                Variant::Secondary,
                "Approve",
                "Approving…",
                yes,
            ))
        });
        let shown = self.shows(&r);
        let text = shown.then(|| match &r.state {
            SkillState::Proposed { draft, .. } => {
                let body = self.frame.drafts.iter().find(|d| d.id == *draft).and_then(|d| d.body.get("body")).and_then(|v| v.as_str());
                mono(body.unwrap_or_default().to_string())
            }
            _ => match self.skill.as_ref().map(|d| (d.status(), d.text())) {
                Some((DocStatus::Loading, _)) | None => line("Loading skill…"),
                Some((DocStatus::Failed(why), _)) => line(format!("Couldn’t load the skill. {why}")).text_color(FAILED_TEXT),
                Some((_, text)) => mono(text.to_string()),
            },
        });
        let row = r.clone();
        let opener = stop(div().id("skill"))
            .flex_1()
            .min_w(px(180.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .child(icon(if shown { "chevron-down" } else { "chevron-right" }, 12., TEXT_2))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_size(px(13.)).line_height(px(19.)).text_color(TEXT).child(r.name.clone()))
                    .child(div().truncate().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(r.hint())),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_skill(&row, cx)));
        let head = div()
            .min_h(px(48.))
            .px(px(10.))
            .py(px(6.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .hover(|s| s.bg(FILL_1))
            .child(opener)
            .children(buttons);
        named(record(super::manage::logic::Group::Skills, "skill-", &r.name), head).children(self.writes.note(&of)).children(text)
    }

    /// What Approve and Dismiss send for a skill that asks for them.
    fn skill_answers(&self, of: &str, r: &SkillRow) -> Option<(Write, Write)> {
        let yes = |send: Box<dyn Fn(&agents::Outbox) -> String>| Write::new(format!("{of}/approve"), "approve this skill", send);
        let no = |send: Box<dyn Fn(&agents::Outbox) -> String>| Write::new(format!("{of}/dismiss"), "dismiss this skill", send);
        match &r.state {
            SkillState::Proposed { draft, .. } => {
                let (accepted, dismissed) = (draft.clone(), draft.clone());
                Some((yes(Box::new(move |out| out.draft_accept(&accepted, Value::Null))), no(Box::new(move |out| out.draft_dismiss(&dismissed)))))
            }
            SkillState::Unapproved { sha } => {
                let (bot, name, sha) = (self.bot(), r.name.clone(), sha.clone());
                let (of_bot, named) = (bot.clone(), name.clone());
                Some((yes(Box::new(move |out| out.bot_skill_approve(&bot, &name, &sha))), no(Box::new(move |out| out.bot_skill_reject(&of_bot, &named)))))
            }
            SkillState::Approved => None,
        }
    }
}

impl Render for SoulView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.part {
            Part::Soul => self.soul(window, cx),
            Part::Skills => self.skills(cx),
        }
    }
}
