//! The inspector's Activity view: everything a bot did, newest first, in a virtualized list under day headings, with the
//! run detail over it.

pub(crate) mod logic;

use super::soul::small;
use crate::automations::glyph;
use crate::util::now_ms;
use agents::automations::RunStatus;
use agents::bots::ActivityEntry;
use chrono::Local;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use logic::{Button, Facts, Filter, Item, Open, Tone};
use std::collections::HashMap;
use std::sync::Arc;
use theme::*;
use ui::Variant;

const ROW_H: f32 = 52.;
const OVERDRAW: f32 = 400.;

pub(crate) enum ActivityEvent {
    OpenTicket(String),
    OpenChat(String),
    Undo { bot: String, entry: String },
    RunAgain(String),
    RunNow(String),
    Retry,
}

/// The bot shown and what the view needs of it: its entries (none until the first `bot.activity` for it came), what
/// the Board and git know of its tickets, and how its sessions read.
#[derive(Clone, Default)]
pub(crate) struct Frame {
    pub bot: String,
    pub name: String,
    pub entries: Option<Arc<[ActivityEntry]>>,
    pub facts: HashMap<String, Facts>,
    /// Each session's "Claude Code on This Mac", by agent id.
    pub agents: HashMap<String, String>,
    /// The wake Run now starts from the empty view; none when the bot has no wake.
    pub run_now: Option<String>,
}

pub(crate) struct ActivityView {
    frame: Frame,
    failed: bool,
    filter: Filter,
    menu: bool,
    preview: Option<String>,
    items: Vec<Item>,
    list: ListState,
}

impl EventEmitter<ActivityEvent> for ActivityView {}

impl ActivityView {
    pub(crate) fn new() -> Self {
        Self {
            frame: Frame::default(),
            failed: false,
            filter: Filter::default(),
            menu: false,
            preview: None,
            items: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(OVERDRAW)),
        }
    }

    fn show_bot(&mut self, bot: &str) {
        if self.frame.bot != bot {
            (self.failed, self.filter, self.menu, self.preview) = (false, Filter::default(), false, None);
            self.frame.entries = None;
            self.frame.bot = bot.to_string();
        }
    }

    pub(crate) fn set(&mut self, frame: Frame, cx: &mut Context<Self>) {
        self.show_bot(&frame.bot);
        let same_entries = match (&self.frame.entries, &frame.entries) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        let changed = !same_entries
            || self.frame.facts != frame.facts
            || self.frame.agents != frame.agents
            || self.frame.run_now != frame.run_now
            || self.frame.name != frame.name;
        if !same_entries && frame.entries.is_some() {
            self.failed = false;
        }
        self.frame = frame;
        if !same_entries {
            self.regroup();
        }
        if changed {
            cx.notify();
        }
    }

    fn regroup(&mut self) {
        let entries = self.frame.entries.as_deref().unwrap_or_default();
        self.items = logic::items(entries, self.filter, now_ms(), &Local);
        self.list.reset(self.items.len());
        if let Some(open) = &self.preview
            && !entries.iter().any(|e| &e.id == open)
        {
            self.preview = None;
        }
    }

    /// A refusal can land before the view's first paint of its bot, so it names the bot to keep `set` from clearing it.
    pub(crate) fn fail(&mut self, bot: &str, cx: &mut Context<Self>) {
        self.show_bot(bot);
        self.failed = true;
        cx.notify();
    }

    pub(crate) fn menu_open(&self) -> bool {
        self.menu
    }

    pub(crate) fn capture_menu(&mut self, cx: &mut Context<Self>) {
        self.menu = true;
        cx.notify();
    }

    pub(crate) fn capture_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.pick(filter, cx);
    }

    pub(crate) fn capture_preview(&mut self, entry: &str, cx: &mut Context<Self>) {
        self.preview = Some(entry.to_string());
        cx.notify();
    }

    pub(crate) fn shut_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu {
            self.menu = false;
            cx.notify();
        }
    }

    fn pick(&mut self, filter: Filter, cx: &mut Context<Self>) {
        (self.filter, self.menu) = (filter, false);
        self.regroup();
        cx.notify();
    }

    fn entries(&self) -> &[ActivityEntry] {
        self.frame.entries.as_deref().unwrap_or_default()
    }

    fn previewed(&self) -> Option<&ActivityEntry> {
        let id = self.preview.as_deref()?;
        self.entries().iter().find(|e| e.id == id)
    }

    fn open(&mut self, open: Open, cx: &mut Context<Self>) {
        match open {
            Open::Ticket(id) => cx.emit(ActivityEvent::OpenTicket(id)),
            Open::Run(id) => self.preview = Some(id),
        }
        cx.notify();
    }

    fn press(&mut self, e: &ActivityEntry, button: Button, cx: &mut Context<Self>) {
        match button {
            Button::Undo => cx.emit(ActivityEvent::Undo { bot: self.frame.bot.clone(), entry: e.undo.clone() }),
            Button::RunAgain => cx.emit(ActivityEvent::RunAgain(e.automation_id.clone())),
        }
    }

    fn filter_strip(&self, cx: &mut Context<Self>) -> Div {
        let open = self.menu;
        let trigger = ui::popover_trigger(
            div()
                .id("activity-filter")
                .h(px(26.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(5.))
                .rounded(px(13.))
                .cursor_pointer()
                .text_size(px(12.5))
                .text_color(TEXT_2)
                .when(open || self.filter != Filter::Everything, |d| d.bg(FILL_3).text_color(TEXT))
                .hover(|s| s.bg(FILL_2))
                .child(icon("filter", 13., TEXT_2))
                .child(if self.filter == Filter::Everything { "Filter" } else { self.filter.label() })
                .child(icon("chevron-down", 10., TEXT_3)),
            open,
            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.menu = true;
                cx.notify();
            }),
        );
        let menu = open.then(|| {
            let counts = logic::counts(self.entries());
            let rows = Filter::ALL.into_iter().zip(counts).enumerate().map(|(i, (f, n))| {
                let row = ui::menu_pick(("activity-filter-row", i), div(), f.label(), f == self.filter)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick(f, cx)));
                let row = if f == Filter::Attention { row } else { row.child(div().text_size(px(12.)).text_color(TEXT_3).child(n.to_string())) };
                div().flex().flex_col().when(f == Filter::Attention, |d| d.child(ui::menu_divider())).child(row)
            });
            let list = ui::pop(div().occlude().w(px(244.)).p(px(4.)).rounded(px(R_POPOVER)).flex().flex_col()).children(rows).on_mouse_down_out(cx.listener(
                |this, _: &MouseDownEvent, _, cx| {
                    this.menu = false;
                    cx.notify();
                },
            ));
            ui::dropdown_right(30., ui::menu_in("activity-filter-in", list))
        });
        div().h(px(40.)).flex_none().px(px(12.)).flex().items_center().justify_end().child(div().relative().child(trigger).children(menu))
    }

    fn day(label: String, ix: usize) -> AnyElement {
        div()
            .id(("activity-day", ix))
            .h(px(32.))
            .px(px(16.))
            .flex()
            .flex_none()
            .items_end()
            .pb(px(4.))
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(TEXT_3)
            .child(label)
            .into_any_element()
    }

    fn row(&self, ix: usize, entry: usize, cx: &mut Context<Self>) -> AnyElement {
        let e = &self.entries()[entry];
        let facts = self.frame.facts.get(&e.ticket_id).cloned().unwrap_or_default();
        let meta = logic::meta(e, &facts);
        let open = logic::open(e);
        let button = logic::button(e);
        let selected = self.preview.as_deref() == Some(e.id.as_str());
        let tone = tone_color(meta.tone);
        let when = logic::when(e.at, now_ms(), &Local);
        let title = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(13.))
            .line_height(px(17.))
            .text_color(TEXT)
            .when(e.kind == "ticket" && e.number > 0, |d| {
                d.child(div().flex_none().font_family(MONO).text_size(px(12.)).text_color(TEXT_2).child(format!("#{}", e.number)))
            })
            .child(div().min_w_0().truncate().child(e.title.clone()));
        let more = open.clone().map(|open| {
            div()
                .id(("activity-more", ix))
                .absolute()
                .top_0()
                .right_0()
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(9.))
                .cursor_pointer()
                .invisible()
                .group_hover("activity-row", |s| s.visible())
                .hover(|s| s.bg(FILL_3))
                .tooltip(move |window, cx| Tooltip::new("More").build(window, cx))
                .child(icon("more", 14., TEXT_2))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open(open.clone(), cx)))
        });
        let time = div()
            .relative()
            .flex_none()
            .h(px(17.))
            .min_w(px(36.))
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(TEXT_3)
                    .text_right()
                    .when(more.is_some(), |d| d.group_hover("activity-row", |s| s.invisible()))
                    .child(when),
            )
            .children(more);
        let diff = meta.diff.map(|(a, d)| div().flex_none().child(ui::diffstat(a, d)));
        let meta_line = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(TEXT_3)
                    .child(div().flex_none().text_color(tone).child(meta.word))
                    .child(div().truncate().child(meta.rest)),
            )
            .children(diff);
        let button = button.map(|b| {
            let e = e.clone();
            let variant = if b == Button::RunAgain { Variant::Secondary } else { Variant::Ghost };
            div().flex_none().my(px(-3.)).child(small(("activity-button", ix), variant, b.label()).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.press(&e, b, cx);
            })))
        });
        let lead = div().size(px(14.)).flex_none().flex().items_center().justify_center().child(lead(e, meta.tone, ix));
        div()
            .id(("activity-row", ix))
            .group("activity-row")
            .h(px(ROW_H))
            .w_full()
            .flex_none()
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(10.))
            .when(selected, |d| d.bg(FILL_2))
            .when(!selected, |d| d.hover(|s| s.bg(FILL_1)))
            .child(lead)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().flex().items_center().gap(px(8.)).child(title).child(time))
                    .child(div().h(px(20.)).flex().items_center().gap(px(8.)).child(meta_line).children(button)),
            )
            .when_some(open, |d, open| d.cursor_pointer().on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open(open.clone(), cx))))
            .into_any_element()
    }

    fn detail(&self, e: &ActivityEntry, cx: &mut Context<Self>) -> Stateful<Div> {
        let meta = logic::meta(e, &Facts::default());
        let agent = self.frame.agents.get(&e.agent_id).map(String::as_str);
        let close = detail_icon("activity-detail-close", "x", "Close preview")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| (this.preview = None, cx.notify()).1));
        let head = div()
            .h(px(44.))
            .flex_none()
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_b(px(0.5))
            .border_color(HAIRLINE)
            .child(div().size(px(14.)).flex().flex_none().items_center().justify_center().child(lead(e, meta.tone, usize::MAX)))
            .child(
                div().flex_1().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(logic::run_title(e.at, &Local)),
            )
            .child(close);
        let line = logic::run_line(e, agent);
        let word = meta.word;
        let rest = line.strip_prefix(word).unwrap_or(&line).to_string();
        let open_chat = chat_button(e, agent, cx);
        let body = div()
            .flex_1()
            .min_h_0()
            .px(px(16.))
            .py(px(14.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .text_size(px(12.5))
                    .line_height(px(18.))
                    .text_color(TEXT_2)
                    .child(div().flex_none().text_color(tone_color(meta.tone)).child(word))
                    .child(div().min_w_0().child(rest)),
            )
            .child(div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT).child(e.title.clone()))
            .child(div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_3).child("What it found and its steps aren't recorded."))
            .children(open_chat);
        div().id("activity-detail").absolute().top_0().left_0().size_full().bg(POPOVER).occlude().flex().flex_col().child(head).child(body)
    }
}

fn chat_button(e: &ActivityEntry, agent: Option<&str>, cx: &mut Context<ActivityView>) -> Option<Div> {
    agent?;
    let id = e.agent_id.clone();
    Some(
        div().flex().child(
            small("activity-detail-open", Variant::Secondary, "Open in chat")
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(ActivityEvent::OpenChat(id.clone())))),
        ),
    )
}

fn detail_icon(id: &'static str, name: &str, tip: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|s| s.bg(FILL_2))
        .active(|s| s.bg(FILL_4))
        .child(icon(name, 16., TEXT_2))
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
}

fn tone_color(tone: Tone) -> Token {
    match tone {
        Tone::Working => WORKING,
        Tone::Needs => WAITING_TEXT,
        Tone::Failed => FAILED_TEXT,
        Tone::Done => SUCCESS_TEXT,
        Tone::Review => TEXT_2,
        Tone::Merged => MERGED,
        Tone::Quiet => TEXT_3,
    }
}

/// The row's leading mark: a memory change's line icon, else the state's status mark.
fn lead(e: &ActivityEntry, tone: Tone, ix: usize) -> AnyElement {
    if e.kind == "memory" {
        return icon("memory-stick", 14., TEXT_2).into_any_element();
    }
    let id = ("activity-glyph", ix);
    match tone {
        Tone::Working => glyph::glyph(RunStatus::Running, 14., id),
        Tone::Needs => glyph::glyph(RunStatus::Waiting, 14., id),
        Tone::Failed => glyph::glyph(RunStatus::Failed, 14., id),
        Tone::Done => glyph::glyph(RunStatus::Succeeded, 14., id),
        Tone::Review => ui::dot(8., TEXT_2).into_any_element(),
        Tone::Merged => ui::dot(8., MERGED).into_any_element(),
        Tone::Quiet => div().size(px(8.)).rounded(px(4.)).shadow(vec![ui::ring(TEXT_4, 1.25)]).into_any_element(),
    }
}

fn message(title: &'static str, text: String, note: Option<String>, button: Option<Stateful<Div>>) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .p(px(24.))
        .text_center()
        .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(title))
        .child(div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT_2).child(text))
        .children(note.map(|n| div().text_size(px(12.)).font_family(MONO).text_color(TEXT_3).child(n)))
        .children(button.map(|b| div().mt(px(4.)).child(b)))
}

fn skeleton() -> Div {
    let bar = super::list::skeleton_bar;
    let row = |a: f32, b: f32| {
        div()
            .h(px(ROW_H))
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().size(px(14.)).flex_none().rounded(px(7.)).bg(FILL_3))
            .child(div().flex_1().flex().flex_col().gap(px(8.)).child(bar(a, 10.)).child(bar(b, 9.)))
    };
    div()
        .flex_1()
        .pt(px(8.))
        .flex()
        .flex_col()
        .child(div().h(px(32.)).px(px(16.)).flex().items_center().child(bar(0.12, 10.)))
        .child(row(0.44, 0.62))
        .child(row(0.56, 0.4))
        .child(row(0.36, 0.52))
}

impl Render for ActivityView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().size_full().relative().flex().flex_col();
        if self.failed {
            let retry = small("activity-retry", Variant::Secondary, "Try again").on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.failed = false;
                cx.emit(ActivityEvent::Retry);
                cx.notify();
            }));
            return root.child(message("Couldn't load activity", "Nothing is lost, and wakes still run.".into(), None, Some(retry)));
        }
        if self.frame.entries.is_none() {
            return root.child(skeleton());
        }
        if self.entries().is_empty() {
            let run = self.frame.run_now.clone().map(|id| {
                small("activity-run-now", Variant::Secondary, "Run now")
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(ActivityEvent::RunNow(id.clone()))))
            });
            let text = format!("{}'s runs, the tickets it files, handoffs and memory changes show up here.", self.frame.name);
            return root.child(message("Nothing yet", text, None, run));
        }
        let rows = list(
            self.list.clone(),
            cx.processor(|this, ix, _, cx| match this.items.get(ix).cloned() {
                Some(Item::Day(label)) => Self::day(label, ix),
                Some(Item::Entry(i)) => this.row(ix, i, cx),
                None => div().into_any_element(),
            }),
        )
        .size_full();
        let body = if self.items.is_empty() {
            message("Nothing here", "No entry matches this filter.".into(), None, None).into_any_element()
        } else {
            rows.into_any_element()
        };
        let detail = self.previewed().cloned().map(|e| self.detail(&e, cx));
        root.child(self.filter_strip(cx)).child(div().relative().flex_1().min_h_0().child(body).vertical_scrollbar(&self.list)).children(detail)
    }
}

impl crate::desktop::Desktop {
    pub(super) fn activity_frame(&self, bot: &agents::bots::BotInfo) -> Frame {
        let entries = self.agents.bots.activity.get(&bot.id).cloned();
        let mut facts = HashMap::new();
        let mut agents = HashMap::new();
        for e in entries.iter().flat_map(|e| e.iter()) {
            if e.kind == "ticket" {
                let Some(t) = self.ticket(&e.ticket_id) else { continue };
                let diff = self.repos.get(&t.worktree).filter(|r| !r.files.is_empty()).map(|r| r.totals());
                facts.insert(e.ticket_id.clone(), Facts { project: self.repo_name(&t.folder), pr: self.prs.get(&t.worktree).map(|pr| pr.number), diff });
            } else if let Some(a) = self.agents.get(&e.agent_id) {
                agents.insert(e.agent_id.clone(), format!("{} on {}", theme::provider_name(&a.provider), channel::this_machine!()));
            }
        }
        let run_now = self.agents.automations.items.iter().find(|a| a.bot_id == bot.id).map(|a| a.id.clone());
        Frame { bot: bot.id.clone(), name: bot.name.clone(), entries, facts, agents, run_now }
    }
}
