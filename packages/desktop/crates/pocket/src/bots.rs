//! The Bots page: a list of teammates, each with one lasting chat, the threads it starts, and what it remembers.

mod automate;
mod chat;
mod dialog;
mod fold;
mod list;
mod logic;
mod memory;
mod menu;
mod model;
mod page;
mod panel;
mod settings;
mod threads;
mod work;

use crate::composer::Composer;
use crate::desktop::Desktop;
use crate::desktop::chrome::{Overlay, Screen};
use crate::glide::Glide;
use crate::status::Status;
use agents::bots::{Bot, BotEvent, Edit, Memory, Verb};
use agents::{Agents, Summary};
use dialog::Dialog;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use logic::{Section, Tab, Tabs, ThreadNow};
pub(crate) use menu::AGENTS;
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
    /// How far the row of tabs is scrolled.
    strip: ScrollHandle,
    /// How far the panel's list of threads is.
    threads: UniformListScrollHandle,
    /// Whether the window is too narrow for the panel to stand beside the chat, so it lies over it.
    floats: bool,
    /// Whether the panel is open while it floats, which it never starts as.
    over: bool,
    /// How open the panel is, 0 to 1.
    glide: Glide,
    pub(crate) menu: Option<Menu>,
    /// Where the menu was asked for with a right click; `None` hangs it from its button.
    menu_at: Option<Point<Pixels>>,
    /// The menu of the models the bot on screen can run.
    models: Entity<Composer>,
    pub(crate) dialog: Option<Dialog>,
    fields: Fields,
    memory: HashMap<String, Memory>,
    editing_soul: bool,
    folded: HashSet<Section>,
    /// The long texts shown whole.
    unfolded: HashSet<String>,
    /// The bot `bots.create` is out for.
    creating: Option<String>,
    talks: chat::Talks,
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
        let models = model::picker(window, cx);
        let subs = vec![
            cx.subscribe_in(&models, window, Desktop::on_bot_models),
            cx.observe(&models, |_, _, cx| cx.notify()),
            cx.subscribe(&models.read(cx).search.clone(), |_, _, _: &InputEvent, cx| cx.notify()),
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
            floats: false,
            over: false,
            strip: ScrollHandle::new(),
            threads: UniformListScrollHandle::new(),
            glide: Glide::from(if store.bots.side_shut { 0. } else { 1. }).response(panel::RESPONSE),
            menu: None,
            menu_at: None,
            models,
            dialog: None,
            fields,
            memory: HashMap::new(),
            editing_soul: false,
            folded: HashSet::from([Section::Done]),
            unfolded: HashSet::new(),
            creating: None,
            talks: HashMap::new(),
            work: work::Work::default(),
        };
        (bots, subs)
    }

    pub(crate) fn menu_open(&self, cx: &App) -> bool {
        self.menu.is_some() || self.models.read(cx).draft.menu.is_some()
    }

    pub(crate) fn close_menus(&mut self, cx: &mut App) {
        self.menu = None;
        self.models.update(cx, |c, cx| c.shut_menu(cx));
    }

    /// Whether the panel holds the caption buttons, at the window's top-right, as `SidePanel::holds_caption`.
    fn holds_caption(&self, open: bool) -> bool {
        open && self.glide.at() >= 1.
    }
}

/// `bot`'s tabs, without those of threads that are gone.
fn tabs_of(bots: &Bots, agents: &Agents, bot: &str) -> Tabs {
    let mut tabs = bots.tabs.get(bot).cloned().unwrap_or_default();
    tabs.retain(|t| !matches!(t, Tab::Thread(id) if agents.bots.thread(id).is_none()));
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

    fn bot_online(&self, bot: &Bot) -> bool {
        self.machine_reach(hosts::session::untag(&bot.id).0) == project::start::Reach::Online
    }

    /// The bot's threads, the one that moved last first.
    fn bot_threads(&self, bot: &Bot) -> Vec<ThreadNow<'_>> {
        let online = self.bot_online(bot);
        let mut threads: Vec<ThreadNow> = self
            .agents
            .bots
            .iter()
            .find(|b| b.id == bot.id)
            .map_or(Vec::new(), |b| self.agents.bots.threads(&b.id).map(|t| ThreadNow::new(t, self.agents.get(&t.agent_id), online)).collect());
        threads.sort_by_key(|t| std::cmp::Reverse(t.moved_at()));
        threads
    }

    fn thread_now(&self, id: &str) -> Option<ThreadNow<'_>> {
        let thread = self.agents.bots.thread(id)?;
        let online = self.agents.bots.get(&thread.bot_id).is_some_and(|b| self.bot_online(b));
        Some(ThreadNow::new(thread, self.agents.get(&thread.agent_id), online))
    }

    /// Whether a bot waits for the user, for the dot on the page's button.
    pub(crate) fn bots_wait(&self) -> bool {
        self.agents.bots.iter().any(|b| {
            let chat = self.agents.get(&b.agent_id).filter(|_| self.bot_online(b)).and_then(Status::of);
            matches!(chat, Some(Status::NeedsYou | Status::Failed)) || self.bot_threads(b).iter().any(|t| t.phase.wants_you())
        })
    }

    /// The chat the page's body shows: a bot's main chat by the bot's id, or a thread by its own.
    fn bot_body_chat(&self) -> Option<String> {
        let bot = self.bot_shown().filter(|_| !self.bots.all)?;
        match tabs_of(&self.bots, &self.agents, &bot.id).at() {
            Tab::Chat => Some(bot.id.clone()),
            Tab::Thread(id) => Some(id.clone()),
            Tab::Prs | Tab::Changes => None,
        }
    }

    /// The session behind `chat`, a bot or a thread.
    fn chat_session(&self, chat: &str) -> Option<&Summary> {
        let bots = &self.agents.bots;
        self.agents.get(bots.thread(chat).map(|t| &t.agent_id).or_else(|| bots.get(chat).map(|b| &b.agent_id))?)
    }

    /// The terminals of the sessions whose chats the Bots page shows.
    pub(crate) fn bots_terms(&self) -> Vec<String> {
        self.bot_body_chat().and_then(|c| self.chat_session(&c)).map(|a| a.terminal_id.clone()).into_iter().collect()
    }

    /// Gives the keys to `chat`, or to the page for `None`.
    fn focus_bot_chat(&mut self, chat: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal.focused = None;
        match chat {
            Some(chat) => self.talk(chat, window, cx).focus(window, cx),
            None => window.focus(&self.root, cx),
        }
        cx.notify();
    }

    /// Brings the tab on screen into its row, and gives its chat the keys.
    fn focus_bot_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bot) = self.bot_shown() {
            self.bots.strip.scroll_to_item(tabs_of(&self.bots, &self.agents, &bot.id).index());
        }
        let chat = self.bot_body_chat();
        self.focus_bot_chat(chat.as_deref(), window, cx);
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

    /// Gives the keys back to the pane the sessions show, which the Bots page took them from.
    pub(crate) fn leave_bots(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.terminal.focused.is_some() {
            return;
        }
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
            self.bots.editing_soul = false;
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

    /// Shows a thread of the bot on screen in a tab of its own, which a panel lying over it leaves to it.
    fn open_thread(&mut self, thread: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.bots.over = false;
        self.open_bot_tab(Tab::Thread(thread.to_string()), window, cx);
    }

    fn bot_panel_open(&self) -> bool {
        if self.bots.floats { self.bots.over } else { !self.store.bots.side_shut }
    }

    fn show_bot_panel(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.bots.floats {
            self.bots.over = open;
        } else {
            self.store.bots.side_shut = !open;
            self.save_soon(cx);
        }
        cx.notify();
    }

    fn open_bot_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.bots.page = page;
        if page == Page::Memory {
            self.ask_memory();
        }
        self.show_bot_panel(true, cx);
    }

    /// Opens the Bots page on session `id`: the one behind a bot's main chat or a thread, or one of those delegated to.
    /// False for any other session.
    pub(crate) fn open_bot_session(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(session) = logic::bot_session(&self.agents.list, id) else { return false };
        let Some(bot) = self.agents.bots.get(&session.bot_id).cloned() else { return false };
        let thread = self.agents.bots.thread_of(&session.id).map(|t| t.id.clone());
        self.close_menus(cx);
        self.new_form.update(cx, |f, cx| f.set_shown(false, cx));
        self.screen = Screen::Bots;
        self.pick_bot(&bot.id);
        match thread {
            Some(thread) => self.open_thread(&thread, window, cx),
            None => self.open_bot_tab(Tab::Chat, window, cx),
        }
        self.save_soon(cx);
        true
    }

    /// Esc on the page: shuts what is open over it, else stops the turn of the chat being typed in.
    pub(crate) fn escape_bots(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let was = std::mem::take(&mut self.bots.editing_soul) || std::mem::take(&mut self.bots.all) || self.leave_typed_talk(window, cx);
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
            self.bots.talks.remove(bot);
            self.store.save();
        }
    }

    pub(crate) fn on_bot(&mut self, ev: BotEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            BotEvent::Created { bot, .. } => {
                if self.bots.creating.take_if(|c| *c == bot).is_some() {
                    if self.overlay == Some(Overlay::Bot) {
                        self.close_overlay(window, cx);
                    }
                    self.pick_bot(&bot);
                    self.bots.page = Page::Threads;
                    self.save_soon(cx);
                    self.focus_bot_chat(Some(&bot), window, cx);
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
            // A new link lists them again, and what changed while there was none is in no other event.
            BotEvent::List { .. } if self.bots.page == Page::Memory => self.ask_memory(),
            BotEvent::List { .. }
            | BotEvent::Chat { .. }
            | BotEvent::Said { .. }
            | BotEvent::Doing { .. }
            | BotEvent::Unsent { .. }
            | BotEvent::Steps { .. } => {}
        }
        cx.notify();
    }
}
