//! Menus and choices by key: a menu opened with Return puts the focus on its first row, the arrows move in it, and shut
//! it gives its button the focus back.

use crate::modals::focus::stop;
use gpui_kit::component::FocusTrapElement as _;
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct MenuKeys {
    list: FocusHandle,
    /// What opened the menu, when a key did.
    opener: Rc<RefCell<Option<(AnyWindowHandle, FocusHandle)>>>,
}

/// `child` under `id`, a name a capture finds it by.
pub(crate) fn named(id: impl Into<SharedString>, child: impl IntoElement) -> Stateful<Div> {
    div().id(id.into()).child(child)
}

/// Runs `f` once the frame about to be drawn is on screen, when what it holds can take the focus.
pub(crate) fn once_drawn(window: &Window, f: impl FnOnce(&mut Window, &mut App) + 'static) {
    window.on_next_frame(move |window, _| window.on_next_frame(f));
}

/// The row `key` goes to from row `at` of `count`, stopping at both ends.
pub(crate) fn arrow(key: &str, at: usize, count: usize) -> Option<usize> {
    match key {
        "up" | "left" => at.checked_sub(1),
        "down" | "right" => Some(at + 1).filter(|&i| i < count),
        _ => None,
    }
}

impl MenuKeys {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self { list: cx.focus_handle(), opener: Rc::default() }
    }

    /// Makes `button` open its menu by press or by key.
    pub(crate) fn opener(&self, button: Stateful<Div>, open: bool, on_open: impl Fn(&mut Window, &mut App) + 'static) -> Stateful<Div> {
        let on_open = Rc::new(on_open);
        let (press, keys) = (on_open.clone(), self.clone());
        stop(ui::popover_trigger(button, open, move |_, window, cx| press(window, cx))).on_click(move |ev, window, cx| {
            if open || !matches!(ev, ClickEvent::Keyboard(_)) {
                return;
            }
            *keys.opener.borrow_mut() = window.focused(cx).map(|f| (window.window_handle(), f));
            on_open(window, cx);
            let list = keys.list.clone();
            once_drawn(window, move |window, cx| {
                window.focus(&list, cx);
                window.focus_next(cx);
                // A menu still loading has no row to take it.
                if !list.contains_focused(window, cx) {
                    window.focus(&list, cx);
                }
            });
        })
    }

    /// The open menu: its rows are `row`s.
    pub(crate) fn menu(
        &self,
        id: impl Into<ElementId>,
        list: impl InteractiveElement + ParentElement + Styled + Element + 'static,
    ) -> impl IntoElement + Styled + 'static {
        let (moves, picks) = (self.clone(), self.clone());
        list.on_key_down(move |ev, window, cx| {
            let forward = match ev.keystroke.key.as_str() {
                "down" => true,
                "up" => false,
                _ => return,
            };
            cx.stop_propagation();
            moves.step(forward, window, cx);
        })
        .on_key_up(move |_, window, cx| picks.left(window, cx))
        .focus_trap(id, &self.list)
    }

    fn step(&self, forward: bool, window: &mut Window, cx: &mut App) {
        let from = window.focused(cx);
        loop {
            if forward {
                window.focus_next(cx)
            } else {
                window.focus_prev(cx)
            }
            let to = window.focused(cx);
            if to == from || to.is_none() || self.list.contains_focused(window, cx) && to.as_ref() != Some(&self.list) {
                return;
            }
        }
    }

    /// Gives the opener the focus back if the menu went away with it.
    fn left(&self, window: &mut Window, cx: &mut App) {
        let was = window.focused(cx);
        let keys = self.clone();
        once_drawn(window, move |window, cx| {
            let now = window.focused(cx);
            if (now.is_none() || now == was)
                && !keys.list.contains_focused(window, cx)
                && let Some((_, opener)) = keys.opener.borrow_mut().take()
            {
                window.focus(&opener, cx);
            }
        });
        window.refresh();
    }

    /// Gives the opener the focus back at once, before a pick opens a sheet that remembers what had it.
    pub(crate) fn back(&self, window: &mut Window, cx: &mut App) {
        if let Some((_, opener)) = self.opener.borrow_mut().take() {
            window.focus(&opener, cx);
        }
    }

    /// The menu was shut from outside, as Escape does.
    pub(crate) fn shut(&self, cx: &mut App) {
        let keys = self.clone();
        cx.defer(move |cx| {
            let Some((window, _)) = *keys.opener.borrow() else { return };
            _ = window.update(cx, |_, window, cx| keys.left(window, cx));
        });
    }
}

/// One stop for a list that draws only the rows in view: the arrows move it from row to row, and only its row's buttons
/// are stops.
#[derive(Clone)]
pub(crate) struct Roving {
    at: Rc<Cell<usize>>,
    row: FocusHandle,
}

impl Roving {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self { at: Rc::default(), row: cx.focus_handle() }
    }

    pub(crate) fn go(&self, at: usize) {
        self.at.set(at);
    }

    pub(crate) fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.row, cx);
    }

    pub(crate) fn row(&self, i: usize, row: Stateful<Div>) -> Stateful<Div> {
        if i == self.at.get() { stop(row).track_focus(&self.row) } else { row }
    }

    pub(crate) fn inner(&self, i: usize, button: Stateful<Div>) -> Stateful<Div> {
        if i == self.at.get() { button } else { button.tab_stop(false) }
    }

    /// `list` of `count` rows; `reveal` scrolls to one.
    pub(crate) fn keys(&self, list: Div, count: usize, reveal: impl Fn(usize) + 'static) -> Div {
        self.at.set(self.at.get().min(count.saturating_sub(1)));
        let this = self.clone();
        list.on_key_down(move |ev, window, cx| {
            if ev.keystroke.modifiers.modified() || !this.row.contains_focused(window, cx) {
                return;
            }
            if let Some(to) = arrow(&ev.keystroke.key, this.at.get(), count) {
                cx.stop_propagation();
                this.at.set(to);
                reveal(to);
                window.focus(&this.row, cx);
                window.refresh();
            }
        })
    }
}

/// A segmented control as one stop: the arrows go to the choice beside the one made.
pub(crate) fn choices<T: Copy + PartialEq + 'static>(
    id: &'static str,
    items: &[(T, &str)],
    active: T,
    mini: bool,
    pick: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    choices_with(id, items, active, mini, |_| true, pick)
}

/// The same, where only the choices `enabled` allows can be made.
pub(crate) fn choices_with<T: Copy + PartialEq + 'static>(
    id: &'static str,
    items: &[(T, &str)],
    active: T,
    mini: bool,
    enabled: impl Fn(&T) -> bool,
    pick: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let pick = Rc::new(pick);
    let press = pick.clone();
    let control = ui::segmented_control_with(id, items, active, mini, &enabled, move |t, window, cx| press(t, window, cx));
    let items: Vec<T> = items.iter().map(|(t, _)| *t).filter(|t| enabled(t)).collect();
    stop(div().id((id, 0_usize)).rounded(px(if mini { 13. } else { 16. }))).child(control).on_key_down(move |ev, window, cx| {
        if ev.keystroke.modifiers.modified() {
            return;
        }
        let at = items.iter().position(|i| *i == active).unwrap_or_default();
        if let Some(to) = arrow(&ev.keystroke.key, at, items.len()) {
            cx.stop_propagation();
            pick(&items[to], window, cx);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::arrow;

    #[test]
    fn arrows_go_to_the_row_beside_and_stop_at_both_ends() {
        assert_eq!([arrow("down", 0, 3), arrow("right", 1, 3), arrow("down", 2, 3)], [Some(1), Some(2), None]);
        assert_eq!([arrow("up", 2, 3), arrow("left", 0, 3), arrow("tab", 1, 3)], [Some(1), None, None]);
    }
}
