//! The Bots page (bots.v2): a column that lists the tasks or the bots, beside the paper the picked one opens on.

mod asked;
pub(crate) mod colors;
mod connectors;
pub(crate) mod history;
pub(crate) mod keys;
mod list;
pub(crate) mod manage;
pub(crate) mod memory;
pub(crate) mod origin;
mod page;
pub(crate) mod panel;
pub(crate) mod rows;
mod setup;
pub(crate) mod soul;
pub(crate) mod status;
pub(crate) mod tab;
pub(crate) mod tasks;
pub(crate) mod visit;
pub(crate) mod wakes;
pub(crate) mod writes;

use crate::desktop::Desktop;
use crate::desktop::chrome::{Overlay, Screen};
use crate::lightbox::Gallery as _;
use crate::region;
use agents::bots::{BotError, BotInfo, BotPatch};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use list::BotList;
pub(crate) use list::logic::stopped;
use memory::MemoryView;
use soul::{SoulEvent, SoulView};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use tab::Tab;

actions!(desktop, [NewBot]);

pub(crate) struct BotScreens {
    pub(crate) list: Entity<BotList>,
    pub(crate) connectors: Entity<connectors::ConnectorsView>,
    pub(crate) soul: Entity<SoulView>,
    pub(crate) memory: Entity<MemoryView>,
    pub(crate) new_bot: Entity<crate::modals::new_bot::NewBotForm>,
    pub(crate) selected: Option<String>,
    pub(crate) tab: Tab,
    pub(crate) reviews: panel::Reviews,
    pub(crate) menu: Option<manage::Menu>,
    efforts: HashMap<(String, String, String), String>,
    pub(crate) wake_editor: Entity<crate::modals::wake_editor::WakeEditor>,
    pub(crate) wake_menu: Option<wakes::Wake>,
    opened: HashSet<String>,
    /// Bots with a live home chat asked for their marks on this connection; pocketd sends them only on `bot.open`.
    marked: HashSet<String>,
    /// The home chat that last took the keys, so a bot newly shown hands them to its own chat once.
    focused: Option<String>,
    /// A create pocketd acked, held until `bot.list` holds the bot it made.
    awaited: Option<crate::modals::new_bot::draft::Submitted>,
    /// The New bot sheet's creates not yet answered, by request id.
    pub(crate) creating: HashMap<String, crate::modals::new_bot::draft::Submitted>,
    memory_of: asked::Asked,
    activity_of: asked::Asked,
    pub(crate) history: history::ChatHistory,
    pub(crate) chat: crate::bot_chat::BotChat,
    pub(crate) threads: crate::bot_chat::threads::Threads,
    /// Since when the page has waited for pocketd's first `bot.list`.
    waiting_since: Option<Instant>,
    /// The problem banners the owner shut this session, by bot and what they said.
    dismissed: HashSet<(String, String)>,
    pub(crate) manage: manage::Manage,
    pub(crate) tasks: tasks::Tasks,
    pub(crate) sheet_focus: crate::modals::focus::SheetFocus,
    pub(crate) keys: keys::MenuKeys,
    pub(crate) writes: writes::Writes,
    entered: bool,
    home_shown: bool,
    visit: Option<visit::Visit>,
    tree_visit: Option<visit::TreeVisit>,
}

/// How long the list waits for pocketd's bots before it says it couldn't load them.
const LIST_WAIT: Duration = Duration::from_secs(10);

/// Whether to welcome the owner to bots: once per desktop, when pocketd has listed only the main bot.
fn should_welcome(listed: bool, bots: usize, welcomed: bool) -> bool {
    listed && bots == 1 && !welcomed
}

/// Whether the list has waited for its bots longer than it should.
fn waited_too_long(since: Option<Instant>, now: Instant) -> bool {
    since.is_some_and(|t| now.saturating_duration_since(t) >= LIST_WAIT)
}

impl BotScreens {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let writes = writes::Writes::new(cx);
        let list = cx.new(|cx| BotList::new(window, cx));
        let soul = cx.new(|cx| SoulView::new(writes.clone(), window, cx));
        let memory = cx.new(|cx| MemoryView::new(writes.clone(), window, cx));
        let new_bot = cx.new(|cx| crate::modals::new_bot::NewBotForm::new(writes.clone(), window, cx));
        let wake_editor = cx.new(|cx| crate::modals::wake_editor::WakeEditor::new(writes.clone(), window, cx));
        let connectors = cx.new(|cx| connectors::ConnectorsView::new(writes.clone(), window, cx));
        let (chat, chat_subs) = crate::bot_chat::BotChat::new(window, cx);
        let (manage, manage_subs) = manage::Manage::new(window, cx);
        let (tasks, tasks_subs) = tasks::Tasks::new(window, cx);
        let mut subs = vec![
            cx.observe(&connectors, |_, _, cx| cx.notify()),
            cx.subscribe_in(&list, window, Desktop::on_roster_event),
            cx.subscribe_in(&soul, window, Desktop::on_soul_event),
            cx.observe(&memory, |_, _, cx| cx.notify()),
            cx.subscribe_in(&new_bot, window, Desktop::on_new_bot_event),
            cx.subscribe_in(&wake_editor, window, Desktop::on_wake_editor_event),
            cx.observe(&soul, |_, _, cx| cx.notify()),
        ];
        let screens = Self {
            list,
            connectors,
            soul,
            memory,
            new_bot,
            selected: None,
            tab: Tab::Chat,
            reviews: Default::default(),
            menu: None,
            efforts: HashMap::new(),
            wake_editor,
            wake_menu: None,
            opened: HashSet::new(),
            marked: HashSet::new(),
            focused: None,
            awaited: None,
            creating: HashMap::new(),
            memory_of: Default::default(),
            activity_of: Default::default(),
            history: Default::default(),
            chat,
            threads: Default::default(),
            waiting_since: None,
            dismissed: HashSet::new(),
            manage,
            tasks,
            sheet_focus: crate::modals::focus::SheetFocus::new(cx),
            keys: keys::MenuKeys::new(cx),
            writes,
            entered: false,
            home_shown: false,
            visit: None,
            tree_visit: None,
        };
        subs.extend(chat_subs);
        subs.extend(manage_subs);
        subs.extend(tasks_subs);
        (screens, subs)
    }

    pub(crate) fn list_failed(&self) -> bool {
        waited_too_long(self.waiting_since, Instant::now())
    }

    pub(crate) fn capture_list_timeout(&mut self) {
        self.waiting_since = Some(Instant::now() - LIST_WAIT);
    }
}

impl Desktop {
    pub(crate) fn bots_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        crate::desktop::caption::set_strip(crate::desktop::caption::HAS_CAPTION);
        if self.first_launch() {
            return self.first_bot(cx);
        }
        let on_tasks = self.on_tasks();
        let narrow = self.bots_narrow() || on_tasks && self.tasks_bare();
        let width = self.bot_screens.tasks.width.clone();
        let probe = canvas(
            {
                let width = width.clone();
                move |bounds, window, _| {
                    let w = f32::from(bounds.size.width);
                    if (width.get() - w).abs() >= 1. {
                        width.set(w);
                        window.refresh();
                    }
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        let over = self.visit_over_task();
        let reading = if on_tasks { over || self.bot_screens.tasks.reading() } else { self.bot_screens.home_shown };
        let column = (!narrow || !reading).then(|| {
            let list = StyleRefinement::default().w_full().flex_1().min_h_0();
            let list = if on_tasks {
                region::cached(&self.bot_screens.tasks.side, list)
            } else {
                self.sync_bot_list(cx);
                region::cached(&self.bot_screens.list, list)
            };
            let column = div().h_full().flex().flex_col().child(self.bots_head(on_tasks, cx)).child(list);
            if narrow { column.flex_1().min_w_0() } else { column.flex_none().w(px(tasks::logic::list_width(width.get()))) }
        });
        let paper = (!narrow || reading).then(|| {
            let visit = if over || self.visit_under_chat() { self.visit_view(window, cx) } else { None };
            let paper = match visit {
                Some(visit) if over => visit,
                Some(visit) => self.bot_home_with(visit, cx),
                None if on_tasks => self.paper_view(),
                None => self.bot_home(),
            };
            let paper = paper.rounded(px(8.)).overflow_hidden().bg(theme::SURFACE_SOLID).shadow(vec![ui::ring(theme::HAIRLINE, 1.)]);
            div().flex_1().min_w_0().flex().p(px(8.)).when(!narrow, |d| d.pl_0()).child(paper)
        });
        let lightbox = self.bot_preview(cx);
        div().relative().flex_1().min_w_0().h_full().flex().child(probe).children(column).children(paper).children(lightbox)
    }

    fn first_launch(&self) -> bool {
        self.screen == Screen::Bots && self.agents.bots.listed && self.agents.bots.bots.is_empty()
    }

    fn first_bot(&self, cx: &mut Context<Self>) -> Div {
        let (pad, lead) = self.bar_start(12., cx);
        let bar = crate::desktop::chrome::drag_area(div()).absolute().top_0().left_0().right_0().h(px(56.)).pl(px(pad)).flex().items_center().children(lead);
        let new = ui::button("bots-first", ui::Variant::Primary, Some("plus"), "New bot");
        let new = new.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_new_bot_in(None, window, cx)));
        div().relative().flex_1().min_w_0().h_full().bg(theme::PAGE).child(bar).child(
            div()
                .id("tasks-no-bots")
                .size_full()
                .p(px(24.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_center()
                .child(ui::mascot(ui::Look::decode(""), 64., ui::Mood::Idle))
                .child(
                    div()
                        .mt(px(16.))
                        .text_size(px(17.))
                        .line_height(px(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child("Make your first bot"),
                )
                .child(
                    div().mt(px(8.)).text_size(px(14.)).line_height(px(21.)).text_color(theme::TEXT_BODY).child("Give a bot a task and review its work here."),
                )
                .child(div().mt(px(16.)).child(new)),
        )
    }

    fn bots_head(&self, on_tasks: bool, cx: &mut Context<Self>) -> Div {
        let (pad, lead) = self.bar_start(12., cx);
        let desktop = cx.weak_entity();
        let switch = self.tasks_available().then(|| {
            ui::segmented_control("bots-switch", &[(true, "Tasks"), (false, "Bots")], on_tasks, false, move |tasks, window, cx| {
                desktop.update(cx, |d, cx| if *tasks { d.show_tasks(window, cx) } else { d.show_roster(window, cx) }).ok();
            })
        });
        let new = if !on_tasks {
            Some(tasks::new_button("bots-new", "New bot").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.open_new_bot_in(None, window, cx))))
        } else {
            // The empty page has its own.
            (!self.tasks_none()).then(|| self.new_task_button("tasks-new", cx))
        };
        crate::desktop::chrome::drag_area(div())
            .h(px(56.))
            .flex_none()
            .pl(px(pad))
            .pr(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .children(lead)
            .children(switch)
            .child(div().flex_1())
            .children(new)
    }

    pub(crate) fn bots_narrow(&self) -> bool {
        self.bot_screens.tasks.width.get() < tasks::logic::NARROW
    }

    pub(crate) fn show_bots_column(&mut self, cx: &mut Context<Self>) {
        self.end_visit();
        self.bot_screens.home_shown = false;
        self.bot_screens.tasks.stop_reading();
        cx.notify();
    }

    fn show_roster(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.on_tasks() {
            self.close_menus(cx);
            self.bot_screens.tasks.forget_origin();
            self.change_tab(Tab::Chat, cx);
            self.settle_shown_bot(window, cx);
        }
    }

    pub(crate) fn bot_muted(&self, bot: &str) -> bool {
        self.store.bots.muted.contains(bot)
    }

    pub(crate) fn set_bot_muted(&mut self, bot: &str, muted: bool, cx: &mut Context<Self>) {
        if muted {
            self.store.bots.muted.insert(bot.to_string());
        } else {
            self.store.bots.muted.remove(bot);
        }
        self.store.save();
        cx.notify();
    }

    pub(crate) fn open_bots(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.agents.bots_v2_offered() {
            return;
        }
        self.close_menus(cx);
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        }
        if self.screen != Screen::Bots {
            self.bot_screens.tasks.turn();
            self.bot_screens.focused = None;
            self.forget_bot_divider();
            if self.bot_screens.tab == Tab::Manage {
                self.bot_screens.soul.update(cx, |s, cx| s.reread(cx));
            }
        }
        self.screen = Screen::Bots;
        if !std::mem::replace(&mut self.bot_screens.entered, true) && self.tasks_available() {
            self.change_tab(Tab::Tasks, cx);
            self.tasks_changed(cx);
        }
        if !self.agents.bots.listed {
            self.wait_for_bots(cx);
        }
        window.focus(&self.root, cx);
        self.settle_shown_bot(window, cx);
        self.welcome_bots(window, cx);
        cx.notify();
    }

    /// Starts the wait for pocketd's bots, redrawing once it runs out so the list can say it couldn't load them.
    fn wait_for_bots(&mut self, cx: &mut Context<Self>) {
        self.bot_screens.waiting_since = Some(Instant::now());
        cx.spawn(async |this, cx| {
            cx.background_executor().timer(LIST_WAIT).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    /// Shows the welcome if it is due, and marks it shown.
    fn welcome_bots(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bots = &self.agents.bots;
        if self.screen != Screen::Bots || self.overlay.is_some() || !should_welcome(bots.listed, bots.bots.len(), self.store.bots.welcomed) {
            return;
        }
        self.store.bots.welcomed = true;
        self.store.save();
        self.open(Overlay::BotWelcome, window, cx);
    }

    pub(crate) fn bots_listed(&self) -> bool {
        self.screen == Screen::Bots && self.agents.bots_v2_offered()
    }

    /// The bot on screen: the one picked while it exists, else the main bot.
    pub(crate) fn shown_bot(&self) -> Option<BotInfo> {
        if !self.bots_listed() {
            return None;
        }
        let bots = &self.agents.bots.bots;
        let picked = self.bot_screens.selected.as_deref().and_then(|id| self.agents.bots.bot(id));
        picked.or_else(|| list::logic::main_bot(bots, self.store.bots.main.as_deref())).cloned()
    }

    pub(crate) fn bots_waiting(&self) -> usize {
        if self.agents.bots_v2_offered() { status::waiting(&self.agents.bots.bots, &self.agents.list, &self.agents.pending) } else { 0 }
    }

    pub(crate) fn open_bot(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.bot_screens.threads.reset();
        self.bot_screens.history.release_unread(bot);
        if self.bot_screens.selected.as_deref() != Some(bot) {
            self.bot_screens.soul.update(cx, |s, _| s.leave());
            self.forget_bot_divider();
            self.bot_screens.reviews.clear();
        }
        self.bot_screens.selected = Some(bot.to_string());
        self.bot_screens.home_shown = true;
        self.change_tab(Tab::Chat, cx);
        self.settle_shown_bot(window, cx);
        cx.notify();
    }

    /// Shows the Chat tab of the bot whose Home chat runs in `terminal`, and says whether there is one.
    pub(crate) fn show_bot_home(&mut self, terminal: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.agents.bots_v2_offered() {
            return false;
        }
        let Some(bot) = list::logic::home_of(&self.agents.bots.bots, terminal).map(|b| b.id.clone()) else { return false };
        self.open_bots(window, cx);
        self.open_bot(&bot, window, cx);
        true
    }

    /// Run when the bot shown may have changed: a running one with no home chat is asked to start it, once, and a home
    /// chat newly shown takes the keys, once.
    pub(crate) fn settle_shown_bot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_memory();
        self.ask_activity();
        self.watch_tasks();
        self.place_bot_divider();
        self.ask_bot_history();
        self.mark_bot_read();
        let Some(bot) = self.shown_bot() else { return };
        if status::wants_open(&bot, &self.bot_screens.opened) {
            self.bot_screens.opened.insert(bot.id.clone());
            self.outbox.local.bot_open(&bot.id);
        } else if !bot.paused && !bot.first_run && bot.host_error.is_empty() && self.live_chat(&bot).is_some() && self.bot_screens.marked.insert(bot.id.clone())
        {
            self.outbox.local.bot_open(&bot.id);
        }
        if bot.terminal_id.is_empty() || self.bot_screens.focused.as_deref() == Some(bot.terminal_id.as_str()) {
            return;
        }
        self.bot_screens.focused = Some(bot.terminal_id.clone());
        cx.defer_in(window, |this, window, cx| this.bot_screens.chat.input.update(cx, |s, cx| s.focus(window, cx)));
    }

    pub(crate) fn set_bot_paused(&mut self, bot: &str, paused: bool, cx: &mut Context<Self>) {
        self.bot_screens.menu = None;
        self.manage_save(bot, None, BotPatch { paused: Some(paused), ..Default::default() }, cx);
    }

    pub(crate) fn change_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.end_visit();
        let came = tab == Tab::Manage && self.bot_screens.tab != tab;
        self.bot_screens.tab = tab;
        self.bot_screens.manage.pages.route.went();
        self.bot_screens.menu = None;
        self.bot_screens.tasks.menu = None;
        self.bot_screens.tasks.turn();
        self.watch_tasks();
        if came {
            self.bot_screens.soul.update(cx, |s, cx| s.reread(cx));
        }
        self.ask_memory();
        cx.notify();
    }

    /// A new pocketd connection has no memory or activity subscriptions, so the page asks again.
    pub(crate) fn bots_reconnected(&mut self) {
        self.bot_screens.memory_of = Default::default();
        self.bot_screens.activity_of = Default::default();
        self.bot_screens.marked.clear();
        self.bot_screens.chat.proofs.forget_unanswered();
        self.bot_screens.chat.answered.reconnected();
        self.bot_screens.tasks.link_lost();
        self.bot_screens.chat.images.loaded.retain(|_, l| !matches!(l, crate::lightbox::Loaded::Waiting));
        self.reset_bot_history();
        self.ask_memory();
        self.ask_activity();
    }

    /// Asks for the shown bot's memory once the Memory page shows it; pocketd then sends each change itself.
    fn ask_memory(&mut self) {
        let shown = self.shown_bot().filter(|_| self.bot_screens.tab == Tab::Manage).map(|b| b.id);
        self.bot_screens.memory_of.show(shown, |bot| self.outbox.local.bot_memory(bot));
    }

    fn ask_activity(&mut self) {
        let shown = self.shown_bot().map(|b| b.id);
        self.bot_screens.activity_of.show(shown, |bot| self.outbox.local.bot_activity(bot));
    }

    fn reask_pages(&mut self, cx: &mut Context<Self>) {
        for page in [&mut self.bot_screens.memory_of, &mut self.bot_screens.activity_of] {
            if page.failed() {
                *page = Default::default();
            }
        }
        self.ask_memory();
        self.ask_activity();
        cx.notify();
    }

    pub(crate) fn bots_menu_open(&self, cx: &App) -> bool {
        self.bot_screens.menu.is_some()
            || self.bot_screens.chat.menu.is_some()
            || self.bot_screens.tasks.menu.is_some()
            || self.bot_screens.wake_menu.is_some()
            || self.bot_screens.list.read(cx).menu_open()
            || self.bot_screens.memory.read(cx).menu_open()
            || self.bot_screens.new_bot.read(cx).picking()
            || self.bot_screens.wake_editor.read(cx).menu_open()
            || self.bot_screens.threads.picking()
    }

    pub(crate) fn shut_bots_menus(&mut self, cx: &mut App) {
        self.bot_screens.menu = None;
        self.bot_screens.chat.menu = None;
        self.bot_screens.tasks.menu = None;
        self.bot_screens.wake_menu = None;
        self.bot_screens.list.update(cx, |l, cx| l.shut_menu(cx));
        self.bot_screens.memory.update(cx, |m, cx| m.shut_menu(cx));
        self.bot_screens.new_bot.update(cx, |f, cx| f.stop_picking(cx));
        self.bot_screens.wake_editor.update(cx, |e, cx| e.shut_menu(cx));
        self.bot_screens.threads.shut_picker();
        self.bot_screens.keys.shut(cx);
    }

    fn on_soul_event(&mut self, soul: &Entity<SoulView>, ev: &SoulEvent, window: &mut Window, cx: &mut Context<Self>) {
        let out = &self.outbox.local;
        match ev {
            SoulEvent::Read { bot, path } => {
                let request = out.bot_file_read(bot, path);
                soul.update(cx, |s, _| s.reading(bot, path, &request));
            }
            SoulEvent::Write { bot, path, content, base } => {
                let request = out.bot_file_write(bot, path, content, base);
                soul.update(cx, |s, cx| s.writing(bot, &request, content, cx));
            }
            SoulEvent::Close => self.shut_purpose(window, cx),
        }
        cx.notify();
    }

    /// Whether `ev` answers a request of the file the soul pages have open.
    pub(crate) fn soul_owns(&self, ev: &agents::Event, cx: &App) -> bool {
        let s = self.bot_screens.soul.read(cx);
        match ev {
            agents::Event::BotFile { request, .. } => s.owns(request),
            agents::Event::BotError(e) => s.owns(&e.request),
            _ => false,
        }
    }

    pub(crate) fn on_soul_reply(&mut self, ev: agents::Event, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            agents::Event::BotFile { request, file } => self.bot_screens.soul.update(cx, |s, cx| s.on_file(&request, &file, window, cx)),
            agents::Event::BotError(e) => self.bot_screens.soul.update(cx, |s, cx| s.on_error(&e, cx)),
            _ => {}
        }
        cx.notify();
    }

    /// pocketd answered a bots.v2 request: the New bot sheet takes its own; any other refusal is an error toast.
    pub(crate) fn on_bot_reply(&mut self, request: &str, error: Option<&BotError>, window: &mut Window, cx: &mut Context<Self>) {
        if self.new_file_answered(request, error, cx) {
            return;
        }
        if self.manage_reply(request, error, cx) || self.write_answered(request, error.map(reply_message), window, cx) {
            return;
        }
        if self.new_bot_reply(request, error, window, cx) {
            return;
        }
        if self.bot_proof_reply(request, error.is_some(), cx) {
            if let Some(e) = error {
                self.fail(reply_message(e), cx);
            }
            cx.notify();
            return;
        }
        if let Some(e) = error {
            self.fail(reply_message(e), cx);
        }
        cx.notify();
    }

    /// A create was acked: the bot is selected, and moved into its folder, once `bot.list` holds it.
    pub(crate) fn await_created_bot(&mut self, submitted: crate::modals::new_bot::draft::Submitted, window: &mut Window, cx: &mut Context<Self>) {
        self.bot_screens.awaited = Some(submitted);
        self.on_bot_list(window, cx);
    }

    pub(crate) fn on_bot_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.outbox.hold_here(self.agents.bots.bots.iter().filter(|b| !b.home_agent_id.is_empty()).map(|b| b.home_agent_id.clone()).collect());
        self.settle_shown_bot(window, cx);
        self.welcome_bots(window, cx);
        self.leave_deleted_bot(window, cx);
        let Some(made) = self.bot_screens.awaited.clone() else { return };
        let Some(id) = crate::modals::new_bot::draft::created(&self.agents.bots.bots, &made.name).map(|b| b.id.clone()) else { return };
        self.bot_screens.awaited = None;
        if let Some(folder) = made.folder {
            self.outbox.local.group_move(&id, Some(&folder));
        }
        self.open_bot(&id, window, cx);
        if self.screen != Screen::Bots {
            self.open_bots(window, cx);
        }
    }

    /// Bots was turned on or off in Experiments. Off takes down its alerts; on, what came meanwhile is no news.
    pub(crate) fn bots_switched(&mut self, cx: &mut Context<Self>) {
        self.agents.bots_enabled = self.store.bots.enabled;
        for id in self.agents.switched_off() {
            cx.dismiss_system_notification(id).detach();
        }
        self.quiet_tasks(cx);
        self.tasks_changed(cx);
        self.automations_changed(cx);
        self.sync_alerts(cx);
    }

    /// Called when pocketd's caps change: an older one keeps no bots.
    pub(crate) fn leave_unoffered_bots(&mut self) {
        if self.screen == Screen::Bots && !self.agents.bots_v2_offered() {
            self.screen = Screen::Sessions;
        }
        if !self.tasks_available() && self.bot_screens.tab == Tab::Tasks {
            self.bot_screens.tab = Tab::Chat;
        }
    }

    pub(crate) fn escape_bots(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.bot_screens.chat.images.lightbox.is_some() {
            self.close_lightbox(cx);
            return window.focus(&self.root, cx);
        }
        if self.close_menus(cx) || self.leave_answer(window, cx) || self.escape_tasks(window, cx) || self.escape_manage(window, cx) {
            return;
        }
        if self.back_to_task(window, cx) {
            return;
        }
        if self.bot_screens.tab != Tab::Chat {
            self.change_tab(Tab::Chat, cx);
        } else if self.bot_screens.threads.view != crate::bot_chat::threads::View::Home {
            self.show_threads(crate::bot_chat::threads::View::Home, cx);
        } else {
            self.screen = Screen::Sessions;
            cx.notify();
        }
    }
}

pub(crate) fn reply_message(e: &BotError) -> String {
    match e.code.as_str() {
        agents::bots::BOT_EXISTS => "A bot with that name already exists. Pick another name.".to_string(),
        agents::bots::UNKNOWN_BOT => "That bot is gone. It was deleted, maybe on another device.".to_string(),
        agents::bots::DRAFT_GONE => "That proposal is gone: it was accepted, dismissed or it expired.".to_string(),
        _ if e.message.trim().is_empty() => "Something went wrong. Try again.".to_string(),
        _ => e.message.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::{LIST_WAIT, reply_message, should_welcome, waited_too_long};
    use agents::bots::{BOT_EXISTS, BotError};
    use std::time::Instant;

    #[test]
    fn the_welcome_waits_for_the_list_and_comes_once_while_only_the_main_bot_exists() {
        assert!(should_welcome(true, 1, false));
        assert!(!should_welcome(false, 0, false), "not while the list loads");
        assert!(!should_welcome(true, 2, false));
        assert!(!should_welcome(true, 1, true));
    }

    #[test]
    fn the_list_gives_up_on_pocketd_only_after_its_wait() {
        let start = Instant::now();
        assert!(!waited_too_long(None, start + LIST_WAIT));
        assert!(!waited_too_long(Some(start), start + LIST_WAIT / 2));
        assert!(waited_too_long(Some(start), start + LIST_WAIT));
    }

    #[test]
    fn a_refusal_reads_as_a_plain_line_and_pocketds_own_words_otherwise() {
        let refused = |code: &str, message: &str| BotError { code: code.into(), message: message.into(), ..Default::default() };
        assert_eq!(reply_message(&refused(BOT_EXISTS, "raw")), "A bot with that name already exists. Pick another name.");
        assert_eq!(reply_message(&refused("spawn_failed", "claude exited")), "claude exited");
        assert_eq!(reply_message(&refused("", " ")), "Something went wrong. Try again.");
    }
}
