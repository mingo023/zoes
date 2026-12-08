use crate::actions::TogglePanel;
use crate::desktop::Desktop;
use gpui_kit::*;
use workspace::tree::Edge;
use workspace::{Panel, Place, Pressed, Tab};

impl Desktop {
    /// Brings `panel` into view for something that asks for it: shown where it is, else opened beside the focused pane.
    pub(crate) fn show_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        let Some(tree) = self.place(cx) else { return };
        let bounds = self.panels.read(cx).bounds;
        self.workspace(&tree, cx, |w| {
            let room = w.tree.can_split(w.tree.focused, Edge::Right, bounds);
            w.reveal_panel(panel, room);
        });
        self.panel_opened(panel, cx);
        self.save_soon(cx);
        cx.notify();
    }

    /// Whether `panel` is the tab its pane shows, in the worktree on screen.
    pub(crate) fn panel_shown(&self, panel: Panel, cx: &App) -> bool {
        self.place(cx).and_then(|t| self.workspaces.read(cx).get(&t)).is_some_and(|w| w.panel_shown(panel))
    }

    fn panel_opened(&mut self, panel: Panel, cx: &mut Context<Self>) {
        if panel == Panel::Changes {
            self.refresh_graph(cx);
            self.load_compare(cx);
        }
    }

    /// A ⌥⌘ key. Sessions, Files, Changes and the pull request toggle their tab; a browser or a terminal is focused where it is, else opened in the focused pane, never closed, since a terminal may hold a running program.
    pub(crate) fn toggle_panel(&mut self, a: &TogglePanel, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(panel), Some(tree)) = (Panel::from_key(a.0), self.place(cx)) else { return };
        if self.overlay.is_some() {
            return;
        }
        if panel.is_tab() {
            let pressed = self.workspace(&tree, cx, |w| w.press_panel(panel));
            if let Pressed::Shown(pane, i) = pressed {
                self.select_tab(pane, i, window, cx);
                self.panel_opened(panel, cx);
            }
            self.save_soon(cx);
            cx.notify();
            return;
        }
        let here = self.focused_pane(cx);
        self.focus_or_open(panel, Place::Pane(Some(here)), window, cx);
    }

    /// A browser or a terminal: focused where one is, else opened at `place`.
    fn focus_or_open(&mut self, panel: Panel, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tree) = self.place(cx) else { return };
        let existing = self.workspace(&tree, cx, |w| {
            w.tree.find(|t| match t {
                Tab::Web(_) => panel == Panel::Browser,
                Tab::Term(_) => panel == Panel::Terminal,
                _ => false,
            })
        });
        let existing = existing.filter(|(pane, i)| match self.pane_tab_at(*pane, *i, cx) {
            Some(Tab::Term(id)) => self.summary(&id).is_none(),
            Some(_) => true,
            None => false,
        });
        match (existing, panel) {
            (Some((pane, i)), _) => self.select_tab(pane, i, window, cx),
            (None, Panel::Browser) => self.open_browser_at(place, None, window, cx),
            (None, _) => self.new_shell(place, cx),
        }
    }

    /// A panel row of a pane's + menu: a closed panel opens in that pane and an open one closes, except a browser or a terminal, which is focused.
    pub(crate) fn pick_panel(&mut self, panel: Panel, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.panels.update(cx, |p, cx| p.close_menus(cx));
        let Some(tree) = self.place(cx) else { return };
        if !panel.is_tab() {
            return self.focus_or_open(panel, place, window, cx);
        }
        // From the top bar's +, a closed panel opens beside the focused pane.
        if !matches!(place, Place::Pane(_)) && !self.workspace(&tree, cx, |w| w.panel_tab(panel).is_some()) {
            return self.show_panel(panel, cx);
        }
        let to = match place {
            Place::Pane(pane) => pane,
            _ => None,
        };
        let opened = self.workspace(&tree, cx, |w| {
            if w.panel_tab(panel).is_some() {
                w.close_panel(panel);
                None
            } else {
                Some(w.open_panel(panel, to))
            }
        });
        if let Some((pane, i)) = opened {
            self.select_tab(pane, i, window, cx);
            self.panel_opened(panel, cx);
        }
        self.save_soon(cx);
        cx.notify();
    }
}
