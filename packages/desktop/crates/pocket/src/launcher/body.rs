use super::PANEL_PANE;
use super::card::{Chip, PanelDrag, face};
use crate::actions::DockPanel;
use crate::desktop::Desktop;
use crate::region;
use crate::sidebar::rail::tipped;
use gpui_kit::*;
use std::time::Duration;
use store::prefs::panels::Side;
use theme::*;
use workspace::Place;

fn filled() -> StyleRefinement {
    StyleRefinement::default().flex_1().w_full().min_h_0()
}

fn empty(title: &'static str, line: &'static str, action: Option<Stateful<Div>>) -> AnyElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .p(px(24.))
        .text_size(px(13.))
        .text_color(TEXT_3)
        .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(title))
        .child(div().text_center().child(line))
        .children(action.map(|a| a.mt(px(8.))))
        .into_any_element()
}

impl Desktop {
    /// What panel `side` shows, in the card or docked beside the chat.
    pub(crate) fn panel_body(&mut self, side: Side, width: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match side {
            Side::Sessions => region::cached(&self.sessions_view(cx), filled()),
            Side::Files => {
                let list = region::cached(&self.explorer_view(cx), filled());
                self.peek_body(side, list, width, cx)
            }
            Side::Changes => {
                let list = region::cached(&self.changes_list(cx), filled());
                self.peek_body(side, list, width, cx)
            }
            Side::PullRequest => region::cached(&self.pr, filled()),
            Side::Browser => self.panel_browser(window, cx),
            Side::Terminal => self.panel_terminal(window, cx),
        }
    }

    /// The shell the Terminal panel shows for the worktree on screen, while it runs.
    pub(crate) fn panel_term(&self, cx: &App) -> Option<String> {
        let id = self.launcher.set.saved.terminals.get(&self.place(cx)?)?;
        self.terminals.read(cx).sessions.get(id).map(|_| id.clone())
    }

    fn panel_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(id) = self.panel_term(cx) else {
            let start = ui::button("panel-new-shell", ui::Variant::Secondary, Some("terminal"), "New shell")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.new_shell(Place::Pane(Some(PANEL_PANE)), cx)));
            return empty("Terminal", "A shell in this worktree, beside the chat.", Some(start));
        };
        let focused = self.terminal.focused.as_deref() == Some(id.as_str());
        let term = id.clone();
        self.term_body(&id, focused, window, cx)
            .on_any_mouse_down(cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                this.launcher.term_focus = true;
                this.focus_pane(term.clone(), window, cx);
            }))
            .into_any_element()
    }

    /// Keeps a shell that pocketd started for the Terminal panel out of the worktree's tabs; false for any other.
    pub(crate) fn adopt_panel_term(&mut self, id: &str, tree: &str, place: Place, cx: &mut Context<Self>) -> bool {
        if place != Place::Pane(Some(PANEL_PANE)) {
            return false;
        }
        self.launcher.set.saved.terminals.insert(tree.to_string(), id.to_string());
        self.store.panels = self.launcher.set.saved.clone();
        self.launcher.term_focus = true;
        self.save_soon(cx);
        cx.notify();
        true
    }

    /// The page the Browser panel shows for the worktree on screen, opened on the home page the first time.
    pub(crate) fn panel_page(&self, cx: &App) -> Option<u64> {
        self.launcher.browsers.get(&self.place(cx)?).copied().filter(|id| self.browsers.tabs.contains_key(id))
    }

    fn panel_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(tree) = self.place(cx) else { return empty("Browser", "Open a worktree to browse beside it.", None) };
        let id = match self.panel_page(cx) {
            Some(id) => id,
            None => {
                let id = self.browsers.open();
                self.launcher.browsers.insert(tree, id);
                let dev_url = self.project.as_ref().and_then(|p| self.store.repos.get(p)).map(|r| r.dev_url.as_str()).unwrap_or_default();
                if let Some(url) = self.store.browser.home_page(dev_url).map(|u| web::resolve(&u, self.store.browser.search_url())) {
                    self.browse(id, url, window, cx);
                }
                id
            }
        };
        self.browser_view(PANEL_PANE, id, window, cx).into_any_element()
    }

    /// ⌥⌘D: sends the docked panel back to the card, else docks the one the card shows.
    pub(crate) fn dock_panel(&mut self, _: &DockPanel, _: &mut Window, cx: &mut Context<Self>) {
        if self.screen != crate::desktop::chrome::Screen::Sessions {
            return;
        }
        self.change_panels(cx, |s, _| {
            if !s.undock()
                && let Some(side) = s.shown()
            {
                s.dock(side);
            }
        });
    }

    /// The panel docked beside the chat: a tab naming it, with buttons to send it back to the card or close it, over its body.
    pub(crate) fn docked_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let side = self.launcher.set.saved.docked?;
        let (label, glyph, _) = face(side);
        let small = |id: &'static str, name: &'static str| {
            div().id(id).size(px(18.)).flex().flex_none().items_center().justify_center().rounded(px(5.)).hover(|s| s.bg(FILL_3)).child(icon(name, 11., TEXT_3))
        };
        let undock = tipped(
            small("docked-undock", "panel-right").on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_panels(cx, |s, _| _ = s.undock()))),
            format!("Move back to the side  {}", ui::os_keys("⌥⌘D")),
        );
        let close = small("docked-close", "x").on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_panels(cx, |s, _| s.saved.docked = None)));
        let tab = div()
            .id("docked-tab")
            .h(px(28.))
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(7.))
            .pl(px(8.))
            .pr(px(4.))
            .rounded(px(7.))
            .bg(FILL_2)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(13.))
            .child(icon(glyph, 13., TEXT_2))
            .child(div().truncate().child(label))
            .child(undock)
            .child(close)
            .on_drag(PanelDrag(side), move |_, grab, _, cx| cx.new(|_| Chip::new(side, grab, true)));
        let head = div().h(px(40.)).flex().flex_none().items_center().pl(px(12.)).pr(px(6.)).child(tab);
        let body = self.panel_body(side, self.launcher.docked_width, window, cx);
        let card = div().size_full().flex().flex_col().child(head).child(div().flex_1().min_h_0().flex().flex_col().overflow_hidden().child(body));
        if cx.reduce_motion() {
            return Some(self.dock_target(1, card, cx).into_any_element());
        }
        let card = card
            .with_animation(("docked-in", self.launcher.docks), Animation::new(Duration::from_millis(340)).with_easing(ease_out_quint()), |d, t| d.opacity(t));
        Some(self.dock_target(1, card, cx).into_any_element())
    }
}
