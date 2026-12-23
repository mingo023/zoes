//! Menus and choices by key: an open menu has the focus on its first row, the arrows move in it, and shut it gives its
//! button the focus back.

use crate::modals::focus::stop;
use gpui_kit::component::FocusTrapElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct MenuKeys {
    list: FocusHandle,
    /// What opened the menu.
    opener: Rc<RefCell<Option<(AnyWindowHandle, FocusHandle)>>>,
    buttons: Rc<RefCell<HashMap<ElementId, FocusHandle>>>,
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
        Self { list: cx.focus_handle(), opener: Rc::default(), buttons: Rc::default() }
    }

    /// Makes `button` open its menu by press or by key.
    pub(crate) fn opener(&self, button: Stateful<Div>, open: bool, cx: &mut App, on_open: impl Fn(&mut Window, &mut App) + 'static) -> Stateful<Div> {
        self.opener_with(button, open, true, cx, on_open)
    }

    /// The same, where Tab goes to `button` only if `stops`.
    pub(crate) fn opener_with(
        &self,
        button: Stateful<Div>,
        open: bool,
        stops: bool,
        cx: &mut App,
        on_open: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        // A press on the button doesn't focus it, so its handle is kept here to go back to.
        let id = Element::id(&button).expect("a menu's button has an id");
        let focus = self.buttons.borrow_mut().entry(id).or_insert_with(|| cx.focus_handle()).clone().tab_stop(stops);
        let (keys, own) = (self.clone(), focus.clone());
        let show = Rc::new(move |window: &mut Window, cx: &mut App| {
            *keys.opener.borrow_mut() = Some((window.window_handle(), own.clone()));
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
        });
        let press = show.clone();
        stop(ui::popover_trigger(button, open, move |_, window, cx| press(window, cx)))
            .track_focus(&focus)
            .when(open, |b| b.on_mouse_down(MouseButton::Left, move |_, window, cx| window.focus(&focus, cx)))
            .on_click(move |ev, window, cx| {
                if !open && matches!(ev, ClickEvent::Keyboard(_)) {
                    show(window, cx);
                }
            })
    }

    /// The open menu: its rows are `row`s.
    pub(crate) fn menu(
        &self,
        id: impl Into<ElementId>,
        list: impl InteractiveElement + ParentElement + Styled + Element + 'static,
    ) -> impl IntoElement + Styled + 'static {
        let (moves, picks, presses) = (self.clone(), self.clone(), self.clone());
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
        .on_mouse_up(MouseButton::Left, move |_, window, cx| presses.left(window, cx))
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
            if keys.list.contains_focused(window, cx) {
                return;
            }
            let Some((_, opener)) = keys.opener.borrow_mut().take() else { return };
            if unmoved(window.focused(cx), was, |now| now.contains(&opener, window)) {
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
            _ = window.update(cx, |_, window, cx| {
                if keys.list.contains_focused(window, cx) {
                    keys.left(window, cx);
                }
            });
        });
    }
}

/// Whether the focus is still where a menu that went away left it, and not where a pick put it. Focus lost with the menu
/// goes to the window's root, which holds the menu's opener too.
fn unmoved<T: PartialEq>(now: Option<T>, was: Option<T>, holds_opener: impl Fn(&T) -> bool) -> bool {
    now == was || now.is_none_or(|now| holds_opener(&now))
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
        Self { at: Rc::default(), row: cx.focus_handle().tab_stop(true) }
    }

    pub(crate) fn at(&self) -> usize {
        self.at.get()
    }

    pub(crate) fn go(&self, at: usize) {
        self.at.set(at);
    }

    pub(crate) fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.row, cx);
    }

    /// The row that has the focus.
    pub(crate) fn focused(&self, window: &Window) -> Option<usize> {
        self.row.is_focused(window).then(|| self.at.get())
    }

    pub(crate) fn row(&self, i: usize, row: Stateful<Div>) -> Stateful<Div> {
        if i == self.at.get() { stop(row).track_focus(&self.row) } else { row }
    }

    pub(crate) fn inner(&self, i: usize, button: Stateful<Div>) -> Stateful<Div> {
        if i == self.at.get() { button } else { button.tab_stop(false) }
    }

    /// Keeps the stop on one of the rows in view as the wheel moves them, so it is always drawn.
    pub(crate) fn hold(&self, shown: &Range<usize>, stops: &[usize]) {
        if let Some(at) = held(self.at.get(), shown, stops) {
            self.at.set(at);
        }
    }

    /// Puts the stop on one of `stops`: the one at or after it, else the last.
    pub(crate) fn settle(&self, stops: &[usize]) {
        if let Some(at) = stops.iter().find(|s| **s >= self.at.get()).or(stops.last()) {
            self.at.set(*at);
        }
    }

    /// `list` of `count` rows; `reveal` scrolls to one.
    pub(crate) fn keys(&self, list: Div, count: usize, reveal: impl Fn(usize) + 'static) -> Div {
        self.at.set(self.at.get().min(count.saturating_sub(1)));
        self.moves(list, move |key, at| arrow(key, at, count), reveal)
    }

    /// `list` whose rows at `stops` do something, which the arrows go between.
    pub(crate) fn among(&self, list: Div, stops: Vec<usize>, reveal: impl Fn(usize) + 'static) -> Div {
        self.moves(list, move |key, at| arrow(key, stops.iter().position(|s| *s == at)?, stops.len()).map(|i| stops[i]), reveal)
    }

    fn moves(&self, list: Div, to: impl Fn(&str, usize) -> Option<usize> + 'static, reveal: impl Fn(usize) + 'static) -> Div {
        let this = self.clone();
        list.on_key_down(move |ev, window, cx| {
            if ev.keystroke.modifiers.modified() || !this.row.contains_focused(window, cx) {
                return;
            }
            if let Some(to) = to(&ev.keystroke.key, this.at.get()) {
                cx.stop_propagation();
                this.at.set(to);
                reveal(to);
                window.focus(&this.row, cx);
                window.refresh();
            }
        })
    }
}

/// The stop in view nearest to `at`, once that one isn't.
fn held(at: usize, shown: &Range<usize>, stops: &[usize]) -> Option<usize> {
    if shown.contains(&at) {
        return None;
    }
    let mut seen = stops.iter().filter(|s| shown.contains(s));
    if at < shown.start { seen.next() } else { seen.next_back() }.copied()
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
    use super::{arrow, held, unmoved};

    #[test]
    fn arrows_go_to_the_row_beside_and_stop_at_both_ends() {
        assert_eq!([arrow("down", 0, 3), arrow("right", 1, 3), arrow("down", 2, 3)], [Some(1), Some(2), None]);
        assert_eq!([arrow("up", 2, 3), arrow("left", 0, 3), arrow("tab", 1, 3)], [Some(1), None, None]);
    }

    #[test]
    fn a_menu_gives_the_focus_back_unless_a_pick_moved_it() {
        let unmoved = |now| unmoved(now, Some("row"), |now| *now == "root");
        assert!(unmoved(Some("row")) && unmoved(None) && unmoved(Some("root")));
        assert!(!unmoved(Some("field")));
    }

    #[test]
    fn the_stop_follows_the_rows_in_view() {
        assert_eq!(held(4, &(2..6), &[0, 4, 9]), None);
        assert_eq!(held(0, &(2..6), &[0, 3, 5, 9]), Some(3), "scrolled down past it");
        assert_eq!(held(9, &(2..6), &[0, 3, 5, 9]), Some(5), "scrolled up past it");
        assert_eq!(held(0, &(2..3), &[0, 9]), None, "nothing in view to stop on");
    }
}
