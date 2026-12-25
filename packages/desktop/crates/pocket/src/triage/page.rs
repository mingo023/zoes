use super::logic::{self, strip, tabs_fit};
use super::{Menu, Triage, TriageEvent};
use crate::desktop::chrome::{drag_area, popup_closing, with_caption};
use git::triage::View;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

impl Render for Triage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = div().size_full().min_w_0().flex();
        match logic::list_width(self.side.window, self.side.page) {
            Some(width) => page
                .child(self.list_pane(width, false, cx).flex_none().w(px(width)).border_r_1().border_color(SEPARATOR))
                .child(self.detail_pane(true, window, cx).flex_1()),
            None if self.reading => page.child(self.detail_pane(false, window, cx).flex_1()),
            None => page.child(self.list_pane(self.side.page, true, cx).flex_1()),
        }
    }
}

impl Triage {
    /// `alone` on a page with no room for the PR beside it.
    fn list_pane(&self, width: f32, alone: bool, cx: &mut Context<Self>) -> Div {
        let body = if self.list.rows.is_empty() { self.nothing(cx).into_any_element() } else { self.rows_view(cx).into_any_element() };
        let bar = self.header(width, cx);
        div()
            .h_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(if alone { with_caption(bar) } else { bar })
            .child(self.tools(cx))
            .children(self.conditions(cx))
            .child(body)
    }

    pub(super) fn sidebar_toggle(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        self.side
            .sidebar_hidden
            .then(|| ui::icon_button("triage-sidebar", "sidebar-expand").on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(TriageEvent::ToggleSidebar))))
    }

    fn header(&self, width: f32, cx: &mut Context<Self>) -> Div {
        const BUTTONS: f32 = 72.;
        const SIDEBAR_BUTTON: f32 = 36.;
        let (shown, counts) = tabs_fit(width - self.side.pad - BUTTONS - if self.side.sidebar_hidden { SIDEBAR_BUTTON } else { 0. });
        let at = View::ALL.iter().position(|v| *v == self.list.view).unwrap_or_default();
        let tabs: Vec<_> = strip(at, shown).into_iter().map(|i| self.view_tab(i, View::ALL[i], counts, cx)).collect();
        let open = self.menu == Some(Menu::Views);
        let more = ui::popover_trigger(
            ui::icon_button("triage-views", "more").when(open, |d| d.bg(FILL_3)).tooltip(|window, cx| Tooltip::new("More lists").build(window, cx)),
            open,
            cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(TriageEvent::OpenMenu(Menu::Views))),
        );
        let accounts_open = self.menu == Some(Menu::Accounts);
        let accounts = ui::popover_trigger(
            ui::icon_button("triage-accounts", "github")
                .when(accounts_open, |d| d.bg(FILL_3))
                .when(self.accounts_need_a_look(), |d| d.relative().child(ui::dot(6., WAITING).absolute().top(px(3.)).right(px(3.))))
                .tooltip(|window, cx| Tooltip::new("GitHub accounts").build(window, cx)),
            accounts_open,
            cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(TriageEvent::OpenMenu(Menu::Accounts))),
        );
        drag_area(div())
            .h(px(44.))
            .flex_none()
            .pl(px(self.side.pad))
            .pr(px(10.))
            .flex()
            .items_center()
            .gap(px(4.))
            .children(self.sidebar_toggle(cx))
            .child(div().min_w_0().flex().items_center().gap(px(2.)).children(tabs))
            .child(div().relative().flex_none().child(more).when(open, |d| d.child(self.views_menu(cx))))
            .child(div().ml_auto().relative().flex_none().child(accounts).when(accounts_open, |d| d.child(self.accounts_menu(cx))))
    }

    fn view_tab(&self, i: usize, view: View, count: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let on = self.list.view == view && !self.list.filtered();
        div()
            .id(("triage-view", i))
            .h(px(28.))
            .px(px(9.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .rounded(px(8.))
            .cursor_pointer()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { TEXT } else { TEXT_3 })
            .when(on, |d| d.bg(FILL_3))
            .when(!on, |d| d.hover(|s| s.bg(FILL_1).text_color(TEXT_BODY)))
            .child(view.name())
            .when(count && self.loaded.is_some(), |d| {
                d.child(div().text_size(px(12.)).font_weight(FontWeight::NORMAL).text_color(TEXT_3).child(self.list.counts[i].to_string()))
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.show_view(view, window, cx)))
    }

    fn views_menu(&self, cx: &mut Context<Self>) -> Div {
        let rows = View::ALL.into_iter().enumerate().map(|(i, view)| {
            ui::menu_pick_text(("triage-view-row", i), view.name(), self.list.view == view)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.show_view(view, window, cx)))
        });
        let rows: Vec<_> = rows.collect();
        ui::dropdown(34., ui::menu_in("triage-views-in", self.popup("triage-views-menu", 200., cx).children(rows)))
    }

    pub(super) fn popup(&self, id: &'static str, width: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        popup_closing(id, width, cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(TriageEvent::CloseMenus)))
    }

    fn tools(&self, cx: &mut Context<Self>) -> Div {
        let typed = !self.list.query.trim().is_empty();
        let clear = typed.then(|| {
            ui::icon_button_sized("triage-search-clear", "x", 22., TEXT_3)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.clear_search(window, cx)))
        });
        let ask = self.side.asks.as_ref().filter(|_| typed).map(|asker| self.ask_button("triage-ask-filters", format!("Ask {}", asker.name), cx));
        let search = div()
            .flex_1()
            .min_w_0()
            .h(px(30.))
            .pl(px(9.))
            .pr(px(4.))
            .flex()
            .items_center()
            .gap(px(7.))
            .rounded(px(8.))
            .bg(FILL_2)
            .child(icon("search", 14., TEXT_3))
            .child(div().flex_1().min_w_0().text_size(px(13.)).child(Input::new(&self.search).appearance(false).p_0()))
            .children(clear)
            .children(ask)
            .when(!typed, |d| d.child(ui::kbd("/")));
        let open = matches!(self.menu, Some(Menu::Filter(_)));
        let filter = ui::popover_trigger(
            ui::icon_button("triage-filter", "filter").when(open, |d| d.bg(FILL_3)).tooltip(|window, cx| Tooltip::new("Filter").build(window, cx)),
            open,
            cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(TriageEvent::OpenMenu(Menu::Filter(None)))),
        );
        let reload = if self.loading.is_some() {
            div().size(px(28.)).flex().flex_none().items_center().justify_center().child(spinner("triage-reloading", 14., TEXT_2)).into_any_element()
        } else {
            ui::icon_button("triage-reload", "reload")
                .tooltip(|window, cx| Tooltip::new("Reload").build(window, cx))
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(TriageEvent::Reload)))
                .into_any_element()
        };
        div()
            .flex_none()
            .mx(px(10.))
            .mt(px(2.))
            .mb(px(8.))
            .flex()
            .items_center()
            .gap(px(4.))
            .child(search)
            .child(div().relative().flex_none().child(filter).when(open, |d| d.child(self.filter_menu(cx))))
            .child(reload)
    }

    fn ask_button(&self, id: &'static str, label: String, cx: &mut Context<Self>) -> Stateful<Div> {
        let waiting = self.asking.is_some();
        div()
            .id(id)
            .h(px(22.))
            .px(px(7.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(5.))
            .rounded(px(6.))
            .bg(FILL_2)
            .text_size(px(12.))
            .text_color(TEXT_2)
            .map(|d| if waiting { d.child(spinner("triage-asking", 12., TEXT_3)) } else { d.child(icon("sparkle", 12., TEXT_3)) })
            .child(label)
            .when(!waiting, |d| {
                d.cursor_pointer().hover(|s| s.bg(FILL_3)).on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.ask_filters(window, cx)))
            })
    }

    fn rows_view(&self, cx: &mut Context<Self>) -> Div {
        let rows = list(self.rows.clone(), cx.processor(|this, ix, _, cx| this.row(ix, cx))).size_full();
        div().relative().flex_1().min_h_0().child(rows).vertical_scrollbar(&self.rows)
    }

    fn nothing(&self, cx: &mut Context<Self>) -> Div {
        let all_off = !self.accounts.is_empty() && self.accounts.iter().all(|a| self.list.off.contains(&a.login));
        let query = self.list.query.trim();
        let (title, act) = match () {
            _ if self.loaded.is_none() => {
                let waiting = div().flex().items_center().gap(px(8.)).child(spinner("triage-loading", 14., TEXT_3)).child("Loading pull requests…");
                return div().flex_1().min_h_0().flex().items_center().justify_center().text_size(px(12.5)).text_color(TEXT_3).child(waiting);
            }
            _ if self.accounts.is_empty() => return self.signed_out(cx),
            _ if all_off => {
                let on = self.act("triage-accounts-on", "Turn all on").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.all_accounts(window, cx)));
                ("Every account is off".to_string(), Some(on))
            }
            _ if !query.is_empty() => {
                let ask = self.side.asks.as_ref().map(|a| self.ask_button("triage-ask-empty", format!("Ask {}", a.name), cx).h(px(28.)).px(px(10.)));
                (format!("No title has “{query}”"), ask)
            }
            _ if self.list.filtered() => {
                let clear = self
                    .act("triage-clear", "Clear filters")
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.show_view(this.list.view, window, cx)));
                ("No pull requests match".to_string(), Some(clear))
            }
            _ if self.failures.len() == self.accounts.len() => {
                let retry = self.act("triage-retry", "Try again").on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(TriageEvent::Reload)));
                ("Couldn't read your pull requests".to_string(), Some(retry))
            }
            _ => ("No pull requests here".to_string(), None),
        };
        div()
            .flex_1()
            .min_h_0()
            .px(px(20.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .text_size(px(13.))
            .text_color(TEXT_2)
            .child(div().max_w_full().truncate().child(title))
            .children(act)
    }

    pub(super) fn act(&self, id: &'static str, label: &'static str) -> Stateful<Div> {
        ui::button(id, ui::Variant::Secondary, None, label).h(px(28.)).rounded(px(8.))
    }
}
