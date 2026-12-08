use super::filter::{FIELD_H, Filter};
use super::sections::{field_head, head_button, section_head};
use gpui_kit::component::input::{Input, InputEvent};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use store::sections::Sort;
use theme::*;
use ui::{self, icon_button_sized};

const FILTER_IN: std::time::Duration = std::time::Duration::from_millis(220);

pub(crate) enum HeaderEvent {
    Menu,
    OpenFilter,
    FilterKey(&'static str),
    Filtered,
    FilterClosed,
    NewGroup,
    Sort(Sort),
    OpenFolder,
    CloneProject,
}

impl EventEmitter<HeaderEvent> for ProjectsHeader {}

#[derive(PartialEq)]
pub(crate) struct HeaderFrame {
    pub(crate) sort: Sort,
    pub(crate) host: Option<String>,
    pub(crate) locked: bool,
}

pub(crate) struct ProjectsHeader {
    pub(crate) filter: Filter,
    add_menu: bool,
    frame: Option<HeaderFrame>,
    _sub: Subscription,
}

impl ProjectsHeader {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = Filter::new(window, cx);
        let _sub = cx.subscribe_in(&filter.input, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => cx.emit(HeaderEvent::Filtered),
            // A typed query stays, so its rows can still be clicked.
            InputEvent::Blur if this.filter.query(cx).is_empty() => this.close_filter(window, cx),
            _ => {}
        });
        Self { filter, add_menu: false, frame: None, _sub }
    }

    pub(crate) fn set(&mut self, frame: HeaderFrame, cx: &mut Context<Self>) {
        if self.frame.as_ref() != Some(&frame) {
            self.frame = Some(frame);
            crate::region::notify_after_draw(cx);
        }
    }

    pub(crate) fn menu_open(&self) -> bool {
        self.add_menu
    }

    pub(crate) fn show(&mut self, cx: &mut Context<Self>) {
        self.add_menu = true;
        cx.notify();
    }

    pub(crate) fn shut(&mut self, cx: &mut Context<Self>) {
        if self.add_menu {
            self.add_menu = false;
            cx.notify();
        }
    }

    pub(crate) fn open_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter.open = true;
        self.filter.input.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn close_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter.open = false;
        self.filter.lit = None;
        self.filter.input.update(cx, |s, cx| s.set_value("", window, cx));
        window.blur(cx);
        cx.emit(HeaderEvent::FilterClosed);
        cx.notify();
    }

    fn on_filter_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev.keystroke.key.as_str() {
            "up" => cx.emit(HeaderEvent::FilterKey("up")),
            "down" => cx.emit(HeaderEvent::FilterKey("down")),
            "enter" => cx.emit(HeaderEvent::FilterKey("enter")),
            "escape" if self.filter.query(cx).is_empty() => self.close_filter(window, cx),
            "escape" => {
                self.filter.input.update(cx, |s, cx| s.set_value("", window, cx));
                self.filter.lit = None;
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The filter's field, close button inside, growing leftwards out of the search button.
    fn filter_field(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let close = icon_button_sized("aside-filter-close", "x", 20., TEXT_3)
            .rounded(px(5.))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_filter(window, cx)));
        div()
            .ml_auto()
            .mr(px(2.))
            .flex_1()
            .min_w_0()
            .h(px(FIELD_H))
            .pl(px(8.))
            .pr(px(4.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(8.))
            .bg(FILL_2)
            // A click on the field's padding or icon would otherwise focus the window's root, blurring and so closing an empty filter.
            .track_focus(&self.filter.input.focus_handle(cx))
            .capture_key_down(cx.listener(Self::on_filter_key))
            .child(icon("search", 13., TEXT_3))
            .child(Input::new(&self.filter.input).appearance(false).p_0().text_size(px(13.)))
            .child(close)
            .overflow_hidden()
            .with_animation("aside-filter-in", Animation::new(FILTER_IN).with_easing(|t: f32| 1. - (1. - t).powi(3)), |d, t| {
                d.min_w(px(28.)).max_w(relative(t)).opacity(t)
            })
    }

    /// The Projects `+` and its menu: open a folder or clone a project, filter the list, a new group, the sort.
    fn add_menu(&self, cx: &mut Context<Self>) -> Div {
        let open = self.add_menu;
        let button =
            ui::popover_trigger(head_button("aside-add", "Add a project"), open, cx.listener(|_, _: &MouseDownEvent, _, cx| cx.emit(HeaderEvent::Menu)));
        div().relative().child(button).when(open, |d| {
            let pick = |this: &mut Self, ev: HeaderEvent, cx: &mut Context<Self>| {
                this.add_menu = false;
                cx.emit(ev);
                cx.notify();
            };
            let host = self.frame.as_ref().and_then(|f| f.host.as_deref());
            let add = ui::menu_row("aside-add-project", "folder", &crate::spaces::on_host("Open folder", host), None)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| pick(this, HeaderEvent::OpenFolder, cx)));
            let clone = ui::menu_row("aside-add-clone", "branch", &crate::spaces::on_host("Clone from URL", host), None)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| pick(this, HeaderEvent::CloneProject, cx)));
            let filter = ui::menu_row("aside-filter", "search", "Filter projects", None)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| pick(this, HeaderEvent::OpenFilter, cx)));
            let group = ui::menu_row("aside-new-group", "folder-plus", "New group", None)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| pick(this, HeaderEvent::NewGroup, cx)));
            let sort = self.frame.as_ref().map(|f| f.sort).unwrap_or_default();
            let sorts = [(Sort::Manual, "Manual"), (Sort::Name, "Name"), (Sort::Recent, "Recent activity")].map(|(s, label)| {
                ui::menu_pick(SharedString::from(format!("aside-sort-{label}")), div(), label, s == sort)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| pick(this, HeaderEvent::Sort(s), cx)))
            });
            let menu = ui::pop(div().id("aside-add-menu"))
                .w(px(238.))
                .p(px(6.))
                .flex()
                .flex_col()
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.add_menu = false;
                    cx.notify();
                }))
                .child(add)
                .child(clone)
                .child(ui::menu_divider())
                .child(filter)
                .child(group)
                .child(ui::menu_divider())
                .child(ui::menu_label("Sort projects"))
                .children(sorts);
            d.child(ui::dropdown_right(24., ui::menu_in("aside-add-menu-in", menu)))
        })
    }
}

impl Render for ProjectsHeader {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.frame.as_ref().is_some_and(|f| f.locked) {
            return section_head().child("PROJECTS").child(super::aside::lock());
        }
        if self.filter.open {
            return field_head().child(self.filter_field(cx));
        }
        section_head().child("PROJECTS").child(self.add_menu(cx))
    }
}
