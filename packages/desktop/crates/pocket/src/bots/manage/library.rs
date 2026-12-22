//! Library in Activity: the images, links and files of the bot's chat, each leading to the message it was sent in.

pub(super) mod shelf;

use super::logic::Group;
use super::{ENTRY, Scroller, entry, failed_line, line, part, record};
use crate::bots::history::unread_item;
use crate::bots::keys::choices;
use crate::bots::tasks::small;
use crate::desktop::Desktop;
use crate::modals::focus::stop;
use agents::bots::{BotInfo, LibraryEntry, LibraryPage};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use shelf::{Filter, Query, Shelf};
use std::time::Duration;
use theme::*;
use ui::Variant;

const SEARCH_AFTER: Duration = Duration::from_millis(250);
/// How many rows from its end the list asks for the next page.
const NEXT_PAGE_WITHIN: usize = 4;

pub(super) struct Library {
    search: Entity<InputState>,
    /// The search when typing last settled, which is what pocketd is asked for.
    searched: String,
    typed: u64,
    filter: Filter,
    oldest_first: bool,
    pub(super) shelf: Shelf,
    scroller: Scroller,
}

fn glyph(kind: &str) -> &'static str {
    match kind {
        "image" => "image",
        "link" => "link",
        _ => "file",
    }
}

/// The message `e` was sent in, as the bot's chat names it: where every row leads, a link and an expired file too.
fn source(e: &LibraryEntry, live: Option<&str>) -> String {
    unread_item(live, &e.agent_id, &e.item_id)
}

impl Library {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Subscription) {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search this chat"));
        let sub = cx.subscribe(&search, |this: &mut Desktop, search, ev: &InputEvent, cx| {
            if !matches!(ev, InputEvent::Change) {
                return;
            }
            let text = search.read(cx).value().trim().to_string();
            let library = &mut this.bot_screens.manage.library;
            library.typed += 1;
            let typed = library.typed;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SEARCH_AFTER).await;
                this.update(cx, |d, cx| {
                    let library = &mut d.bot_screens.manage.library;
                    if library.typed == typed {
                        library.searched = text;
                        cx.notify();
                    }
                })
            })
            .detach();
        });
        let library =
            Self { search, searched: String::new(), typed: 0, filter: Filter::All, oldest_first: false, shelf: Shelf::default(), scroller: Scroller::new(cx) };
        (library, sub)
    }

    pub(super) fn reset(&mut self, window: &mut Window, cx: &mut App) {
        self.typed += 1;
        self.searched.clear();
        (self.filter, self.oldest_first) = (Filter::All, false);
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
    }

    fn query(&self, bot: &str) -> Query {
        Query { bot: bot.to_string(), filter: self.filter, search: self.searched.clone(), oldest_first: self.oldest_first }
    }
}

impl Desktop {
    pub(super) fn manage_library(&mut self, bot: &BotInfo, cx: &mut Context<Self>) -> Div {
        let query = self.bot_screens.manage.library.query(&bot.id);
        if self.bot_screens.manage.library.shelf.stale(&query) {
            let asked = self.outbox.local.bot_library(&bot.id, query.filter.wire(), &query.search, query.order(), None);
            self.bot_screens.manage.library.shelf.restart(query, asked);
        }
        let count = self.bot_screens.manage.library.shelf.shown().len();
        if count == 0 {
            self.next_library_page();
        }
        let library = &self.bot_screens.manage.library;
        let body = if count > 0 {
            let live = self.live_chat(bot);
            let rows = cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                if range.end + NEXT_PAGE_WITHIN >= count {
                    this.next_library_page();
                }
                let library = &this.bot_screens.manage.library;
                let shown = library.shelf.shown();
                range.filter_map(|i| shown.get(i).map(|e| library.scroller.keys.row(i, Self::library_row(e, live.clone(), cx)))).collect::<Vec<_>>()
            });
            library.scroller.view("bot-library", count, ENTRY, &self.bot_screens.manage.wheel, rows)
        } else if !library.shelf.loaded || library.shelf.more {
            line("Loading library…")
        } else if library.shelf.failed {
            div()
        } else if library.searched.is_empty() && library.filter == Filter::All {
            line("No files or links yet")
        } else {
            line("No matches")
        };
        let failed = library.shelf.failed.then(|| {
            let retry = small("library-retry", Variant::Secondary, None, "Retry").on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.bot_screens.manage.library.shelf.forget();
                cx.notify();
            }));
            failed_line("Couldn’t load the library.", retry)
        });
        div().child(part("Library")).child(self.library_bar(cx)).child(body).children(failed)
    }

    fn library_bar(&self, cx: &mut Context<Self>) -> Div {
        let library = &self.bot_screens.manage.library;
        let search = ui::field_box()
            .id("field-library-search")
            .flex_1()
            .min_w(px(160.))
            .h(px(32.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(icon("search", 14., TEXT_2))
            .child(div().flex_1().min_w_0().child(Input::new(&library.search).appearance(false).p_0().text_size(px(13.))));
        let desktop = cx.weak_entity();
        let pick = move |filter: &Filter, _: &mut Window, cx: &mut App| {
            _ = desktop.update(cx, |this, cx| {
                this.bot_screens.manage.library.filter = *filter;
                cx.notify();
            });
        };
        let oldest = library.oldest_first;
        let tip = if oldest { "Oldest first" } else { "Newest first" };
        let sort = stop(ui::icon_button_sized("bot-library-sort", if oldest { "arrow-up" } else { "arrow-down" }, 28., TEXT_2))
            .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                let library = &mut this.bot_screens.manage.library;
                library.oldest_first = !library.oldest_first;
                cx.notify();
            }));
        let filter = choices("bot-library-filter", &Filter::ALL, library.filter, true, pick);
        div()
            .px(px(10.))
            .pb(px(6.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(search)
            .child(div().flex().flex_none().items_center().gap(px(4.)).child(filter).child(sort))
    }

    fn library_row(e: &LibraryEntry, live: Option<String>, cx: &mut Context<Self>) -> Stateful<Div> {
        let title = if e.title.trim().is_empty() { e.url.clone() } else { e.title.clone() };
        let day = crate::bot_chat::logic::day(e.at, crate::util::now_ms());
        let source = source(e, live.as_deref());
        entry(record(Group::Activity, "library-", &e.id.to_string()), icon(glyph(&e.kind), 16., TEXT_2), title, day)
            .cursor_pointer()
            .hover(|s| s.bg(FILL_2))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.locate_message(source.clone(), cx)))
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

#[cfg(test)]
mod tests {
    use super::source;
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
            assert_eq!(source(&e, Some("home")), "a5", "{}", e.kind);
            assert_eq!(source(&e, Some("newer")), "home:a5", "{} in an earlier chat", e.kind);
        }
    }
}
