//! The Bots page: a list of teammates, each with one lasting chat, the threads it starts, and what it remembers.

mod automate;
mod dialog;
mod list;
mod logic;
mod memory;
mod menu;
mod page;
mod panel;
mod settings;
mod threads;
mod work;

use crate::desktop::Desktop;
use crate::desktop::chrome::{Overlay, Screen};
use crate::glide::Glide;
use agents::bots::{Bot, BotEvent, Edit, Memory, Verb};
use agents::{Agents, Summary};
use dialog::Dialog;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use logic::{Phase, Section, Tab, Tabs};
use menu::Menu;
use std::collections::{HashMap, HashSet};
use store::Store;
use workspace::Tab as PaneTab;

/// What the panel beside the chat shows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Threads,
    Memory,
    Automations,
    Settings,
}

pub(crate) struct Bots {
    /// Every bot as a grid, in place of the one on screen.
    all: bool,
    tabs: HashMap<String, Tabs>,
    page: Page,
    /// The thread the panel shows in place of its pages.
    thread: Option<String>,
    /// How open the panel is, 0 to 1.
    glide: Glide,
    pub(crate) menu: Option<Menu>,
    /// Where the menu was asked for with a right click; `None` hangs it from its button.
    menu_at: Option<Point<Pixels>>,
    pub(crate) dialog: Option<Dialog>,
    fields: Fields,
    memory: HashMap<String, Memory>,
    editing_soul: bool,
    folded: HashSet<Section>,
    /// The bot `bots.create` is out for.
    creating: Option<String>,
    /// The chat to hand the keys to once pocketd has listed its session.
    land: Option<String>,
    work: work::Work,
}

struct Fields {
    /// A dialog's name.
    name: Entity<InputState>,
    /// A dialog's longer text.
    text: Entity<TextareaState>,
    /// An automation's time of day.
    time: Entity<InputState>,
    /// The name in the bot's settings.
    title: Entity<InputState>,
    soul: Entity<TextareaState>,
    remember: Entity<InputState>,
}

impl Bots {
    pub(crate) fn new(store: &Store, window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let fields = Fields {
            name: cx.new(|cx| InputState::new(window, cx)),
            text: cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8)),
            time: cx.new(|cx| InputState::new(window, cx).placeholder(crate::automations::logic::DEFAULT_TIME)),
            title: cx.new(|cx| InputState::new(window, cx)),
            soul: cx.new(|cx| TextareaState::new(window, cx).auto_grow(10, 24)),
            remember: cx.new(|cx| InputState::new(window, cx).placeholder(i18n::t("Add something to remember"))),
        };
        let subs = vec![
            cx.subscribe_in(&fields.name, window, |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } => this.submit_bot_dialog(window, cx),
                _ => cx.notify(),
            }),
            cx.subscribe(&fields.text, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&fields.time, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe_in(&fields.title, window, |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } => window.focus(&this.root, cx),
                InputEvent::Blur => this.save_bot_name(cx),
                _ => {}
            }),
            cx.subscribe_in(&fields.remember, window, |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.remember(window, cx);
                }
            }),
        ];
        let bots = Self {
            all: false,
            tabs: HashMap::new(),
            page: Page::Threads,
            thread: None,
            glide: Glide::from(if store.bots.side_shut { 0. } else { 1. }).response(panel::RESPONSE),
            menu: None,
            menu_at: None,
            dialog: None,
            fields,
            memory: HashMap::new(),
            editing_soul: false,
            folded: HashSet::new(),
            creating: None,
            land: None,
            work: work::Work::default(),
        };
        (bots, subs)
    }

    /// Whether the panel holds the caption buttons, at the window's top-right, as `SidePanel::holds_caption`.
    fn holds_caption(&self, open: bool) -> bool {
        open && self.glide.at() >= 1.
    }
}

/// `bot`'s tabs, without those of threads that are gone.
fn tabs_of(bots: &Bots, agents: &Agents, bot: &str) -> Tabs {
    let mut tabs = bots.tabs.get(bot).cloned().unwrap_or_default();
    tabs.retain(|t| !matches!(t, Tab::Thread(id) if agents.get(id).is_none()));
    tabs
}

impl Desktop {
    /// The bot on screen: the last one opened, else the first listed.
    fn bot_shown(&self) -> Option<&Bot> {
        let at = self.store.bots.at.as_deref().and_then(|id| self.agents.bots.get(id));
        at.or_else(|| self.bots_listed().into_iter().next())
    }

    /// The bots in the order the list shows them, before it sorts them into folders.
    fn bots_listed(&self) -> Vec<&Bot> {
        self.store.bots.sorted(self.agents.bots.iter().collect(), |b| &b.id)
    }

    /// The bot whose session runs in `terminal`.
    pub(crate) fn bot_of(&self, terminal: &str) -> Option<&Bot> {
        let bot = &self.summary(terminal)?.bot_id;
        (!bot.is_empty()).then(|| self.agents.bots.get(bot)).flatten()
    }

    fn bot_online(&self, bot: &Bot) -> bool {
        self.machine_reach(hosts::session::untag(&bot.id).0) == project::start::Reach::Online
    }

    fn bot_threads(&self, bot: &Bot) -> Vec<(Phase, &Summary)> {
        let online = self.bot_online(bot);
        logic::threads(&self.agents.list, bot).into_iter().map(|a| (Phase::of(a, self.agents.bots.done(&a.id), online), a)).collect()
    }

    /// Whether a bot waits for the user, for the dot on the page's button.
    pub(crate) fn bots_wait(&self) -> bool {
        self.agents.bots.iter().any(|b| {
            let chat = self.agents.get(&b.agent_id).map(|a| Phase::of(a, false, self.bot_online(b)));
            chat.is_some_and(Phase::wants_you) || self.bot_threads(b).iter().any(|(p, _)| p.wants_you())
        })
    }

    /// A thread's title: the one the user gave its worktree, else its session's.
    fn thread_title(&self, a: &Summary) -> String {
        self.thread_tree(a).and_then(|t| self.agents.given_name(t)).map_or_else(|| crate::status::title(a), str::to_string)
    }

    /// The session the page's body shows.
    fn bot_body_session(&self) -> Option<String> {
        let bot = self.bot_shown().filter(|_| !self.bots.all)?;
        match tabs_of(&self.bots, &self.agents, &bot.id).at() {
            Tab::Chat => Some(bot.agent_id.clone()).filter(|id| !id.is_empty()),
            Tab::Thread(id) => Some(id.clone()),
            Tab::Prs | Tab::Changes => None,
        }
    }

    /// The thread the panel shows, while it is open.
    fn bot_side_session(&self) -> Option<&Summary> {
        self.bots.thread.as_deref().filter(|_| !self.bots.all && !self.store.bots.side_shut).and_then(|id| self.agents.get(id))
    }

    /// The terminals of the chats the Bots page shows.
    pub(crate) fn bots_terms(&self) -> Vec<String> {
        let body = self.bot_body_session().and_then(|id| self.agents.get(&id).map(|a| a.terminal_id.clone()));
        body.into_iter().chain(self.bot_side_session().map(|a| a.terminal_id.clone())).collect()
    }

    /// Gives the keys to the chat of `session`, or to the page while it isn't listed.
    fn focus_bot_session(&mut self, session: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        match session.and_then(|id| self.agents.get(id)).map(|a| a.terminal_id.clone()) {
            Some(terminal) => self.focus_chat_or_terminal(terminal, window, cx),
            None => {
                self.bots.land = session.map(str::to_string);
                self.terminal.focused = None;
                window.focus(&self.root, cx);
            }
        }
        cx.notify();
    }

    fn focus_bot_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.bot_body_session();
        self.focus_bot_session(session.as_deref(), window, cx);
    }

    pub(crate) fn open_bots(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.new_form.update(cx, |f, cx| f.set_shown(false, cx));
        self.screen = Screen::Bots;
        self.focus_bot_body(window, cx);
    }

    /// Back to the sessions, with the keys in the pane they show rather than in a chat left behind on another page.
    pub(crate) fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.screen = Screen::Sessions;
        self.leave_bots(window, cx);
        cx.notify();
    }

    /// Takes the keys back from a bot's chat once its page is left.
    pub(crate) fn leave_bots(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(terminal) = self.terminal.focused.clone().filter(|t| self.bot_of(t).is_some()) else { return };
        self.terminal.focused.take_if(|t| *t == terminal);
        match self.pane_tab(self.focused_pane(cx), cx) {
            Some(PaneTab::Term(t)) => self.focus_chat_or_terminal(t, window, cx),
            _ => window.focus(&self.root, cx),
        }
    }

    pub(crate) fn leave_unoffered_bots(&mut self) {
        if self.screen == Screen::Bots && !self.agents.bots_offered() {
            self.screen = Screen::Sessions;
        }
    }

    /// Shows `bot` in place of the one on screen.
    fn pick_bot(&mut self, bot: &str) {
        self.bots.all = false;
        if self.store.bots.at.as_deref() != Some(bot) {
            (self.bots.thread, self.bots.editing_soul) = (None, false);
            self.store.bots.at = Some(bot.to_string());
        }
        if self.bots.page == Page::Memory {
            self.ask_memory();
        }
    }

    fn open_bot(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_bot(bot);
        self.save_soon(cx);
        self.focus_bot_body(window, cx);
    }

    fn open_bot_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bot) = self.bot_shown().map(|b| b.id.clone()) else { return };
        if matches!(&tab, Tab::Thread(id) if self.bots.thread.as_ref() == Some(id)) {
            self.bots.thread = None;
        }
        self.bots.tabs.entry(bot).or_default().open(tab);
        self.focus_bot_body(window, cx);
    }

    fn close_bot_tab(&mut self, tab: &Tab, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bot) = self.bot_shown().map(|b| b.id.clone()) else { return };
        self.bots.tabs.entry(bot).or_default().close(tab);
        self.focus_bot_body(window, cx);
    }

    /// Goes to the next or the previous tab; false away from a bot.
    pub(crate) fn step_bot_tab(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(bot) = self.bot_shown().filter(|_| self.screen == Screen::Bots && !self.bots.all).map(|b| b.id.clone()) else { return false };
        self.bots.tabs.entry(bot).or_default().step(by);
        self.focus_bot_body(window, cx);
        true
    }

    /// Shows a thread of the bot on screen: in its tab when it has one, else in the panel.
    fn open_thread(&mut self, thread: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bot) = self.bot_shown().map(|b| b.id.clone()) else { return };
        let tab = Tab::Thread(thread.to_string());
        if self.bots.tabs.get(&bot).is_some_and(|t| t.has(&tab)) {
            return self.open_bot_tab(tab, window, cx);
        }
        self.bots.thread = Some(thread.to_string());
        self.show_bot_panel(true, cx);
        self.focus_bot_session(Some(thread), window, cx);
    }

    fn close_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.bots.thread = None;
        self.focus_bot_body(window, cx);
    }

    fn show_bot_panel(&mut self, open: bool, cx: &mut Context<Self>) {
        self.store.bots.side_shut = !open;
        self.save_soon(cx);
        cx.notify();
    }

    fn open_bot_page(&mut self, page: Page, cx: &mut Context<Self>) {
        (self.bots.page, self.bots.thread) = (page, None);
        if page == Page::Memory {
            self.ask_memory();
        }
        self.show_bot_panel(true, cx);
    }

    /// Opens the Bots page on session `id`: a bot's main chat, one of its threads, or a session one of those delegated to.
    /// False for any other session.
    pub(crate) fn open_bot_session(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(bot) = logic::bot_behind(&self.agents.list, id).and_then(|b| self.agents.bots.get(b)).cloned() else { return false };
        self.close_menus(cx);
        self.new_form.update(cx, |f, cx| f.set_shown(false, cx));
        self.screen = Screen::Bots;
        self.pick_bot(&bot.id);
        if bot.agent_id == id {
            self.open_bot_tab(Tab::Chat, window, cx);
        } else {
            self.open_thread(id, window, cx);
        }
        self.save_soon(cx);
        true
    }

    /// Esc on the page; false leaves it to the chat, which stops its turn with it.
    pub(crate) fn escape_bots(&mut self, cx: &mut Context<Self>) -> bool {
        let was = std::mem::take(&mut self.bots.editing_soul) || std::mem::take(&mut self.bots.all);
        cx.notify();
        was
    }

    /// Sends `verb` for `bot`, saying so when its computer can't be reached.
    fn ask_bot(&self, bot: &str, verb: Verb, cx: &mut Context<Self>) -> bool {
        let sent = self.outbox.bot(bot, verb);
        if !sent {
            let host = hosts::session::untag(bot).0.map(|h| self.host_name(h)).unwrap_or_default();
            self.fail(i18n::tf("{} is offline", &[&host]), cx);
        }
        sent
    }

    fn edit_bot(&self, bot: &str, edit: Edit, cx: &mut Context<Self>) {
        self.ask_bot(bot, Verb::Update(edit), cx);
    }

    fn pause_bot(&mut self, bot: &str, cx: &mut Context<Self>) {
        let Some(b) = self.agents.bots.get(bot).cloned() else { return };
        if self.ask_bot(bot, Verb::Pause { paused: !b.paused }, cx) {
            self.tell(if b.paused { i18n::tf("{} is back", &[&b.name]) } else { i18n::tf("{} is paused", &[&b.name]) }, cx);
        }
    }

    fn delete_bot(&mut self, bot: &str, cx: &mut Context<Self>) {
        if self.ask_bot(bot, Verb::Delete {}, cx) {
            self.store.bots.forget(bot);
            self.bots.tabs.remove(bot);
            self.bots.memory.remove(bot);
            self.bots.thread = None;
            self.store.save();
        }
    }

    pub(crate) fn on_bot(&mut self, ev: BotEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            BotEvent::List { .. } => {}
            BotEvent::Created { bot, agent } => {
                if self.bots.creating.take_if(|c| *c == bot).is_some() {
                    if self.overlay == Some(Overlay::Bot) {
                        self.close_overlay(window, cx);
                    }
                    self.pick_bot(&bot);
                    self.bots.page = Page::Threads;
                    self.save_soon(cx);
                    self.focus_bot_session(Some(&agent), window, cx);
                }
            }
            BotEvent::CreateFailed { bot, reason } => {
                if self.bots.creating.take_if(|c| *c == bot).is_some() {
                    match &mut self.bots.dialog {
                        Some(Dialog::New(d)) => d.error = Some(reason),
                        _ => self.fail(reason, cx),
                    }
                }
            }
            BotEvent::Failed(reason) => self.fail(reason, cx),
            BotEvent::Memory { bot, memory } => _ = self.bots.memory.insert(bot, memory),
            BotEvent::MemoryChanged(bot) => {
                if self.bots.page == Page::Memory && self.bot_shown().is_some_and(|b| b.id == bot) {
                    self.ask_memory();
                }
            }
        }
        cx.notify();
    }

    /// Hands the keys to a chat that wasn't listed yet when it was opened.
    fn land_bot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let listed = self.bots.land.clone().filter(|id| self.agents.get(id).is_some());
        if let Some(id) = listed {
            self.bots.land = None;
            cx.defer_in(window, move |this, window, cx| {
                if this.screen == Screen::Bots && this.overlay.is_none() {
                    this.focus_bot_session(Some(&id), window, cx);
                }
            });
        }
    }
}
