use super::Layout;
use super::logic::{Body, Field, Surface, body, busy, split_draft, tab_for_new};
use super::parts::{flush_textarea, kbd, slot_meter, start_kbd};
use super::values::{Picks, Values, aim_filter, default_folder, needs_aim};
use super::{Board, BoardEvent};
use crate::desktop::Desktop;
use agents::tickets::TicketDraft;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::Variant;

const HERO_WIDTH: f32 = 640.;
const SHEET_WIDTH: f32 = 720.;
const PLACEHOLDER: &str = "Fix the flaky login test";

pub struct Composer {
    pub(super) text: Entity<TextareaState>,
    pub(super) picks: Picks,
    /// The New ticket sheet is up over a board that has tickets.
    pub(super) open: bool,
}

impl Composer {
    pub fn new(window: &mut Window, cx: &mut Context<Board>) -> (Self, Vec<Subscription>) {
        let text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 8).submit_on_enter(true));
        let subs = vec![cx.subscribe_in(&text, window, |_, _, ev: &InputEvent, _, cx| match ev {
            InputEvent::PressEnter { shift: false, secondary } => cx.emit(BoardEvent::Create { start: *secondary }),
            InputEvent::Change => cx.notify(),
            _ => {}
        })];
        (Self { text, picks: Picks::new(Values::new_in(String::new())), open: false }, subs)
    }
}

impl Board {
    pub(super) fn aim(&mut self, projects: &[String], current: Option<&str>) -> Option<String> {
        let filter = aim_filter(self.filters.project.only().map(String::as_str), projects);
        if !needs_aim(&self.composer.picks.values.folder, filter, projects) {
            return None;
        }
        let folder = default_folder(filter, current, projects.first().map(String::as_str));
        if folder == self.composer.picks.values.folder {
            return None;
        }
        self.composer.picks.values.set_folder(folder.clone());
        Some(folder)
    }

    pub(crate) fn focus_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // An empty board shows the composer as its hero, with no sheet to open.
        self.composer.open = body(self.layout == Layout::List, self.tickets.tickets.len(), self.rows.len(), self.hidden) != Body::Hero;
        self.composer.text.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn sheet_open(&self) -> bool {
        self.composer.open && !self.tickets.tickets.is_empty()
    }

    pub(crate) fn hide_composer(&mut self) {
        self.composer.open = false;
    }

    pub(crate) fn close_composer(&mut self, cx: &mut Context<Self>) {
        self.composer.open = false;
        cx.emit(BoardEvent::FocusRoot);
        cx.notify();
    }

    pub(super) fn new_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("board-new")
            .h(px(32.))
            .pl(px(10.))
            .pr(px(8.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(7.))
            .rounded(px(16.))
            .cursor_pointer()
            .bg(if self.composer.open { FILL_4 } else { FILL_3 })
            .hover(|s| s.bg(FILL_4))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(TEXT)
            .child(icon("plus", 13., TEXT))
            .child("New")
            .child(kbd("N"))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.focus_composer(window, cx)))
    }

    pub(super) fn composer_draft(&self, is_repo: bool, cx: &App) -> Option<TicketDraft> {
        let c = &self.composer;
        let (title, prompt) = split_draft(&c.text.read(cx).value());
        c.picks.values.ready(&title, &prompt, is_repo).then(|| c.picks.values.draft(&title, &prompt))
    }

    pub(super) fn created(&mut self, start: bool, window: &mut Window, cx: &mut Context<Self>) {
        let c = &mut self.composer;
        c.open = false;
        (c.picks.values.priority, c.picks.values.labels) = (0, Vec::new());
        c.text.update(cx, |s, cx| s.set_value("", window, cx));
        self.tab = tab_for_new(self.tab, start);
        self.filters = Default::default();
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        cx.emit(BoardEvent::FocusRoot);
    }

    fn board_composer(&self, hero: bool, cx: &mut Context<Self>) -> Div {
        let c = &self.composer;
        let ready = self.composer_draft(self.side.composer_repo, cx).is_some();
        // The input draws its placeholder in the theme's muted colour, too bright for this field.
        let placeholder =
            c.text.read(cx).value().is_empty().then(|| div().absolute().top(px(8.)).left(px(10.)).text_size(px(15.)).text_color(TEXT_4).child(PLACEHOLDER));
        let field = div()
            .px(px(16.))
            .pt(px(10.))
            .child(flush_textarea(div().relative()).min_h(px(72.)).child(Textarea::new(&c.text).appearance(false).text_size(px(15.))).children(placeholder));
        let head = if hero {
            div().px(px(16.)).pt(px(14.)).text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("What should an agent do?")
        } else {
            let close =
                ui::icon_button_sized("board-composer-x", "x", 24., TEXT_3).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_composer(cx)));
            div()
                .pl(px(16.))
                .pr(px(10.))
                .pt(px(10.))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.5))
                .text_color(TEXT_2)
                .child("New ticket")
                .child(div().flex_1())
                .child(close)
        };
        let chips = [Field::Project, Field::Agent, Field::Priority, Field::Labels, Field::Base].map(|f| self.field_chip(Surface::Composer, f, cx));
        let meter = slot_meter(busy(&self.tickets.tickets), self.tickets.limit);
        let chips = div().px(px(16.)).pt(px(4.)).pb(px(14.)).flex().flex_wrap().items_center().gap(px(6.)).children(chips).child(meter.ml_auto());
        let hint = c.picks.values.hint(self.side.composer_repo, busy(&self.tickets.tickets), self.tickets.limit);
        let spot = div().flex_1().min_w_0().truncate().text_size(px(12.)).text_color(TEXT_3).children(hint);
        let dim = |b: Stateful<Div>| b.when(!ready, |d| d.opacity(0.45).cursor_default());
        let add = dim(sheet_button("board-add", Variant::Secondary, "Add to To do").child(kbd("↵")))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BoardEvent::Create { start: false })));
        let start = dim(sheet_button("board-start", Variant::Primary, "Start").child(start_kbd()))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BoardEvent::Create { start: true })));
        let foot =
            div().pl(px(16.)).pr(px(12.)).py(px(10.)).flex().items_center().gap(px(8.)).border_t_1().border_color(HAIRLINE).child(spot).child(add).child(start);
        ui::sheet(div().w_full().flex().flex_col()).rounded(px(16.)).occlude().child(head).child(field).child(chips).child(foot)
    }

    pub(super) fn board_hero(&self, cx: &mut Context<Self>) -> Div {
        let hint = div()
            .mt(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(5.))
            .text_size(px(12.))
            .text_color(TEXT_3)
            .child("Tickets you add land in To do. Press")
            .child(kbd("N"))
            .child("from anywhere to add one,")
            .child(kbd("⌘↵"))
            .child("to start it right away.");
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.))
            .child(div().w_full().max_w(px(HERO_WIDTH)).flex().flex_col().child(self.board_composer(true, cx)).child(hint))
    }

    /// The New ticket sheet over the board, while it's open.
    pub(super) fn board_composer_sheet(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        self.composer.open.then(|| {
            ui::scrim("board-composer-scrim").on_mouse_down(MouseButton::Left, cx.listener(|this, _: &MouseDownEvent, _, cx| this.close_composer(cx))).child(
                div()
                    .absolute()
                    .top(px(4.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(div().w(px(SHEET_WIDTH)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(self.board_composer(false, cx))),
            )
        })
    }
}

fn sheet_button(id: &'static str, v: Variant, label: &'static str) -> Stateful<Div> {
    ui::button(id, v, None, label).h(px(36.)).px(px(14.)).rounded(px(18.)).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).gap(px(8.))
}

impl Desktop {
    /// Points the composer at the filtered project, or another when its own was removed.
    pub(crate) fn aim_board_composer(&mut self, cx: &mut Context<Self>) {
        let projects = self.board_projects(cx);
        let current = self.project.as_deref().filter(|p| !self.store.is_scratch(p)).map(str::to_string);
        if let Some(folder) = self.board.update(cx, |b, _| b.aim(&projects, current.as_deref())) {
            self.load_ticket_branches(Surface::Composer, folder, cx);
        }
    }

    /// After a refresh a project picked by hand stays, even off the filter; only one that's gone is replaced.
    pub(crate) fn rescue_board_composer(&mut self, cx: &mut Context<Self>) {
        if !self.board_projects(cx).iter().any(|p| p == self.board.read(cx).composer_folder()) {
            self.aim_board_composer(cx);
        }
    }

    pub(super) fn create_ticket(&mut self, start: bool, window: &mut Window, cx: &mut Context<Self>) {
        let is_repo = self.folder_is_repo(self.board.read(cx).composer_folder());
        let Some(draft) = self.board.read(cx).composer_draft(is_repo, cx) else {
            return self.board.update(cx, |b, cx| b.focus_composer(window, cx));
        };
        self.outbox.local.board_save(draft, start);
        self.board.update(cx, |b, cx| b.created(start, window, cx));
        self.board_changed(cx);
        cx.notify();
    }
}
