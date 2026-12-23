//! A list drawn only where it is seen, whose reading place and focused row stay put as rows come and go.

use super::keys::Roving;
use super::tasks::lay_again;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::*;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) struct Rows<T> {
    pub(crate) list: ListState,
    items: Rc<[T]>,
    pub(crate) keys: Roving,
    stops: Rc<RefCell<Vec<usize>>>,
}

/// Where row `at` went: itself, else the next one still there, else the one before.
fn survivor<T: PartialEq>(old: &[T], at: usize, new: &[T]) -> Option<usize> {
    let find = |t: &T| new.iter().position(|n| n == t);
    let (before, after) = old.split_at_checked(at)?;
    after.iter().find_map(find).or_else(|| before.iter().rev().find_map(find))
}

impl<T: PartialEq + 'static> Rows<T> {
    pub(crate) fn new(cx: &mut App) -> Self {
        let (list, keys) = (ListState::new(0, ListAlignment::Top, px(300.)), Roving::new(cx));
        let stops = Rc::<RefCell<Vec<usize>>>::default();
        let (roving, among) = (keys.clone(), stops.clone());
        list.set_scroll_handler(move |e, _, _| roving.hold(&e.visible_range, &among.borrow()));
        Self { list, items: Rc::new([]), keys, stops }
    }

    /// Starts on `items`, each of which stays drawn while what its handle holds has the focus.
    pub(crate) fn holding(items: Vec<T>, handles: &[FocusHandle], cx: &mut App) -> Self {
        let mut rows = Self::new(cx);
        rows.list.splice_focusable(0..0, (0..items.len()).map(|i| handles.get(i).cloned()));
        rows.items = items.into();
        rows
    }

    pub(crate) fn lay(&mut self, items: Vec<T>) {
        if *self.items == *items {
            return;
        }
        lay_again(&self.list, &self.items, &items, PartialEq::eq);
        self.keys.go(survivor(&self.items, self.keys.at(), &items).unwrap_or_default());
        self.items = items.into();
    }

    pub(crate) fn top(&self) {
        self.keys.go(0);
        self.list.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.) });
    }

    pub(crate) fn items(&self) -> Rc<[T]> {
        self.items.clone()
    }

    pub(crate) fn find(&self, item: &T) -> Option<usize> {
        self.items.iter().position(|i| i == item)
    }

    /// The rows, the arrows going between those at `stops`.
    pub(crate) fn view(&self, stops: Vec<usize>, draw: impl FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static) -> Div {
        self.keys.settle(&stops);
        self.stops.replace(stops.clone());
        let rows = div().relative().size_full().child(list(self.list.clone(), draw).size_full().pb(px(12.))).vertical_scrollbar(&self.list);
        let list = self.list.clone();
        self.keys.among(div().size_full().child(rows), stops, move |i| list.scroll_to_reveal_item(i))
    }
}

#[cfg(test)]
mod tests {
    use super::survivor;

    #[test]
    fn the_focus_goes_to_the_next_row_still_there_then_the_one_before() {
        let old = ["a", "b", "c", "d"];
        assert_eq!(survivor(&old, 1, &["new", "a", "b", "c"]), Some(2), "it moved");
        assert_eq!(survivor(&old, 1, &["a", "d"]), Some(1));
        assert_eq!(survivor(&old, 3, &["a", "b"]), Some(1));
        assert_eq!(survivor(&old, 1, &["x"]), None);
        assert_eq!(survivor(&[], 0, &["x"]), None);
    }
}
