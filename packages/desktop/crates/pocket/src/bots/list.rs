//! The bot list in the sidebar column while Bots is open: a search and a plus, the All and New tabs, and a 62px row
//! per bot under its project's folder.
//! Not virtualised: bots are made by hand, one at a time, so the list stays short.

pub(super) mod logic;

use super::inspector::View;
use super::status;
use crate::desktop::Desktop;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use logic::{Badge, Folder, Row, Tab};
use std::collections::HashSet;
use theme::*;

/// The row's menu, open where it was right-clicked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowMenu {
    pub bot: String,
    pub at: Point<Pixels>,
}

/// The plain data `Desktop` hands the list each frame.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Frame {
    pub rows: Vec<Row>,
    pub selected: Option<String>,
    /// The bot whose row menu is open.
    pub menu: Option<String>,
    pub listed: bool,
    pub washed: bool,
}

pub(crate) enum BotListEvent {
    Select(String),
    New,
    Menu(RowMenu),
}

pub(crate) struct BotList {
    frame: Frame,
    search: Entity<InputState>,
    tab: Tab,
    collapsed: HashSet<String>,
    _subscription: Subscription,
}

impl EventEmitter<BotListEvent> for BotList {}

impl BotList {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let subscription = cx.subscribe(&search, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        });
        Self { frame: Frame::default(), search, tab: Tab::default(), collapsed: HashSet::new(), _subscription: subscription }
    }

    pub(crate) fn set(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if self.frame != frame {
            self.frame = frame;
            crate::region::notify_after_draw(cx);
        }
    }

    /// Sets what the list shows: the tab, the search, and the folders shut by name.
    pub(crate) fn capture_view(&mut self, unread: bool, query: &str, folded: &[&str], window: &mut Window, cx: &mut Context<Self>) {
        self.tab = if unread { Tab::New } else { Tab::All };
        self.search.update(cx, |s, cx| s.set_value(query, window, cx));
        self.collapsed =
            self.frame.rows.iter().map(|r| logic::folder_key(&r.project)).filter(|k| folded.contains(&logic::folder_name(k))).map(str::to_string).collect();
        cx.notify();
    }

    fn toggle_folder(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.collapsed.remove(key) {
            self.collapsed.insert(key.to_string());
        }
        cx.notify();
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let plus = ui::round_primary_button("bot-list-new", "plus", 32.)
            .tooltip(|window, cx| Tooltip::new("Create bot  ⌥⌘B").build(window, cx))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BotListEvent::New)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .pt(px(8.))
            .pb(px(10.))
            .child(div().flex_1().min_w_0().child(ui::search_pill(&self.search)))
            .child(plus)
    }

    fn tabs(&self, cx: &mut Context<Self>) -> Div {
        let unread = logic::unread_count(&self.frame.rows);
        let tab = |id: &'static str, label: &str, this: Tab, count: Option<usize>, cx: &mut Context<Self>| {
            ui::underline_tab(id, label, self.tab == this, count).on_click(cx.listener(move |list, _: &ClickEvent, _, cx| {
                list.tab = this;
                cx.notify();
            }))
        };
        let tabs = [tab("bot-tab-all", "All", Tab::All, None, cx), tab("bot-tab-unread", "New", Tab::New, Some(unread).filter(|n| *n > 0), cx)];
        div().mx(px(4.)).mb(px(4.)).child(ui::underline_tabs(tabs))
    }

    fn folder_header(&self, folder: &Folder, cx: &mut Context<Self>) -> Stateful<Div> {
        let key = folder.key.clone();
        let hint = (!folder.open && folder.unread > 0).then(|| ui::count_chip(folder.unread, false));
        div()
            .id(SharedString::from(format!("bot-folder-{}", folder.key)))
            .group("bot-folder")
            .w_full()
            .h(px(32.))
            .px(px(7.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .rounded(px(8.))
            .cursor_pointer()
            .text_color(TEXT_2)
            .hover(|s| s.bg(FILL_1).text_color(TEXT))
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).child(folder.name.clone()))
            .children(hint)
            .child(icon(if folder.open { "folder-open" } else { "folder" }, 16., TEXT_3))
            .on_click(cx.listener(move |list, _: &ClickEvent, _, cx| list.toggle_folder(&key, cx)))
    }

    fn row(&self, r: &Row, cx: &mut Context<Self>) -> Stateful<Div> {
        let selected = self.frame.selected.as_deref() == Some(r.id.as_str());
        let menu = self.frame.menu.as_deref() == Some(r.id.as_str());
        let (id, menu_id) = (r.id.clone(), r.id.clone());
        let face = div()
            .relative()
            .size(px(46.))
            .flex_none()
            .child(ui::bot_face(r.face, 46., r.light, r.paused))
            .children(r.badge.map(|b| badge(b).absolute().right(px(-4.)).bottom(px(-2.))));
        let heading = div()
            .flex()
            .items_center()
            .gap(px(5.))
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(px(150.))
                    .truncate()
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(TEXT)
                    .child(r.name.clone()),
            )
            .children((!r.role.is_empty()).then(|| ui::role_chip(r.role.clone())))
            .child(div().flex_1())
            .child(div().flex_none().pl(px(3.)).whitespace_nowrap().text_size(px(13.)).line_height(px(16.)).text_color(TEXT_3).child(r.time.clone()));
        let preview = div().truncate().text_size(px(14.)).line_height(px(18.)).text_color(TEXT_3).child(r.preview.clone());
        div()
            .id(SharedString::from(format!("bot-row-{}", r.id)))
            .w_full()
            .h(px(62.))
            .p(px(8.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(selected, |d| d.bg(FILL_3))
            .when(!selected && menu, |d| d.bg(FILL_2))
            .when(!selected && !menu, |d| d.hover(|s| s.bg(FILL_1)))
            .child(face)
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(heading).child(preview))
            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(BotListEvent::Select(id.clone()))))
            // The menu's own press-out has already shut it by now; a second right-click on its row only closes.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |_, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if !menu {
                        cx.emit(BotListEvent::Menu(RowMenu { bot: menu_id.clone(), at: e.position }));
                    }
                }),
            )
    }

    fn body(&self, cx: &mut Context<Self>) -> Div {
        let f = &self.frame;
        if !f.listed {
            return div().flex().flex_col().children((0..4).map(|_| skeleton()));
        }
        let query = self.search.read(cx).value().to_string();
        let folders = logic::folders(&f.rows, self.tab, &query, &self.collapsed);
        if folders.is_empty() {
            let text = match (f.rows.is_empty(), self.tab, query.trim().is_empty()) {
                (true, ..) => "No bots yet.",
                (_, Tab::New, true) => "Nothing new.",
                _ => "No bot matches.",
            };
            return div().px(px(10.)).pt(px(24.)).text_center().text_size(px(14.)).line_height(px(20.)).text_color(TEXT_3).child(text);
        }
        let groups: Vec<Div> = folders
            .iter()
            .map(|folder| {
                let rows = folder.open.then(|| folder.rows.iter().map(|&i| self.row(&f.rows[i], cx)).collect::<Vec<_>>());
                div().flex().flex_col().gap(px(4.)).children(folder.headed().then(|| self.folder_header(folder, cx))).children(rows.into_iter().flatten())
            })
            .collect();
        div().flex().flex_col().gap(px(6.)).children(groups)
    }
}

fn badge(kind: Badge) -> Div {
    let disc = |fill: Token| div().size(px(16.)).flex().items_center().justify_center().rounded_full().bg(fill).shadow(vec![ui::ring(CUTOUT, 2.)]);
    match kind {
        Badge::Waiting => disc(WAITING_DOT).child(icon("bell", 10., ON_WAITING)),
        Badge::Failed => disc(FAILED).child(icon("x", 10., WHITE)),
        Badge::Working => disc(WORKING),
        Badge::Unread => div().size(px(10.)).m(px(3.)).rounded_full().bg(ACCENT_FILL).shadow(vec![ui::ring(CUTOUT, 2.)]),
    }
}

pub(super) fn skeleton_bar(w: f32, h: f32) -> Div {
    div().h(px(h)).w(relative(w)).rounded(px(6.)).bg(FILL_3)
}

fn skeleton() -> Div {
    let bar = skeleton_bar;
    div()
        .h(px(62.))
        .p(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().size(px(46.)).rounded(px(16.)).bg(FILL_3))
        .child(div().flex_1().flex().flex_col().gap(px(9.)).child(bar(0.58, 12.)).child(bar(0.8, 10.)))
}

impl Render for BotList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = self.body(cx);
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .when(!self.frame.washed, |d| d.bg(nav_fill()))
            .child(self.header(cx))
            .child(self.tabs(cx))
            .child(div().id("bot-list-scroll").flex_1().min_h_0().overflow_y_scroll().px(px(4.)).pt(px(4.)).pb(px(10.)).child(body))
            .child(div().absolute().top_0().bottom_0().right_0().w(px(0.5)).bg(SEPARATOR))
    }
}

impl Desktop {
    pub(crate) fn sync_bot_list(&self, cx: &mut Context<Self>) {
        let roster = &self.agents.bots;
        let now = crate::util::now_ms() / 60_000 * 60_000;
        let rows = roster.bots.iter().map(|b| logic::row(b, &self.agents.list, &self.agents.pending, now, &chrono::Local)).collect();
        let frame = Frame {
            rows,
            selected: self.shown_bot().map(|b| b.id),
            menu: self.bot_screens.menu.as_ref().map(|m| m.bot.clone()),
            listed: roster.listed,
            washed: self.wash().is_some(),
        };
        self.bot_screens.list.update(cx, |l, cx| l.set(frame, cx));
    }

    pub(super) fn on_bot_list_event(&mut self, _: &Entity<BotList>, ev: &BotListEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            BotListEvent::Select(bot) => self.open_bot(bot, window, cx),
            BotListEvent::New => self.open_create_bot(None, window, cx),
            BotListEvent::Menu(menu) => self.show_bot_menu(&menu.bot, menu.at, cx),
        }
    }

    pub(crate) fn show_bot_menu(&mut self, bot: &str, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.bot_screens.menu = Some(RowMenu { bot: bot.to_string(), at });
        cx.notify();
    }

    /// A home chat shown on the page counts as seen once it finishes, as a session does in Activity.
    pub(crate) fn see_shown_bot(&mut self) {
        let Some(bot) = self.shown_bot().filter(|_| !self.bot_screens.create) else { return };
        if let Some(chat) = logic::seen_target(status::home_chat(&bot, &self.agents.list)).map(String::from) {
            self.outbox.seen(&[chat]);
        }
    }

    /// Tells pocketd the owner has seen what the bot's home chat finished.
    pub(crate) fn mark_bot_read(&mut self, bot: &str, cx: &mut Context<Self>) {
        self.bot_screens.menu = None;
        let list = &self.agents.list;
        if let Some(chat) = self.agents.bots.bot(bot).and_then(|b| logic::seen_target(status::home_chat(b, list))) {
            self.outbox.seen(&[chat.to_string()]);
        }
        cx.notify();
    }

    /// The menu a right-click on a row opened, over the page where it was pressed.
    pub(super) fn bot_row_menu(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let RowMenu { bot, at } = self.bot_screens.menu.clone()?;
        let info = self.agents.bots.bot(&bot)?.clone();
        let unread = logic::seen_target(status::home_chat(&info, &self.agents.list)).is_some();
        let id = bot.clone();
        let read = ui::menu_row("bot-menu-read", "check", "Mark as seen", None);
        let read = if unread {
            read.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.mark_bot_read(&id, cx)))
        } else {
            read.opacity(0.4).cursor_default()
        };
        let id = bot.clone();
        let paused = info.paused;
        let pause =
            if paused { ui::menu_row("bot-menu-pause", "play", "Resume", None) } else { ui::menu_row("bot-menu-pause", "status-paused", "Pause", None) }
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_bot_paused(&id, !paused, cx)));
        let id = bot.clone();
        let settings = ui::menu_row("bot-menu-settings", "settings", "Settings", None).on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.bot_screens.menu = None;
            this.open_bot(&id, window, cx);
            this.change_inspector(|i| i.show(View::Settings), cx);
        }));
        let delete = ui::danger_row("bot-menu-delete", "trash", "Delete…").on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.bot_screens.menu = None;
            this.ask_delete_bot(&bot, window, cx);
        }));
        let menu = ui::pop(div().occlude().w(px(220.)).p(px(4.)).rounded(px(R_POPOVER)).flex().flex_col())
            .child(read)
            .child(pause)
            .child(settings)
            .child(ui::menu_divider())
            .child(delete)
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.bot_screens.menu = None;
                cx.notify();
            }));
        Some(deferred(anchored().position(at).snap_to_window_with_margin(px(8.)).child(ui::menu_in("bot-row-menu-in", menu))).with_priority(2))
    }
}
