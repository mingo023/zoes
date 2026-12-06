//! A bot's settings, shown in Bot Home's right panel in place of its tab: the settings root (task 58) and the
//! editor for the bot's files and proposed skills.

mod editor;
pub(crate) mod file_doc;
mod host;
pub(crate) mod logic;

use agents::bots::{BotError, BotFile, Roster};
use editor::Editor;
use gpui_kit::*;
use std::sync::Arc;

/// What the panel shows of the bot's settings.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Page {
    Root,
    /// A file of the bot's folder, in `BotSettings::editor`.
    File,
    /// A skill the bot proposed, by draft id: read only, with Approve / Reject.
    #[expect(dead_code, reason = "task 58's settings root opens a proposed skill through open_bot_draft")]
    Draft(String),
}

/// What the owner did, each naming its bot: an event is handled after the page may have closed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum BotSettingsEvent {
    Write { bot: String, path: String, content: String, base: String },
    Reread { bot: String, path: String },
    ApproveSkill { bot: String, name: String, sha: String },
    RejectSkill { bot: String, name: String },
    AcceptDraft(String),
    DismissDraft(String),
    Close,
}

pub(crate) struct BotSettings {
    pub(crate) bot: Option<String>,
    pub(crate) page: Page,
    /// Whether Back leads to the settings root (opened from it) or out to Bot Home's tab.
    pub(crate) from_root: bool,
    pub(crate) roster: Arc<Roster>,
    pub(crate) editor: Option<Editor>,
}

impl EventEmitter<BotSettingsEvent> for BotSettings {}

impl BotSettings {
    pub(crate) fn new() -> Self {
        Self { bot: None, page: Page::Root, from_root: false, roster: Arc::default(), editor: None }
    }

    /// Takes the roster pocketd last sent; a bot that is gone closes. Returns whether anything shows.
    pub(crate) fn set_roster(&mut self, roster: Arc<Roster>, cx: &mut Context<Self>) -> bool {
        if !Arc::ptr_eq(&self.roster, &roster) {
            self.roster = roster;
            if self.bot.as_deref().is_some_and(|id| self.roster.bot(id).is_none()) {
                self.bot = None;
                self.editor = None;
            }
            cx.notify();
        }
        self.bot.is_some()
    }

    /// Opens `path` of `bot`, whose read went out as `request`.
    pub(crate) fn open_file(&mut self, bot: &str, path: &str, request: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        self.from_root = self.bot.as_deref() == Some(bot) && self.page == Page::Root;
        self.bot = Some(bot.into());
        self.page = Page::File;
        self.editor = Some(Editor::new(bot, path, request, window, cx));
        cx.notify();
    }

    /// Back: from a file to the root it was opened from, else out of settings. Saves first.
    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        self.save(cx);
        self.editor = None;
        if self.page != Page::Root && self.from_root {
            self.page = Page::Root;
        } else {
            self.bot = None;
            cx.emit(BotSettingsEvent::Close);
        }
        cx.notify();
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.save(cx);
        self.bot = None;
        self.editor = None;
        self.page = Page::Root;
        cx.notify();
    }

    /// Sends the open file's text if it changed (blur, Esc, Back, another file).
    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_ref() else { return };
        if let Some(w) = e.doc.save() {
            cx.emit(BotSettingsEvent::Write { bot: e.doc.bot_id.clone(), path: e.doc.path.clone(), content: w.content, base: w.base });
        }
    }

    pub(crate) fn owns(&self, request: &str) -> bool {
        self.editor.as_ref().is_some_and(|e| e.doc.owns(request))
    }

    pub(crate) fn reading(&mut self, request: &str) {
        if let Some(e) = self.editor.as_mut() {
            e.doc.reading(request);
        }
    }

    pub(crate) fn writing(&mut self, request: &str, content: &str, cx: &mut Context<Self>) {
        if let Some(e) = self.editor.as_mut() {
            e.doc.writing(request, content);
        }
        cx.notify();
    }

    pub(crate) fn on_file(&mut self, request: &str, file: &BotFile, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = self.editor.as_mut()
            && let Some(text) = e.doc.on_file(request, file)
        {
            e.show_text(&text, window, cx);
        }
        cx.notify();
    }

    pub(crate) fn on_error(&mut self, err: &BotError, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        if e.doc.on_error(&err.request, &err.code, &err.message, &err.detail).is_some() {
            cx.emit(BotSettingsEvent::Reread { bot: e.doc.bot_id.clone(), path: e.doc.path.clone() });
        }
        cx.notify();
    }
}

// Task 58's settings root reads which bot shows and opens a proposed skill through `open_bot_draft`.
#[expect(dead_code, reason = "task 58's settings root calls these")]
impl BotSettings {
    pub(crate) fn shown(&self) -> Option<&str> {
        self.bot.as_deref()
    }

    /// Opens the skill `bot` proposed in draft `draft`.
    pub(crate) fn open_draft(&mut self, bot: &str, draft: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.save(cx);
        self.from_root = self.bot.as_deref() == Some(bot);
        self.bot = Some(bot.into());
        self.page = Page::Draft(draft.into());
        self.editor = Some(Editor::draft(&self.roster, draft, window, cx));
        cx.notify();
    }
}

impl Render for BotSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.page {
            // Task 58 draws the root; until then nothing opens it (only files and drafts open).
            Page::Root => div().size_full().into_any_element(),
            Page::File | Page::Draft(_) => self.editor_view(window, cx).into_any_element(),
        }
    }
}
