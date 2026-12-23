//! The pages Activity leads to, each in Manage's place, and the way back: to Activity from a page, and to the page from
//! what one of its rows opened in the chat.

use super::{STACKED, WIDTH};
use crate::bot_chat::threads::View;
use crate::bots::tab::Tab;
use crate::desktop::Desktop;
use crate::modals::focus::stop;
use crate::sidebar::rail::tipped;
use agents::bots::BotInfo;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Threads,
    Library,
}

impl Page {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Page::Threads => "Threads",
            Page::Library => "Library",
        }
    }
}

/// The page open in Manage, and what one of its rows opened in the chat of which bot.
#[derive(Default)]
pub(crate) struct Route {
    open: Option<Page>,
    shown: Option<(String, View)>,
}

impl Route {
    pub(crate) fn page(&self) -> Option<Page> {
        self.open
    }

    /// The owner went elsewhere, so what is in the chat no longer came from the page.
    pub(crate) fn went(&mut self) {
        self.shown = None;
    }

    /// The page `view` of `bot`'s chat was opened from.
    fn source(&self, bot: &str, view: &View) -> Option<Page> {
        self.open.filter(|_| self.shown.as_ref().is_some_and(|(b, v)| b == bot && v == view))
    }
}

pub(crate) struct Pages {
    pub(crate) route: Route,
    pub(super) heading: FocusHandle,
    /// The rows of Activity that open Threads and Library.
    openers: [FocusHandle; 2],
    /// The row to have in view once Activity is drawn again.
    pub(super) back_at: Option<Page>,
}

impl Pages {
    pub(super) fn new(cx: &mut App) -> Self {
        Self { route: Route::default(), heading: cx.focus_handle(), openers: [(); 2].map(|_| cx.focus_handle().tab_stop(true)), back_at: None }
    }

    pub(super) fn opener(&self, page: Page) -> &FocusHandle {
        &self.openers[page as usize]
    }
}

impl Desktop {
    /// The column Manage and its pages are read in.
    pub(super) fn manage_column(&self) -> Div {
        div().w_full().max_w(px(WIDTH)).mx_auto().flex_none().px(px(if self.home_width() < STACKED { 14. } else { 32. }))
    }

    /// A row of a list that fills the page, in that column; the list lays a row out at its left edge.
    pub(super) fn in_column(&self, row: impl IntoElement) -> Div {
        div().w_full().child(self.manage_column().child(row))
    }

    pub(super) fn open_page(&mut self, page: Page, by_key: bool, window: &mut Window, cx: &mut Context<Self>) {
        let m = &mut self.bot_screens.manage;
        m.pages.route = Route { open: Some(page), shown: None };
        m.still = by_key;
        match page {
            Page::Library => m.library.reset(window, cx),
            Page::Threads => m.threads.top(),
        }
        window.focus(&m.pages.heading, cx);
        cx.notify();
    }

    /// Goes back to Activity with the focus on the row that opened the page, or on Library once there are no Threads.
    pub(super) fn leave_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = self.bot_screens.manage.pages.route.open.take() else { return };
        let gone = page == Page::Threads && !self.shown_bot().is_some_and(|b| self.threads_offered(&b));
        let page = if gone { Page::Library } else { page };
        let m = &mut self.bot_screens.manage;
        m.still = window.last_input_was_keyboard();
        m.pages.back_at = Some(page);
        window.focus(m.pages.opener(page), cx);
        cx.notify();
    }

    /// Remembers that what the chat now shows came from the open page, whose Back then leads there again.
    pub(crate) fn came_from_page(&mut self, bot: &str) {
        self.bot_screens.manage.pages.route.shown = Some((bot.to_string(), self.bot_screens.threads.view.clone()));
    }

    /// The page the chat on screen was opened from.
    pub(crate) fn source_page(&self) -> Option<Page> {
        let bot = self.shown_bot().filter(|_| self.bot_screens.tab == Tab::Chat)?;
        self.bot_screens.manage.pages.route.source(&bot.id, &self.bot_screens.threads.view)
    }

    /// Goes back to the page as it was left, on the row that was pressed.
    pub(crate) fn back_to_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = self.source_page() else { return };
        self.change_tab(Tab::Manage, cx);
        let m = &self.bot_screens.manage;
        let row = match page {
            Page::Library => m.library.row(),
            Page::Threads => (!m.threads.items().is_empty()).then_some(&m.threads.keys),
        };
        match row {
            Some(row) => row.focus(window, cx),
            None => window.focus(&m.pages.heading, cx),
        }
    }

    /// The header's way back on a narrow page: what it leads to, and going there.
    pub(crate) fn narrow_back(&self) -> &'static str {
        let on_page = self.bot_screens.tab == Tab::Manage && self.bot_screens.manage.pages.route.page().is_some();
        if on_page { "Activity" } else { self.source_page().map_or("Bots", Page::name) }
    }

    pub(crate) fn go_narrow_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.source_page().is_some() {
            self.back_to_page(window, cx);
        } else if self.bot_screens.tab == Tab::Manage && self.bot_screens.manage.pages.route.page().is_some() {
            self.leave_page(window, cx);
        } else {
            self.show_bots_column(cx);
        }
    }

    /// The arrow over a message shown from Library. A narrow page has it in its one way back.
    pub(crate) fn back_to_library(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        (self.source_page() == Some(Page::Library) && !self.bots_narrow()).then(|| {
            tipped(stop(ui::icon_button_sized("back-to-library", "arrow-left", 28., TEXT)), "Back to Library")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.back_to_page(window, cx)))
        })
    }

    /// `page` in Manage's place: its heading with `action` at the end, `bar` under it, and `body`, which scrolls.
    pub(super) fn page_frame(&self, page: Page, action: Option<Stateful<Div>>, bar: Option<Div>, body: impl IntoElement, cx: &mut Context<Self>) -> Div {
        let back = (!self.bots_narrow()).then(|| {
            tipped(stop(ui::icon_button_sized("page-back", "arrow-left", 28., TEXT)), "Back to Activity")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.leave_page(window, cx)))
        });
        let title = div()
            .id("page-heading")
            .track_focus(&self.bot_screens.manage.pages.heading)
            .flex_1()
            .min_w_0()
            .text_size(px(15.))
            .line_height(px(21.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(TEXT)
            .child(page.name());
        let head = self.manage_column().h(px(48.)).flex().items_center().gap(px(8.)).children(back).child(title).children(action);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .when_some(bar, |d, bar| d.child(self.manage_column().pb(px(8.)).child(bar)))
            .child(div().id(SharedString::from(format!("page-{}", page.name()))).relative().flex_1().min_h_0().child(body))
    }

    /// Whether `bot` has threads to read: any where its work isn't kept as tasks, else only what no task shows.
    pub(super) fn threads_offered(&self, bot: &BotInfo) -> bool {
        !self.has_tasks(bot) || !self.threads_without_task(bot).is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{Page, Route};
    use crate::bot_chat::threads::View;

    #[test]
    fn what_a_page_opened_leads_back_to_it_until_the_owner_goes_elsewhere() {
        let thread = |task: &str| View::Thread { task: task.into() };
        let mut route = Route { open: Some(Page::Threads), shown: Some(("mira".into(), thread("t1"))) };
        assert_eq!(route.source("mira", &thread("t1")), Some(Page::Threads));
        assert_eq!(route.source("mira", &thread("t2")), None, "another conversation");
        assert_eq!(route.source("mira", &View::Home), None);
        assert_eq!(route.source("pip", &thread("t1")), None, "another bot");
        route.went();
        assert_eq!(route.source("mira", &thread("t1")), None);
        assert_eq!(route.page(), Some(Page::Threads), "Manage still opens on it");
    }
}
