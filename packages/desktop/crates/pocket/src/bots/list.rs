//! The bots in the page's column: a search, then a row per bot, the ones that wait on the owner first, then the threads
//! the search finds.

pub(crate) mod logic;

use super::keys::MenuKeys;
use crate::bots::tasks::ids::segment;
use crate::bots::tasks::{note, off, small};
use crate::desktop::Desktop;
use crate::modals::focus::{mark, stop};
use crate::sidebar::rail::tipped;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use logic::Standing;
use theme::*;
use ui::{Look, Variant};

const ROW: f32 = 62.;

#[derive(Clone, PartialEq)]
pub(crate) struct Row {
    pub id: String,
    pub name: String,
    pub look: Look,
    pub standing: Standing,
    pub line: String,
    pub machine: String,
    /// Another bot has its name.
    pub shared_name: bool,
    /// Its chat changed since the owner last looked.
    pub unread: bool,
    pub paused: bool,
    pub muted: bool,
    /// Its machine can be reached.
    pub here: bool,
}

/// A thread the search found.
#[derive(Clone, PartialEq)]
pub(crate) struct Found {
    pub bot: String,
    pub owner: String,
    pub task: String,
    pub title: String,
}

/// The plain data `Desktop` hands the list each frame.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Frame {
    pub rows: Vec<Row>,
    pub threads: Vec<Found>,
    pub selected: Option<String>,
    /// There are bots, whatever the search leaves.
    pub any: bool,
    pub listed: bool,
    /// pocketd said hello a while ago and still sent no bots.
    pub failed: bool,
    /// This computer's pocketd can be reached.
    pub linked: bool,
}

impl Frame {
    /// What stands in the list, as a capture names it.
    fn state(&self) -> &'static str {
        match self {
            Frame { listed: false, failed: true, .. } => "bots-failed",
            Frame { listed: false, .. } => "bots-loading",
            Frame { any: false, .. } => "bots-empty",
            Frame { rows, threads, .. } if rows.is_empty() && threads.is_empty() => "bots-no-match",
            _ => "bots-ready",
        }
    }
}

pub(crate) enum BotListEvent {
    /// The search changed; true as it starts.
    Search(bool),
    Select(String),
    /// A bot reached with the arrow keys, which shows at once.
    Step(String),
    OpenThread(Found),
    New,
    Manage(String),
    MarkUnread(String),
    Pause(String, bool),
    Mute(String, bool),
    Stop(String),
    Retry,
    Delete(String),
}

pub(crate) struct BotList {
    frame: Frame,
    /// The bot whose menu is open, and where it was right-clicked; else it hangs from the row's button.
    menu: Option<(String, Option<Point<Pixels>>)>,
    keys: MenuKeys,
    search: Entity<InputState>,
    searching: bool,
    /// The found thread last opened, marked until another row is.
    opened: Option<Found>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    _search: Subscription,
}

impl EventEmitter<BotListEvent> for BotList {}

impl BotList {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find a bot or thread"));
        let _search = cx.subscribe(&search, |this, search, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                let searching = !search.read(cx).value().trim().is_empty();
                let starts = searching && !std::mem::replace(&mut this.searching, searching);
                this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                this.emit(BotListEvent::Search(starts), cx);
            }
        });
        Self {
            frame: Frame::default(),
            menu: None,
            keys: MenuKeys::new(cx),
            search,
            searching: false,
            opened: None,
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            _search,
        }
    }

    pub(crate) fn set(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if self.frame != frame {
            self.frame = frame;
            crate::region::notify_after_draw(cx);
        }
    }

    pub(crate) fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_string()
    }

    pub(crate) fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    pub(crate) fn shut_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            self.keys.shut(cx);
            cx.notify();
        }
    }

    fn on_thread(&self) -> Option<usize> {
        let opened = self.opened.as_ref().filter(|t| self.frame.selected.as_ref() == Some(&t.bot))?;
        self.frame.threads.iter().position(|t| t == opened)
    }

    fn emit(&mut self, ev: BotListEvent, cx: &mut Context<Self>) {
        self.menu = None;
        match &ev {
            BotListEvent::OpenThread(t) => self.opened = Some(t.clone()),
            BotListEvent::Select(_) | BotListEvent::Step(_) | BotListEvent::Search(_) => self.opened = None,
            _ => {}
        }
        cx.emit(ev);
        cx.notify();
    }

    fn open_menu(&mut self, id: &str, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let open = self.menu.as_ref().is_some_and(|(o, _)| o == id);
        self.menu = (!open).then(|| (id.to_string(), at));
        cx.notify();
    }

    /// Up and Down go to the row above or below, without leaving the list; Return goes to its chat.
    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.modifiers.modified() || !self.focus.is_focused(window) {
            return;
        }
        let Frame { rows, threads, .. } = &self.frame;
        let at = self.on_thread().map(|i| rows.len() + i).or_else(|| rows.iter().position(|r| Some(&r.id) == self.frame.selected.as_ref()));
        let ev_at = |i: usize, step: bool| match rows.get(i) {
            Some(r) if step => Some(BotListEvent::Step(r.id.clone())),
            Some(r) => Some(BotListEvent::Select(r.id.clone())),
            None => threads.get(i - rows.len()).cloned().map(BotListEvent::OpenThread),
        };
        if ev.keystroke.key == "enter"
            && let Some(open) = at.and_then(|i| ev_at(i, false))
        {
            cx.stop_propagation();
            return self.emit(open, cx);
        }
        let to = match (ev.keystroke.key.as_str(), at) {
            ("up", Some(i)) => i.checked_sub(1),
            ("down", Some(i)) => Some(i + 1),
            ("up" | "down", None) => Some(0),
            _ => return,
        };
        cx.stop_propagation();
        if let Some((i, open)) = to.and_then(|i| Some((i, ev_at(i, true)?))) {
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
            self.emit(open, cx);
            let focus = self.focus.clone();
            cx.defer_in(window, move |_, window, cx| cx.defer_in(window, move |_, window, cx| window.focus(&focus, cx)));
        }
    }

    fn search_field(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let focused = self.search.read(cx).focus_handle(cx).is_focused(window);
        div()
            .id("bots-search")
            .h(px(34.))
            .mx(px(12.))
            .mb(px(10.))
            .px(px(8.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .rounded(px(8.))
            .bg(SURFACE_SOLID)
            .shadow(vec![if focused { ui::ring(ACCENT_RING, 2.) } else { ui::ring(SEPARATOR, 1.) }])
            .child(icon("search", 14., TEXT_2))
            .child(div().flex_1().min_w_0().text_size(px(13.)).child(Input::new(&self.search).appearance(false).p_0()))
            .when(self.searching, |d| d.child(stop(ui::icon_button_sized("bot-search-clear", "x", 20., TEXT_2)).on_click(cx.listener(Self::clear_search))))
    }

    fn clear_search(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.searching = false;
        self.search.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
        self.emit(BotListEvent::Search(false), cx);
    }

    fn row(&self, r: &Row, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let selected = self.on_thread().is_none() && self.frame.selected.as_deref() == Some(r.id.as_str());
        let (id, menu_id, more_id) = (r.id.clone(), r.id.clone(), r.id.clone());
        let group = SharedString::from(format!("bot-row-group-{}", r.id));
        let quiet = if selected { TEXT_BODY } else { TEXT_2 };
        let name = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .child(div().min_w_0().truncate().text_size(px(14.)).line_height(px(19.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(r.name.clone()))
            .when(r.shared_name, |d| d.child(div().min_w_0().truncate().text_size(px(12.)).text_color(quiet).child(r.machine.clone())))
            .when(r.unread, |d| d.child(ui::dot(8., crate::bots::colors::UNREAD)));
        let open = self.menu.as_ref().is_some_and(|(id, _)| *id == r.id);
        let reached = selected && self.focus.contains_focused(window, cx) && window.last_input_was_keyboard();
        let bare = !open && !reached;
        let view = cx.weak_entity();
        let more = self.keys.opener(
            ui::icon_button_sized(SharedString::from(format!("bot-row-more-{}", r.id)), "more", 24., TEXT_2)
                .when(bare, |b| b.invisible().group_hover(group.clone(), |s| s.visible())),
            open,
            move |_, cx| _ = view.update(cx, |this, cx| this.open_menu(&more_id, None, cx)),
        );
        let more = if selected { more } else { more.tab_stop(false) };
        let hung = self.menu.as_ref().filter(|(id, at)| *id == r.id && at.is_none()).and_then(|_| self.menu(cx)).map(|m| ui::dropdown_right(28., m));
        let word = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.))
            .text_color(if r.standing.dotted() { r.standing.color() } else { quiet })
            .when(r.standing.dotted(), |d| d.child(ui::dot(6., r.standing.color())))
            .child(r.standing.word())
            .when(!bare, |d| d.invisible())
            .group_hover(group.clone(), |s| s.invisible());
        let row = div()
            .id(SharedString::from(format!("bot-row-{}", r.id)))
            .group(group)
            .relative()
            .size_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .rounded(px(12.))
            .cursor_pointer()
            .when(selected, |d| d.bg(FILL_3))
            .when(!selected, |d| d.hover(|s| s.bg(FILL_2)))
            .child(div().flex_none().when(r.standing >= Standing::Paused, |d| d.opacity(0.6)).child(ui::mascot(r.look, 36., r.standing.mood())))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(name)
                    .child(div().text_size(px(13.)).line_height(px(18.)).text_color(quiet).truncate().child(r.line.clone())),
            )
            .child(word)
            .child(div().absolute().right(px(8.)).top(px(19.)).child(more).children(hung))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.emit(BotListEvent::Select(id.clone()), cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, _, cx| this.open_menu(&menu_id, Some(e.position), cx)));
        tipped(row, r.machine.clone())
    }

    fn thread(&self, at: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = &self.frame.threads[at];
        let (found, open) = (t.clone(), self.on_thread() == Some(at));
        div()
            .id(SharedString::from(format!("bot-found-thread-{}", segment(&t.task))))
            .size_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .rounded(px(12.))
            .cursor_pointer()
            .map(|d| if open { d.bg(FILL_3) } else { d.hover(|s| s.bg(FILL_2)) })
            .child(div().size(px(36.)).flex_none().flex().items_center().justify_center().child(icon("list-tree", 16., TEXT_2)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_size(px(14.)).line_height(px(19.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(t.title.clone()))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .text_color(if open { TEXT_BODY } else { TEXT_2 })
                            .child(format!("Thread · {}", t.owner)),
                    ),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.emit(BotListEvent::OpenThread(found.clone()), cx)))
    }

    fn menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (id, _) = self.menu.as_ref()?;
        let row = self.frame.rows.iter().find(|r| r.id == *id)?;
        let item = |key: &str, glyph: &str, label: &str, ev: fn(String) -> BotListEvent, cx: &mut Context<Self>| {
            let bot = id.clone();
            stop(ui::menu_row(SharedString::from(format!("bot-row-{key}")), glyph, label, None))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.emit(ev(bot.clone()), cx)))
        };
        let online = |row: Stateful<Div>, here: bool| if here { row } else { off(row) };
        let pause = if row.paused {
            item("wake", "play", "Wake", |b| BotListEvent::Pause(b, false), cx)
        } else {
            item("pause", "moon", "Pause", |b| BotListEvent::Pause(b, true), cx)
        };
        let mute = if row.muted {
            item("unmute", "bell", "Unmute notifications", |b| BotListEvent::Mute(b, false), cx)
        } else {
            item("mute", "bell", "Mute notifications", |b| BotListEvent::Mute(b, true), cx)
        };
        let bot = id.clone();
        let delete = stop(ui::danger_row("bot-row-delete", "trash", "Delete bot…")).on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.keys.back(window, cx);
            this.emit(BotListEvent::Delete(bot.clone()), cx)
        }));
        let list = ui::pop(div().occlude().w(px(220.)).p(px(4.)).rounded(px(R_POPOVER)).flex().flex_col())
            .child(item("open", "sidechat", "Open chat", BotListEvent::Select, cx))
            .child(item("manage", "settings", "Manage", BotListEvent::Manage, cx))
            .child(online(item("mark-unread", "eye", "Mark as unread", BotListEvent::MarkUnread, cx), self.frame.linked))
            .child(ui::menu_divider())
            .child(online(pause, self.frame.linked))
            .child(mute)
            .when(row.standing == Standing::Working, |d| {
                d.child(online(item("stop", "stop", "Stop what it’s doing", BotListEvent::Stop, cx), self.frame.linked && row.here))
            })
            .child(ui::menu_divider())
            .child(delete)
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.shut_menu(cx)));
        Some(ui::menu_in("bot-list-menu-in", self.keys.menu("bot-list-menu", list)).into_any_element())
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let f = &self.frame;
        let rest = || div().flex_1().flex().flex_col().items_center().justify_center().gap(px(12.)).p(px(24.)).text_center();
        if !f.listed && !f.failed {
            return rest().child(note("Loading bots…")).into_any_element();
        }
        if !f.listed {
            let retry = small("bot-list-retry", Variant::Secondary, None, "Retry")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.emit(BotListEvent::Retry, cx)));
            return rest().child(note("Couldn’t load bots.").text_color(TEXT_BODY)).child(retry).into_any_element();
        }
        if !f.any {
            let new = small("bot-list-empty-new", Variant::Secondary, Some("plus"), "New bot")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.emit(BotListEvent::New, cx)));
            return rest()
                .child(ui::mascot(Look::default(), 48., ui::Mood::Idle))
                .child(note("Make your first bot").text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT))
                .child(note("Give a bot a task and review its work here."))
                .child(new)
                .into_any_element();
        }
        if f.rows.is_empty() && f.threads.is_empty() {
            let clear = small("bot-list-clear", Variant::Secondary, None, "Clear search").on_click(cx.listener(Self::clear_search));
            return rest().child(note("No matches")).child(clear).into_any_element();
        }
        let rows = uniform_list(
            "bot-rows",
            f.rows.len() + f.threads.len(),
            cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                range
                    .map(|i| {
                        let row = match this.frame.rows.get(i) {
                            Some(r) => this.row(r, window, cx),
                            None => this.thread(i - this.frame.rows.len(), cx),
                        };
                        div().w_full().h(px(ROW)).px(px(8.)).child(row)
                    })
                    .collect()
            }),
        )
        .size_full()
        .track_scroll(&self.scroll);
        div()
            .id("bot-rows-area")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .relative()
            .flex_1()
            .min_h_0()
            .child(rows)
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }
}

impl Render for BotList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let search = self.frame.any.then(|| self.search_field(window, cx));
        let at = self.menu.as_ref().and_then(|(_, at)| *at);
        let menu = at.and_then(|at| {
            let menu = self.menu(cx)?;
            Some(deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(menu)).with_priority(2))
        });
        div()
            .id("bots-list")
            .size_full()
            .flex()
            .flex_col()
            .children(search)
            .child(self.body(cx))
            .child(mark(self.frame.state()))
            .when(!self.frame.linked, |d| d.child(mark("bots-offline")))
            .children(menu)
    }
}

impl Desktop {
    pub(crate) fn sync_bot_list(&self, cx: &mut Context<Self>) {
        let query = self.bot_screens.list.read(cx).query(cx);
        let roster = &self.agents.bots;
        let shown = self.shown_bot().map(|b| b.id);
        let reading = self.bot_screens.tab == super::tab::Tab::Chat;
        let tasks = logic::by_bot(self.agents.work.tasks.values().filter_map(|t| t.row.as_ref()));
        let shared = logic::shared_names(&roster.bots);
        let mut rows: Vec<Row> = (roster.bots.iter())
            .filter(|b| logic::finds(&query, &[&b.name, &b.job]))
            .map(|b| {
                let standing = Standing::of(b, &self.agents.list, &self.agents.pending);
                let machine = self.task_machine(&b.host);
                Row {
                    id: b.id.clone(),
                    name: b.name.clone(),
                    look: Look::decode(&b.avatar),
                    standing,
                    line: logic::line(b, standing, tasks.get(b.id.as_str()).map_or(&[], Vec::as_slice), &machine),
                    machine,
                    shared_name: shared.contains(&b.name.to_lowercase()),
                    // The chat on screen is marked read as it shows, unless the owner just marked it unread.
                    unread: b.unread && (self.bot_screens.history.held_unread(&b.id) || !(reading && shown.as_ref() == Some(&b.id))),
                    paused: b.paused,
                    muted: self.bot_muted(&b.id),
                    here: self.bot_reachable(b),
                }
            })
            .collect();
        rows.sort_by_cached_key(|r| (r.standing, r.name.to_lowercase(), r.id.clone()));
        let threads = if query.is_empty() { vec![] } else { self.found_threads(&query) };
        let frame = Frame {
            rows,
            threads,
            selected: shown,
            any: !roster.bots.is_empty(),
            listed: roster.listed,
            failed: self.bot_screens.list_failed(),
            linked: !self.bot_screens.writes.down(),
        };
        self.bot_screens.list.update(cx, |l, cx| l.set(frame, cx));
    }

    fn found_threads(&self, query: &str) -> Vec<Found> {
        let of = |b: &agents::bots::BotInfo| {
            let found = |d: &&agents::delegations::Delegation| logic::finds(query, &[&d.title]);
            let row = |d: &agents::delegations::Delegation| Found { bot: b.id.clone(), owner: b.name.clone(), task: d.task_id.clone(), title: d.title.clone() };
            self.thread_list(b).into_iter().filter(found).map(row).collect::<Vec<_>>()
        };
        self.agents.bots.bots.iter().flat_map(of).collect()
    }

    pub(super) fn on_roster_event(&mut self, _: &Entity<BotList>, ev: &BotListEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            BotListEvent::Search(true) => {
                let homes: Vec<String> = self.agents.bots.bots.iter().filter_map(|b| self.live_chat(b)).collect();
                self.delegated_ask(homes);
            }
            BotListEvent::Search(false) => {}
            BotListEvent::Select(bot) => self.open_bot(bot, window, cx),
            BotListEvent::Step(bot) => {
                self.bot_screens.manage.still = true;
                self.open_bot(bot, window, cx);
            }
            BotListEvent::OpenThread(t) => self.open_bot_thread(&t.bot, &t.task, window, cx),
            BotListEvent::New => self.open_new_bot_in(None, window, cx),
            BotListEvent::Manage(bot) => {
                self.open_bot(bot, window, cx);
                self.change_tab(super::tab::Tab::Manage, cx);
            }
            BotListEvent::MarkUnread(bot) => {
                self.bot_screens.history.hold_unread(bot);
                self.outbox.local.bot_unread(bot);
            }
            BotListEvent::Pause(bot, paused) => self.set_bot_paused(bot, *paused, cx),
            BotListEvent::Mute(bot, muted) => self.set_bot_muted(bot, *muted, cx),
            BotListEvent::Stop(bot) => _ = self.outbox.local.bot_stop(bot),
            BotListEvent::Retry => self.wait_for_bots(cx),
            BotListEvent::Delete(bot) => self.ask_delete_bot(bot, window, cx),
        }
        cx.notify();
    }
}
