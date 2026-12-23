//! Library: the images, links and files of the bot's chat, each leading to the message it was sent in.

pub(super) mod shelf;

use super::logic::Group;
use super::pages::Page;
use super::{ENTRY, entry, failed_line, line, record};
use crate::bot_chat::threads::View;
use crate::bots::keys::{Roving, choices};
use crate::bots::tab::Tab;
use crate::bots::tasks::small;
use crate::desktop::Desktop;
use crate::modals::focus::stop;
use agents::bots::{BotInfo, LibraryEntry, LibraryPage};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shelf::{Filter, Query, Search, Shelf};
use std::time::Duration;
use theme::*;
use ui::Variant;

const SEARCH_AFTER: Duration = Duration::from_millis(250);
/// How many rows from its end the list asks for the next page.
const NEXT_PAGE_WITHIN: usize = 4;

pub(super) struct Library {
    input: Entity<InputState>,
    search: Search,
    filter: Filter,
    oldest_first: bool,
    pub(super) shelf: Shelf,
    scroll: UniformListScrollHandle,
    keys: Roving,
    /// Why the message of the row last pressed can't be shown.
    missing: Option<String>,
}

fn glyph(kind: &str) -> &'static str {
    match kind {
        "image" => "image",
        "link" => "link",
        _ => "file",
    }
}

impl Library {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Subscription) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search this chat"));
        let sub = cx.subscribe(&input, |this: &mut Desktop, input, ev: &InputEvent, cx| {
            if !matches!(ev, InputEvent::Change) {
                return cx.notify();
            }
            let text = input.read(cx).value().to_string();
            let turn = this.bot_screens.manage.library.search.typed();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SEARCH_AFTER).await;
                this.update(cx, |d, cx| {
                    if d.bot_screens.manage.library.search.settle(turn, &text) {
                        cx.notify();
                    }
                })
            })
            .detach();
        });
        let library = Self {
            input,
            search: Search::default(),
            filter: Filter::All,
            oldest_first: false,
            shelf: Shelf::default(),
            scroll: Default::default(),
            keys: Roving::new(cx),
            missing: None,
        };
        (library, sub)
    }

    /// Starts over on everything, newest first, read afresh.
    pub(super) fn reset(&mut self, window: &mut Window, cx: &mut App) {
        self.oldest_first = false;
        self.clear(window, cx);
        self.shelf.forget();
        self.top();
    }

    fn clear(&mut self, window: &mut Window, cx: &mut App) {
        self.filter = Filter::All;
        self.input.update(cx, |s, cx| s.set_value("", window, cx));
        self.search.take("");
    }

    fn top(&mut self) {
        self.keys.go(0);
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.missing = None;
    }

    fn query(&self, bot: &str) -> Query {
        Query { bot: bot.to_string(), filter: self.filter, search: self.search.text().to_string(), oldest_first: self.oldest_first }
    }

    /// The row the arrows are on, once there is one.
    pub(super) fn row(&self) -> Option<&Roving> {
        (!self.shelf.shown().is_empty()).then_some(&self.keys)
    }
}

impl Desktop {
    pub(super) fn library_page(&mut self, bot: &BotInfo, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let query = self.bot_screens.manage.library.query(&bot.id);
        if self.bot_screens.manage.library.shelf.stale(&query) {
            let asked = self.outbox.local.bot_library(&bot.id, query.filter.wire(), &query.search, query.order(), None);
            let library = &mut self.bot_screens.manage.library;
            library.shelf.restart(query, asked);
            library.top();
        }
        let count = self.bot_screens.manage.library.shelf.shown().len();
        if count == 0 {
            self.next_library_page();
        }
        let library = &self.bot_screens.manage.library;
        let body = if count > 0 {
            self.library_rows(bot, count, window, cx)
        } else if library.shelf.failed {
            div()
        } else if !library.shelf.loaded || library.shelf.more {
            self.manage_column().child(line("Loading library…"))
        } else if library.search.text().is_empty() && library.filter == Filter::All {
            self.manage_column().child(line("No files or links yet"))
        } else {
            let clear = small("library-clear", Variant::Secondary, None, "Clear filters").on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                let library = &mut this.bot_screens.manage.library;
                library.clear(window, cx);
                library.input.update(cx, |s, cx| s.focus(window, cx));
                cx.notify();
            }));
            self.manage_column().child(line("No matches").flex().items_center().justify_between().child(clear))
        };
        let library = &self.bot_screens.manage.library;
        let failed = library.shelf.failed.then(|| {
            let retry = small("library-retry", Variant::Secondary, None, "Retry").on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.bot_screens.manage.library.shelf.retry();
                this.next_library_page();
                window.focus(&this.bot_screens.manage.pages.heading, cx);
                cx.notify();
            }));
            failed_line("Couldn’t load the library.", retry)
        });
        let missing = library.missing.clone().map(line);
        let notes = (failed.is_some() || missing.is_some()).then(|| self.manage_column().pb(px(8.)).children(missing).children(failed));
        let body = div().size_full().flex().flex_col().children(notes).child(div().relative().flex_1().min_h_0().child(body));
        let (order, bar) = (self.library_order(cx), self.library_bar(window, cx));
        self.page_frame(Page::Library, Some(order), Some(bar), body, cx)
    }

    fn library_rows(&self, bot: &BotInfo, count: usize, window: &Window, cx: &mut Context<Self>) -> Div {
        let bot = bot.clone();
        let named = window.last_input_was_keyboard();
        let rows = cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, window, cx| {
            if range.end + NEXT_PAGE_WITHIN >= count {
                this.next_library_page();
            }
            let library = &this.bot_screens.manage.library;
            // The list also draws its first row alone, to measure it.
            if range != (0..1) {
                library.keys.hold(&range, &(0..count).collect::<Vec<_>>());
            }
            let on = library.keys.focused(window).filter(|_| named);
            let shown = library.shelf.shown();
            let row = |i: usize| {
                let e = shown.get(i)?;
                let row = library.keys.row(i, this.library_row(&bot, i, e, cx));
                Some(this.in_column(row.children(full_name(&name(e)).filter(|_| on == Some(i)))))
            };
            range.filter_map(row).collect::<Vec<_>>()
        });
        let library = &self.bot_screens.manage.library;
        let list = uniform_list("bot-library", count, rows).track_scroll(&library.scroll).size_full().pb(px(12.));
        let scroll = library.scroll.clone();
        library.keys.keys(div().relative().size_full().child(list).vertical_scrollbar(&library.scroll), count, move |i| {
            scroll.scroll_to_item(i, ScrollStrategy::Nearest)
        })
    }

    fn library_order(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (label, glyph, tip) = if self.bot_screens.manage.library.oldest_first {
            ("Oldest first", "arrow-up", "Show newest first")
        } else {
            ("Newest first", "arrow-down", "Show oldest first")
        };
        ui::button("bot-library-sort", Variant::Ghost, Some(glyph), label)
            .map(stop)
            .h(px(28.))
            .px(px(10.))
            .rounded(px(14.))
            .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.bot_screens.manage.library.oldest_first ^= true;
                this.take_library_search(cx);
            }))
    }

    fn library_bar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let library = &self.bot_screens.manage.library;
        let focused = library.input.read(cx).focus_handle(cx).is_focused(window);
        let search = div()
            .id("field-library-search")
            .rounded(px(8.))
            .bg(SURFACE_SOLID)
            .shadow(vec![if focused { ui::ring(ACCENT_RING, 2.) } else { ui::ring(SEPARATOR, 1.) }])
            .flex_1()
            .min_w(px(160.))
            .h(px(32.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(icon("search", 14., TEXT_2))
            .child(div().flex_1().min_w_0().child(Input::new(&library.input).appearance(false).p_0().text_size(px(13.))))
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "down" && !ev.keystroke.modifiers.modified() {
                    let library = &this.bot_screens.manage.library;
                    if let Some(row) = library.row() {
                        row.go(0);
                        library.scroll.scroll_to_item(0, ScrollStrategy::Top);
                        row.focus(window, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }
            }));
        let desktop = cx.weak_entity();
        let pick = move |filter: &Filter, _: &mut Window, cx: &mut App| {
            _ = desktop.update(cx, |this, cx| {
                this.bot_screens.manage.library.filter = *filter;
                this.take_library_search(cx);
            });
        };
        let filter = choices("bot-library-filter", &Filter::ALL, library.filter, true, pick);
        div().flex().flex_wrap().items_center().gap(px(8.)).child(search).child(div().flex_none().child(filter))
    }

    /// Asks for what is typed now, without waiting for typing to settle.
    fn take_library_search(&mut self, cx: &mut Context<Self>) {
        let library = &mut self.bot_screens.manage.library;
        let text = library.input.read(cx).value().to_string();
        library.search.take(&text);
        cx.notify();
    }

    /// Escape in a search with something in it empties it; false when there is none to empty.
    pub(super) fn clear_library_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let library = &mut self.bot_screens.manage.library;
        let input = library.input.read(cx);
        if input.value().is_empty() || !input.focus_handle(cx).is_focused(window) {
            return false;
        }
        library.input.update(cx, |s, cx| s.set_value("", window, cx));
        self.take_library_search(cx);
        true
    }

    fn library_row(&self, bot: &BotInfo, i: usize, e: &LibraryEntry, cx: &mut Context<Self>) -> Stateful<Div> {
        let day = crate::bot_chat::logic::day(e.at, crate::util::now_ms());
        let (bot, sent_in) = (bot.id.clone(), source(e));
        let title = name(e);
        entry(record(Group::Activity, "library-", &e.id.to_string()), icon(glyph(&e.kind), 16., TEXT_2), title.clone(), day)
            .relative()
            .cursor_pointer()
            .hover(|s| s.bg(FILL_2))
            .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.bot_screens.manage.library.keys.go(i);
                this.show_source(&bot, sent_in.clone(), cx);
            }))
    }

    /// Shows the message `sent_in` in the bot's chat, unless it is known to be gone.
    fn show_source(&mut self, bot: &str, sent_in: (String, String), cx: &mut Context<Self>) {
        let Some(bot) = self.agents.bots.bot(bot).cloned() else { return };
        self.bot_screens.manage.library.missing = None;
        if !can_show(self.message_held(&bot, &sent_in), self.bot_reachable(&bot), !bot.terminal_id.is_empty()) {
            self.bot_screens.manage.library.missing = Some(self.missing_message(&bot));
            return cx.notify();
        }
        self.show_threads(View::Home, cx);
        self.change_tab(Tab::Chat, cx);
        self.came_from_page(&bot.id);
        self.bot_screens.chat.sought(&bot.id, sent_in);
    }

    /// Whether the chat holds the item; none while more of it may come.
    fn message_held(&self, bot: &BotInfo, (agent, item): &(String, String)) -> Option<bool> {
        let history = self.agents.bots.history.get(&bot.id);
        let earlier = history.is_some_and(|h| h.chats.iter().any(|c| c.agent_id == *agent && c.items.iter().any(|i| i.id == *item)));
        let live = self.agents.timelines.get(agent).is_some_and(|items| items.iter().any(|i| i.id == *item));
        if earlier || live {
            return Some(true);
        }
        history.filter(|h| !h.has_older).map(|_| false)
    }

    fn missing_message(&self, bot: &BotInfo) -> String {
        if self.bot_reachable(bot) {
            "The original message is no longer available".into()
        } else {
            format!("{} is offline. Reconnect to see this message.", self.task_machine(&bot.host))
        }
    }

    /// A message asked for in the chat never came: the page that asked says why, or a toast does.
    pub(crate) fn message_missing(&mut self, bot: &BotInfo, window: &mut Window, cx: &mut Context<Self>) {
        let why = self.missing_message(bot);
        if self.source_page().is_some() {
            self.back_to_page(window, cx);
            self.bot_screens.manage.library.missing = Some(why);
        } else {
            self.fail(why, cx);
        }
    }

    fn next_library_page(&mut self) {
        let shelf = &self.bot_screens.manage.library.shelf;
        let Some(after) = shelf.next_after() else { return };
        let q = &shelf.query;
        let asked = self.outbox.local.bot_library(&q.bot, q.filter.wire(), &q.search, q.order(), Some(after));
        self.bot_screens.manage.library.shelf.asking(asked);
    }

    pub(crate) fn library_page_came(&mut self, page: &LibraryPage, cx: &mut Context<Self>) {
        if self.bot_screens.manage.library.shelf.apply(page) {
            cx.notify();
        }
    }
}

/// The message `e` was sent in: where every row leads, a link and an expired file too.
fn source(e: &LibraryEntry) -> (String, String) {
    (e.agent_id.clone(), e.item_id.clone())
}

/// Whether the chat can show a message it holds, or none while more may come. An offline computer sends no more, and a chat that isn't open there draws nothing.
fn can_show(held: Option<bool>, reachable: bool, open: bool) -> bool {
    if reachable { held != Some(false) } else { open && held == Some(true) }
}

fn name(e: &LibraryEntry) -> String {
    if e.title.trim().is_empty() { e.url.clone() } else { e.title.clone() }
}

/// All of a name too long for its row, for whoever is on it by key.
fn full_name(name: &str) -> Option<Deferred> {
    (name.chars().count() > 32).then(|| {
        deferred(
            div()
                .absolute()
                .top(px(ENTRY - 4.))
                .left(px(34.))
                .max_w(px(420.))
                .px(px(8.))
                .py(px(4.))
                .rounded(px(8.))
                .bg(POPOVER)
                .shadow(vec![ui::ring(SEPARATOR, 1.), ui::shadow(SHADOW, 6., 20.)])
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(TEXT)
                .child(name.to_string()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{can_show, source};
    use agents::bots::LibraryEntry;

    #[test]
    fn an_image_a_link_and_an_expired_file_each_lead_to_the_message_they_were_sent_in() {
        let sent = |kind: &str, url: &str, file: &str| LibraryEntry {
            kind: kind.into(),
            url: url.into(),
            file_id: file.into(),
            agent_id: "home".into(),
            item_id: "a5".into(),
            ..Default::default()
        };
        for e in [sent("image", "", "f1"), sent("link", "https://acme.example/pull/1", ""), sent("file", "", "")] {
            assert_eq!(source(&e), ("home".into(), "a5".into()), "{}", e.kind);
        }
    }

    #[test]
    fn an_offline_bots_message_is_shown_only_when_its_open_chat_already_holds_it() {
        assert!(can_show(None, true, true));
        assert!(!can_show(Some(false), true, true));
        assert!(can_show(Some(true), false, true));
        assert!(!can_show(None, false, true));
        assert!(!can_show(Some(true), false, false));
    }
}
