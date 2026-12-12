//! gpui-base's text-selection markers under gpui-fast's retained views.

use std::{cell::Cell, rc::Rc};

use gpui_kit::base::{ElementExt as _, text::TextView};
use gpui_kit::{AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, TestAppContext, Window, div};

struct Counted(Rc<Cell<usize>>);

impl Render for Counted {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.set(self.0.get() + 1);
        div()
    }
}

struct Selectable(Rc<Cell<usize>>);

impl Render for Selectable {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0.set(self.0.get() + 1);
        div().child(TextView::markdown("text", "Selectable text.").selectable(true)).text_selection_group(cx.entity_id())
    }
}

struct Page {
    sibling: Entity<Counted>,
    selectable: Entity<Selectable>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(self.sibling.clone()).child(self.selectable.clone())
    }
}

#[gpui_kit::test]
fn a_selection_group_is_not_rendered_again_when_only_a_sibling_view_is_notified(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let renders = Rc::new(Cell::new(0));
    let window = cx.add_window({
        let renders = renders.clone();
        move |_, cx| Page { sibling: cx.new(|_| Counted(Rc::default())), selectable: cx.new(|_| Selectable(renders)) }
    });
    cx.run_until_parked();
    let sibling = window.update(cx, |page, _, _| page.sibling.clone()).unwrap();

    let mut rendered = Vec::new();
    for _ in 0..4 {
        sibling.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        rendered.push(renders.get());
    }
    assert_eq!(sibling.read_with(cx, |sibling, _| sibling.0.get()), 5);
    // The first notify after the window opens draws every view again once,
    // whatever it holds; past it, a sibling's notify leaves this one be.
    assert!(rendered[1..].iter().all(|r| *r == rendered[0]), "{rendered:?}");
}
