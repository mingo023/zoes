//! The bot list in the sidebar column while Bots is open: a 60px row per bot with its face, name and one status line.

use super::status::{self, Line, Tone};
use crate::desktop::Desktop;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::Face;

#[derive(Clone, PartialEq)]
pub(crate) struct Row {
    pub id: String,
    pub name: String,
    pub face: Face,
    pub paused: bool,
    pub line: Line,
}

/// The plain data `Desktop` hands the list each frame.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Frame {
    pub rows: Vec<Row>,
    pub selected: Option<String>,
    pub listed: bool,
    pub washed: bool,
}

pub(crate) enum BotListEvent {
    Select(String),
    New,
}

#[derive(Default)]
pub(crate) struct BotList {
    frame: Frame,
}

impl EventEmitter<BotListEvent> for BotList {}

impl BotList {
    pub(crate) fn set(&mut self, frame: Frame, cx: &mut Context<Self>) {
        if self.frame != frame {
            self.frame = frame;
            crate::region::notify_after_draw(cx);
        }
    }
}

pub(crate) fn word_color(tone: Tone) -> Token {
    match tone {
        Tone::Waiting => WAITING_TEXT,
        Tone::Working => WORKING,
        Tone::Failed => FAILED,
        Tone::Quiet => TEXT_2,
        Tone::Paused => TEXT_3,
    }
}

fn row(r: &Row, selected: bool, cx: &mut Context<BotList>) -> Stateful<Div> {
    let id = r.id.clone();
    let bold = r.line.waiting() && !selected;
    div()
        .id(SharedString::from(format!("bot-row-{}", r.id)))
        .w_full()
        .h(px(60.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(10.))
        .rounded(px(10.))
        .cursor_pointer()
        .when(selected, |d| d.bg(FILL_3))
        .when(!selected, |d| d.hover(|s| s.bg(FILL_2)))
        .active(|s| s.bg(FILL_4))
        .child(ui::bot_face(r.face, 36., r.line.light, r.paused))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(19.))
                        .font_weight(if bold { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(TEXT)
                        .truncate()
                        .child(r.name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .text_size(px(12.5))
                        .line_height(px(17.))
                        .text_color(TEXT_2)
                        .truncate()
                        .child(div().flex_none().text_color(word_color(r.line.tone)).child(r.line.word.clone()))
                        .child(r.line.rest.clone()),
                ),
        )
        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(BotListEvent::Select(id.clone()))))
}

pub(super) fn skeleton_bar(w: f32, h: f32) -> Div {
    div().h(px(h)).w(relative(w)).rounded(px(6.)).bg(FILL_3)
}

fn skeleton() -> Div {
    let bar = skeleton_bar;
    div()
        .h(px(60.))
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(10.))
        .child(div().size(px(36.)).rounded(px(14.)).bg(FILL_3))
        .child(div().flex_1().flex().flex_col().gap(px(8.)).child(bar(0.64, 11.)).child(bar(0.44, 9.)))
}

impl Render for BotList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let new = ui::icon_button_sized("bot-list-new", "plus", 28., TEXT_2)
            .tooltip(|window, cx| Tooltip::new("New bot  ⌥⌘B").build(window, cx))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(BotListEvent::New)));
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .pl(px(10.))
            .pr(px(2.))
            .pb(px(10.))
            .child(div().flex_1().text_size(px(17.)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child("Bots"))
            .child(new);
        let f = &self.frame;
        let body = if !f.listed {
            div().flex().flex_col().children((0..3).map(|_| skeleton()))
        } else if f.rows.is_empty() {
            div()
                .px(px(10.))
                .py(px(4.))
                .text_size(px(12.5))
                .line_height(px(18.))
                .text_color(TEXT_2)
                .child("No bots yet. A bot does a repeating job and remembers how you like it done.")
        } else {
            let selected = f.selected.clone();
            let rows: Vec<Stateful<Div>> = f.rows.iter().map(|r| row(r, selected.as_deref() == Some(r.id.as_str()), cx)).collect();
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().px(px(10.)).pt(px(2.)).pb(px(4.)).text_size(px(12.)).line_height(px(16.)).text_color(TEXT_2).child("This Mac"))
                .children(rows)
        };
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .when(!f.washed, |d| d.bg(nav_fill()))
            .pt(px(6.))
            .child(div().px(px(6.)).child(head))
            .child(div().id("bot-list-scroll").flex_1().min_h_0().overflow_y_scroll().pl(px(6.)).pr(px(8.)).pb(px(10.)).child(body))
            .child(div().absolute().top_0().bottom_0().right_0().w(px(0.5)).bg(SEPARATOR))
    }
}

impl Desktop {
    pub(crate) fn sync_bot_list(&self, cx: &mut Context<Self>) {
        let roster = &self.agents.bots;
        let now = crate::util::now_ms() / 60_000 * 60_000;
        let rows = roster
            .bots
            .iter()
            .map(|b| Row {
                id: b.id.clone(),
                name: b.name.clone(),
                face: Face::decode(&b.avatar),
                paused: b.paused,
                line: status::line(b, &self.agents.list, &self.agents.pending, now),
            })
            .collect();
        let frame = Frame { rows, selected: self.shown_bot().map(|b| b.id), listed: roster.listed, washed: self.wash().is_some() };
        self.bot_screens.list.update(cx, |l, cx| l.set(frame, cx));
    }
}
