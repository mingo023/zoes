use super::options::{Choice, Kind, QUICK, choices};
use super::{Menu, Triage, TriageEvent};
use git::triage::{Filter, Term, ticked, toggle};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

const MENU_W: f32 = 236.;

impl Triage {
    /// What narrows the list past its own view, and how much is left.
    pub(super) fn conditions(&self, cx: &mut Context<Self>) -> Option<Div> {
        let searching = !self.list.query.trim().is_empty();
        let narrowed = self.list.filtered() || searching;
        if !narrowed && self.list.off.is_empty() {
            return None;
        }
        let chips: Vec<_> = if self.list.filtered() { self.list.terms.iter().enumerate().map(|(i, t)| self.chip(i, t, cx)).collect() } else { Vec::new() };
        let reset = self.list.filtered().then(|| {
            div()
                .id("triage-reset")
                .h(px(26.))
                .px(px(7.))
                .flex()
                .flex_none()
                .items_center()
                .rounded(px(7.))
                .cursor_pointer()
                .text_color(TEXT_2)
                .hover(|s| s.bg(FILL_2))
                .child("Reset")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.show_view(this.list.view, window, cx)))
        });
        let accounts = (!self.list.off.is_empty()).then(|| {
            div()
                .id("triage-accounts-some")
                .h(px(26.))
                .px(px(8.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(5.))
                .rounded(px(7.))
                .bg(ACCENT_TINT)
                .cursor_pointer()
                .text_color(TEXT)
                .child(icon("github", 12., TEXT_2))
                .child(format!("{} of {} accounts", self.accounts.len() - self.list.off.len(), self.accounts.len()))
                .child(icon("x", 11., TEXT_2))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.all_accounts(window, cx)))
        });
        let n = self.list.rows.len();
        let found = div().ml_auto().flex_none().text_size(px(12.)).text_color(TEXT_3).child(crate::git_ui::pull_request::plural(n, "result"));
        Some(
            div()
                .flex_none()
                .px(px(12.))
                .pb(px(8.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.5))
                .children(accounts)
                .children(chips)
                .children(reset)
                .children(narrowed.then_some(found)),
        )
    }

    fn chip(&self, i: usize, term: &Term, cx: &mut Context<Self>) -> Div {
        // What only this page knows, which GitHub's own search couldn't answer, is outlined.
        let local = matches!(term.filter, Filter::Only(_));
        let open = self.menu == Some(Menu::Chip(i));
        let name = if term.not { format!("{} not", term.filter.name()) } else { term.filter.name().to_string() };
        let face = ui::popover_trigger(
            div()
                .id(("triage-chip", i))
                .h_full()
                .min_w_0()
                .pl(px(9.))
                .pr(px(4.))
                .flex()
                .items_center()
                .gap(px(5.))
                .cursor_pointer()
                .child(div().flex_none().text_color(TEXT_2).child(name))
                .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(term.filter.value())),
            open,
            cx.listener(move |_, _: &MouseDownEvent, _, cx| cx.emit(TriageEvent::OpenMenu(Menu::Chip(i)))),
        );
        let remove = div()
            .id(("triage-chip-x", i))
            .h_full()
            .pl(px(3.))
            .pr(px(6.))
            .flex()
            .flex_none()
            .items_center()
            .cursor_pointer()
            .opacity(0.7)
            .hover(|s| s.opacity(1.))
            .child(icon("x", 11., TEXT_2))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.remove_term(i, window, cx)));
        div()
            .relative()
            .max_w_full()
            .h(px(26.))
            .flex()
            .items_center()
            .rounded(px(7.))
            .map(|d| if local { d.border_1().border_color(SEPARATOR_STRONG) } else { d.bg(ACCENT_TINT) })
            .child(face)
            .child(remove)
            .when(open, |d| d.child(self.chip_menu(i, term, cx)))
    }

    fn chip_menu(&self, i: usize, term: &Term, cx: &mut Context<Self>) -> Div {
        let swap = ui::menu_pick_text("triage-chip-swap", if term.not { "Include instead" } else { "Exclude instead" }, false).on_click(cx.listener(
            move |this, _: &ClickEvent, window, cx| {
                if let Some(term) = this.list.terms.get_mut(i) {
                    term.not = !term.not;
                }
                this.menu = None;
                this.narrowed(window, cx);
            },
        ));
        let remove = ui::menu_pick_text("triage-chip-remove", "Remove", false)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.remove_term(i, window, cx)));
        ui::dropdown(30., ui::menu_in("triage-chip-in", self.popup("triage-chip-menu", 180., cx).child(swap).child(remove)))
    }

    fn remove_term(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i < self.list.terms.len() {
            self.list.terms.remove(i);
        }
        self.menu = None;
        self.narrowed(window, cx);
    }

    fn pick_filter(&mut self, filter: Filter, window: &mut Window, cx: &mut Context<Self>) {
        self.list.terms = toggle(&self.list.terms, filter);
        self.narrowed(window, cx);
    }

    pub(super) fn filter_menu(&self, cx: &mut Context<Self>) -> Div {
        let popup = self.popup("triage-filter-menu", MENU_W, cx);
        let popup = match self.menu {
            Some(Menu::Filter(Some(kind))) => self.filter_page(popup, kind, cx),
            _ => self.filter_kinds(popup, cx),
        };
        ui::dropdown_right(34., ui::menu_in("triage-filter-in", popup))
    }

    fn filter_kinds(&self, popup: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let quick = QUICK.into_iter().enumerate().map(|(i, (only, label, glyph))| {
            let filter = Filter::Only(only);
            ui::menu_pick(("triage-quick", i), icon(glyph, 13., TEXT_2), label, ticked(&self.list.terms, &filter))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.pick_filter(Filter::Only(only), window, cx)))
        });
        let quick: Vec<_> = quick.collect();
        let kinds = Kind::ALL.into_iter().filter(|k| !choices(*k, &self.list).is_empty()).enumerate().map(|(i, kind)| {
            ui::menu_pick(("triage-filter-kind", i), icon(kind.icon(), 13., TEXT_2), kind.name(), false)
                .child(icon("chevron-right", 12., TEXT_3))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.show_menu(Menu::Filter(Some(kind)), cx)))
        });
        popup.children(quick).child(ui::menu_divider()).children(kinds)
    }

    fn filter_page(&self, popup: Stateful<Div>, kind: Kind, cx: &mut Context<Self>) -> Stateful<Div> {
        let back = ui::menu_pick("triage-filter-back", icon("back", 13., TEXT_2), kind.name(), false)
            .font_weight(FontWeight::MEDIUM)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.show_menu(Menu::Filter(None), cx)));
        let rows = choices(kind, &self.list).into_iter().enumerate().map(|(i, choice)| match choice {
            Choice::Head(name) => ui::menu_label(&name).into_any_element(),
            Choice::Pick(filter, label) => {
                let on = ticked(&self.list.terms, &filter);
                ui::menu_pick_text(("triage-choice", i), &label, on)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.pick_filter(filter.clone(), window, cx)))
                    .into_any_element()
            }
        });
        popup.child(back).child(ui::menu_divider()).child(div().id("triage-choices").max_h(px(320.)).flex().flex_col().overflow_y_scroll().children(rows))
    }
}
