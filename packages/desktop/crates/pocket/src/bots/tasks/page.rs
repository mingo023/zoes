//! One task's page: its bar, then every block of it in one list, over the footer.

use super::arrivals::STEPS;
use super::blocks::{self, Block, Section};
use super::ids;
use super::logic::{self, Way};
use super::{Enter, Menu};
use crate::desktop::Desktop;
use crate::modals::focus::{filled_stop, mark, stop};
use crate::region;
use crate::sidebar::rail::tipped;
use crate::util::now_ms;
use agents::bots::work::{Part, WorkCache, WorkNote, WorkRow, WorkTask};
use gpui_kit::base::text::TextView;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::{Duration, Instant};
use theme::*;
use ui::{Look, Mood, Variant};

/// From this content width the first image stands beside the summary.
const BESIDE: f32 = 700.;
/// The height of a row in the menu of rounds.
const ROUND: f32 = 48.;
const HANDS_IN: Duration = Duration::from_millis(250);
const RETURNS: Duration = Duration::from_millis(160);

pub(crate) fn note(text: impl Into<SharedString>) -> Div {
    div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT_2).child(text.into())
}

/// A box to write in, `least` high when empty. The text area brings the inset, 10 by 8.
pub(super) fn text_box(input: &Entity<TextareaState>, least: f32, ring: BoxShadow) -> Div {
    let text = Textarea::new(input).appearance(false).items_start().text_size(px(14.)).line_height(px(21.)).text_color(TEXT);
    div().min_h(px(least)).flex().rounded(px(8.)).bg(SURFACE_SOLID).shadow(vec![ring]).child(text)
}

/// Metadata: 12 on 17.
pub(crate) fn meta(text: impl Into<SharedString>) -> Div {
    div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(text.into())
}

pub(super) fn chip(text: impl Into<SharedString>) -> Div {
    div().text_size(px(12.)).line_height(px(17.)).font_weight(FontWeight::MEDIUM).text_color(TEXT_2).child(text.into())
}

/// A small pressable run of text in a line of metadata.
pub(super) fn link_row(id: impl Into<ElementId>) -> Stateful<Div> {
    stop(div().id(id).h(px(22.)).px(px(4.)).mx(px(-4.)).flex().flex_none().items_center().gap(px(5.)).rounded(px(6.)).cursor_pointer().hover(|s| s.bg(FILL_2)))
}

pub(crate) fn small(id: impl Into<ElementId>, v: Variant, icon: Option<&str>, label: impl IntoElement) -> Stateful<Div> {
    let b = ui::button(id, v, icon, label).h(px(26.)).px(px(10.)).rounded(px(13.)).gap(px(5.));
    if matches!(v, Variant::Primary | Variant::Danger) { filled_stop(b) } else { stop(b) }
}

/// A dimmed button that takes no press.
pub(crate) fn off(b: Stateful<Div>) -> Stateful<Div> {
    b.tab_stop(false).opacity(0.45).cursor_default().child(mark("disabled"))
}

/// What couldn't be read, pocketd's own words, and Retry beside them.
pub(super) fn retry_row(id: &'static str, said: &str, why: &str, part: Part, cx: &mut Context<Desktop>) -> Div {
    let (said, why) = logic::failure(said, why);
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .child(note(said).text_color(TEXT_BODY))
        .children(why.map(note))
        .child(small(id, Variant::Secondary, None, "Retry").on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.retry_part(part.clone(), cx))))
}

/// Plain text the owner can select.
fn selectable(id: &'static str, text: String) -> impl IntoElement {
    let text = SharedString::from(text);
    let styled = StyledText::new(text.clone());
    crate::chat::selectable::selectable(id, text, styled.layout().clone(), styled)
}

/// The bot's or the owner's words, Markdown and all.
pub(super) fn prose(id: impl Into<SharedString>, text: &str) -> Div {
    words(id, text, 14.).line_height(px(21.)).text_color(TEXT_BODY)
}

fn words(id: impl Into<SharedString>, text: &str, size: f32) -> Div {
    let text =
        TextView::markdown(id.into(), text.to_owned()).style(crate::chat::markdown::style()).selectable(true).scrollable(false).w_full().text_size(px(size));
    div().w_full().max_w(px(640.)).child(text)
}

pub(super) fn heading(text: impl Into<SharedString>) -> Div {
    div().flex_none().text_size(px(15.)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(text.into())
}

fn title_row(title: Section) -> Div {
    div().pt(px(16.)).pb(px(8.)).flex().flex_wrap().items_center().gap(px(8.)).child(heading(title.title()))
}

/// A bordered box that asks something of the owner.
pub(super) fn well() -> Div {
    div().mt(px(8.)).mb(px(12.)).p(px(14.)).flex().flex_col().gap(px(8.)).rounded(px(8.)).border_1().border_color(SEPARATOR).bg(FILL_1)
}

pub(crate) fn state_tag(state: &str) -> Div {
    let look = logic::look(state);
    div()
        .h(px(21.))
        .px(px(7.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .rounded(px(5.))
        .bg(Hsla::from(look.color).opacity(0.11))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(TEXT)
        .child(icon(look.icon, 13., look.color))
        .child(logic::word(state).to_string())
}

/// `at` on this computer's clock: "14:05", with the day when it isn't today.
pub(crate) fn clock(at: i64) -> String {
    let local = |ms: i64| chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local));
    let (Some(t), Some(now)) = (local(at), local(now_ms())) else { return String::new() };
    t.format(if t.date_naive() == now.date_naive() { "%H:%M" } else { "%-d %b, %H:%M" }).to_string()
}

impl Desktop {
    pub(crate) fn bot_named(&self, id: &str) -> (String, Look) {
        self.agents.bots.bot(id).map_or_else(|| (id.to_string(), Look::decode("")), |b| (b.name.clone(), Look::decode(&b.avatar)))
    }

    /// The computer a task runs on, as the owner knows it.
    pub(crate) fn task_machine(&self, host: &str) -> String {
        if host.is_empty() {
            return channel::this_machine!().to_string();
        }
        let named = self.agents.work.heard.get(host).map(|h| h.name.clone());
        named.filter(|n| !n.is_empty()).unwrap_or_else(|| self.host_name(host))
    }

    /// "Mira · Store · Studio".
    pub(super) fn task_place(&self, row: &WorkRow) -> String {
        let parts = [self.bot_named(&row.bot_id).0, row.project_name.clone(), self.task_machine(&row.host)];
        parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
    }

    /// How wide the paper is, in a page as wide as last laid out.
    pub(super) fn paper_width(&self) -> f32 {
        let t = &self.bot_screens.tasks;
        let page = t.width.get();
        if self.bots_narrow() { page - 16. } else { page - logic::list_width(page) - 8. }
    }

    /// The reading column, centred and inset as the page's width asks.
    pub(super) fn column(&self) -> Div {
        div().w_full().max_w(px(880.)).mx_auto().px(px(logic::inset(self.bot_screens.tasks.width.get())))
    }

    /// The width the page's blocks are drawn at.
    pub(super) fn content_width(&self) -> f32 {
        self.paper_width().min(880.) - 2. * logic::inset(self.bot_screens.tasks.width.get())
    }

    /// `body` coming in as the task it is of was opened.
    fn entering(&self, body: Div, cx: &App) -> AnyElement {
        let reader = &self.bot_screens.tasks.reader;
        let Some((how, _)) = reader.entered.filter(|(how, at)| at.elapsed() < how.time() && !cx.reduce_motion()) else { return body.into_any_element() };
        let x = if how == Enter::Slide { 6. } else { 0. };
        body.with_animation(("task-in", reader.entries), Animation::new(how.time()).with_easing(ease_out_quint()), move |d, t| {
            d.opacity(t).left(px(x * (1. - t)))
        })
        .into_any_element()
    }

    /// The bar and the page under it.
    pub(super) fn task_paper(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ready_questions(window, cx);
        self.note_answers();
        let t = &mut self.bot_screens.tasks;
        if let Some(key) = &t.picked
            && let Some(page) = self.agents.work.tasks.get(key).and_then(|c| c.page.as_ref())
        {
            t.reader.arrivals.look(key, page, Instant::now());
        }
        let Some((_, cache)) = self.picked_task() else {
            let rest = div().relative().flex_1().min_h_0().child(self.nothing_open(cx));
            let back = self.queue_button(cx).or_else(|| self.origin_button(cx));
            let bar = back.map(|b| self.column().h(px(48.)).flex().flex_none().items_center().child(b));
            return div().size_full().flex().flex_col().children(bar).child(self.entering(rest, cx)).into_any_element();
        };
        let Some(row) = cache.page.as_ref().map(|p| p.row.clone()).or_else(|| cache.row.clone()) else {
            return self.task_unread(cx).into_any_element();
        };
        let read = cache.page.is_some() && !cache.gone;
        let of = ids::task("task-page", &row);
        let bar = self.task_bar(&row, window, cx);
        let body = if !read { self.task_unread(cx).into_any_element() } else { self.task_blocks(cx).into_any_element() };
        let body = self.entering(div().relative().flex_1().min_h_0().flex().flex_col().child(body), cx);
        div()
            .id(of)
            .size_full()
            .flex()
            .flex_col()
            .child(div().id("task-header").w_full().flex_none().child(bar))
            .child(div().id("task-body").relative().w_full().flex_1().min_h_0().flex().flex_col().child(body))
            .into_any_element()
    }

    fn task_blocks(&mut self, cx: &mut Context<Self>) -> Div {
        let state = self.bot_screens.tasks.reader.list.clone();
        let rows = list(
            state.clone(),
            cx.processor(|this: &mut Desktop, ix: usize, _, cx| {
                let block = this.bot_screens.tasks.reader.blocks.get(ix).cloned();
                if let Some(Block::Ask(i)) = block {
                    let ask = this.picked_task().and_then(|(k, t)| Some((k.bot.clone(), t.page.as_ref()?.asks.get(i)?.clone())));
                    let drawn = ask.map(|(bot, ask)| this.ask_box(&bot, &ask, cx));
                    let names = this.picked_task().map(|(_, t)| ids::scopes(t, &Block::Ask(i))).unwrap_or_default();
                    return ids::under(names, this.column().children(drawn));
                }
                match (block, this.picked_task()) {
                    (Some(block), Some((_, cache))) => {
                        let drawn = this.task_block(cache, &block, cx);
                        ids::under(ids::scopes(cache, &block), this.column().child(drawn))
                    }
                    _ => Empty.into_any_element(),
                }
            }),
        )
        .size_full();
        let unchanged = self.picked_task().and_then(|(_, t)| t.changes.as_ref()).is_some_and(|c| c.branches.iter().all(|b| b.files.is_empty()));
        let marker = unchanged.then(|| div().id("task-no-changes").absolute().size(px(1.)));
        div().relative().size_full().child(rows).children(marker).vertical_scrollbar(&state)
    }

    fn task_block(&self, t: &WorkCache, block: &Block, cx: &mut Context<Self>) -> Div {
        let Some(page) = &t.page else { return div() };
        let width = self.paper_width();
        match block {
            Block::Copy => self.copy_note(page, cx),
            Block::Title => div().pt(px(8.)).pb(px(8.)).child(
                div()
                    .text_size(px(logic::title_size(self.bot_screens.tasks.width.get())))
                    .line_height(relative(1.2))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(TEXT)
                    .child(selectable("task-title", page.row.title.clone())),
            ),
            Block::Byline => self.byline(page, width, cx),
            Block::Request => request(page),
            Block::PastRound(n) => div().pb(px(12.)).child(note(format!("Viewing round {n}")).text_color(TEXT_BODY)),
            Block::NoRound(reading) => {
                let (id, said) = if *reading { ("task-round-loading", "Loading round…") } else { ("task-round-gone", "This round is unavailable.") };
                div().pb(px(12.)).child(note(said).id(id))
            }
            Block::Queue => self.queue_box(page, cx),
            Block::Ask(_) => div(),
            Block::Trouble => self.trouble(page),
            Block::Live => self.live(page, cx),
            Block::Feedback(i, id) => self.feedback(t, *i, id),
            Block::FeedbackNote(i, n) => {
                let Some(c) = t.comments.get(*i) else { return div() };
                c.notes.get(*n).map_or_else(div, |note| line_note(format!("task-feedback-note-{n}"), note))
            }
            Block::FeedbackResent => div().pb(px(12.)).child(note("Retry sends this feedback again.")),
            Block::FeedbackWait => section().child(note("Loading feedback…").id("task-section-feedback-loading")),
            Block::FeedbackFailed => {
                let again = small("task-feedback-reload", Variant::Secondary, None, "Try again");
                let again = again.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.retry_part(Part::Comments, cx)));
                section().child(div().flex().flex_wrap().items_center().gap(px(8.)).child(note("Couldn’t load your feedback.")).child(again))
            }
            Block::Unsent => {
                let draft = self.bot_screens.tasks.picked.as_ref().map(|k| self.task_draft(k)).unwrap_or_default();
                let text = (!draft.back.trim().is_empty()).then(|| div().child(selectable("task-unsent-text", draft.back.clone())));
                section().child(chip("Unsent feedback")).children(text.map(|d| d.text_size(px(14.)).line_height(px(21.)).text_color(TEXT_BODY)))
            }
            Block::UnsentNote(i) => {
                let draft = self.bot_screens.tasks.picked.as_ref().map(|k| self.task_draft(k)).unwrap_or_default();
                let written = draft.notes.get(*i).map(|n| {
                    let mut note = n.note.clone();
                    note.text = n.typed.clone().unwrap_or(note.text);
                    note
                });
                written.map_or_else(div, |n| line_note(format!("task-unsent-note-{i}"), &n))
            }
            Block::Decided => decided(page),
            Block::LastHandin => div().pt(px(8.)).pb(px(8.)).child(heading(format!("Last hand-in · Round {}", page.handin.as_ref().map_or(1, |h| h.round)))),
            Block::Outcome => self.outcome(t, page, cx),
            Block::Section(s) => {
                let row = title_row(*s);
                match s {
                    Section::Changes => self.changes_head(row, t, cx),
                    Section::Checks => row.child(meta(page.handin.as_ref().map_or(0, |h| h.checks.len()).to_string()).id("task-checks-count")),
                    Section::Runs => row.child(meta(logic::totals(&page.totals))),
                    _ => row,
                }
            }
            Block::ChangesNote(text) => {
                let id = match *text {
                    blocks::DIFF_GONE => "task-diff-gone",
                    blocks::LOADING => "task-section-changes-loading",
                    blocks::REWRITTEN => "task-history-rewritten",
                    _ => "task-changes-note",
                };
                div().pb(px(6.)).child(note(*text).id(id))
            }
            Block::Failed(part) => {
                let (id, said) = match part {
                    Part::Page if t.round > 0 => ("task-round-retry", "Couldn’t load this round."),
                    Part::Page => ("task-page-retry", "Couldn’t load this task."),
                    Part::Changes => ("task-changes-retry", "Couldn’t load the changes."),
                    Part::Activity => ("task-activity-retry", "Couldn’t load the activity."),
                    _ => ("task-comments-retry", "Couldn’t load the comments."),
                };
                let why = t.failed.get(part).map(|f| f.message.clone()).unwrap_or_default();
                div().pb(px(8.)).child(retry_row(id, said, &why, part.clone(), cx))
            }
            Block::Branch(b) => self.branch_row(t, *b, cx),
            Block::Commit(b, i) => self.commit_row(t, *b, *i),
            Block::PrRun(b, i) => self.pr_run_row(t, *b, *i),
            Block::File(b, i) => self.file_row(t, *b, *i, false, width, cx),
            Block::Uncommitted(_) => super::changes::uncommitted(),
            Block::Loose(b, i) => self.file_row(t, *b, *i, true, width, cx),
            Block::Diff(key) => self.diff_block(t, key, width, cx),
            Block::More => div().pb(px(6.)).child(note("Showing the first 2,000 files.")),
            Block::Check(i, first) => self.check_row(page, *i, *first, width, cx),
            Block::Passes(n) => {
                let key = self.bot_screens.tasks.picked.as_ref();
                let open = key.is_some_and(|k| self.bot_screens.tasks.reader.view(k).open.contains(&blocks::Fold::Passes));
                let label = if open { "Hide passed checks".to_string() } else { format!("Show {}", crate::util::plural(*n, "passed check", "passed checks")) };
                let row = link_row("task-passes").text_size(px(13.)).text_color(TEXT_BODY).child(label).child(ui::disclosure(open, 12., TEXT_2));
                div().py(px(4.)).flex().child(row.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.fold_task(blocks::Fold::Passes, cx))))
            }
            Block::Proof(i) => self.proof_block(t, page, *i, cx),
            Block::Decision(i) => super::evidence::point(page.handin.as_ref().and_then(|h| h.decisions.get(*i)), format!("task-decision-{i}")),
            Block::Opinion(i) => self.opinion_state(t, page, *i, cx),
            Block::Finding(i) => self.opinion_row(t, page, *i, cx),
            Block::Run(i) => self.run_row(page, *i, cx),
            Block::Older(part) => {
                let part = part.clone();
                div().pb(px(8.)).child(small("task-older", Variant::Ghost, None, "Show older").on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(key) = this.bot_screens.tasks.picked.clone() {
                        this.agents.work.older(&this.outbox.local, &key, part.clone());
                        cx.notify();
                    }
                })))
            }
            Block::Event(i, _) => self.event_row(t, *i, cx),
            Block::Comment(i, _) => self.comment_row(t, *i, cx),
            Block::Memory(i) => self.memory_row(page, *i, cx),
            Block::Remembered(_) => remembered(&page.row.bot_id, cx),
            Block::End => div().h(px(32.)),
        }
    }

    /// Who the task is with, its round, and the steps to its neighbours.
    fn task_bar(&self, row: &WorkRow, window: &Window, cx: &mut Context<Self>) -> Div {
        let (name, look) = self.bot_named(&row.bot_id);
        let paper = self.paper_width();
        let place = [row.project_name.clone(), self.task_machine(&row.host)].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("  ·  ");
        let tiny = paper < 400.;
        let short = paper < 276.;
        let bot = row.bot_id.clone();
        let whole = if tiny { format!("{name} · {place}") } else { "Open chat".into() };
        let owner = tipped(div().id("task-owner"), whole)
            .h(px(32.))
            .px(px(4.))
            .ml(px(-4.))
            .min_w_0()
            .flex()
            .flex_none()
            .max_w(relative(0.42))
            .items_center()
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_2))
            .child(ui::mascot(look, 26., Mood::Idle))
            .when(!tiny, |d| d.child(div().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(name)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_bot(&bot, window, cx)));
        let rows = &self.bot_screens.tasks.rows;
        let at = self.bot_screens.tasks.picked.as_ref();
        let step = |id, glyph, tip: &str, forward: bool, cx: &mut Context<Self>| {
            let button = stop(ui::icon_button(id, glyph));
            match logic::beside(rows, at, forward) {
                Some(_) => tipped(button, tip.to_string()).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| _ = this.step_task(forward, cx))),
                None => off(button),
            }
        };
        let previous = step("task-previous", "chevron-up", "Previous task · K", false, cx);
        let next = step("task-next", "chevron-down", "Next task · J", true, cx);
        self.column()
            .h(px(48.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .children(self.queue_button(cx))
            .children(self.origin_button(cx))
            .child(owner)
            .when(paper >= 520. && !place.is_empty(), |d| {
                d.child(div().min_w_0().truncate().text_size(px(13.)).text_color(TEXT_2).child(format!("·  {place}")))
            })
            .child(div().flex_1())
            .child(self.round_button(row, short, window, cx))
            .child(previous)
            .child(next)
            .children(self.more_button(cx))
    }

    /// The way back to the list on a narrow page.
    fn queue_button(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        (self.way_back() == Some(Way::Queue)).then(|| {
            tipped(small("task-back", Variant::Ghost, Some("arrow-left"), if self.paper_width() < 400. { "" } else { "Tasks" }), "Back to Tasks")
                .ml(px(-6.))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.show_bots_column(cx)))
        })
    }

    /// The way back to the bot these tasks were opened from.
    pub(super) fn origin_button(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let (bot, tab) = self.tasks_origin().filter(|_| self.way_back() == Some(Way::Bot))?;
        let tip = format!("Back to {} · {}", self.bot_named(bot).0, tab.name());
        let back = tipped(ui::icon_button("task-origin", "arrow-left"), tip);
        Some(back.on_click(cx.listener(|this, _: &ClickEvent, window, cx| _ = this.leave_for_bot(window, cx))))
    }

    /// What is done to a task less often: close it, ask for a second opinion, delete it.
    fn more_button(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (_, t) = self.picked_task()?;
        let page = t.page.as_ref().filter(|_| t.round == 0 && !t.gone && super::acts::pending(t).is_none())?;
        let stop_here = self.stop_in_more(page);
        let (review, close, delete) = (page.offers("review") && super::sheets::reviewed(t).is_some(), page.offers("close"), page.offers("delete"));
        if !(review || close || delete || stop_here) {
            return None;
        }
        let menu = (self.bot_screens.tasks.menu == Some(Menu::More)).then(|| {
            let mut rows = Vec::new();
            if review {
                let row = stop(ui::menu_row("task-more-review", "eye", "Second opinion", None));
                rows.push(row.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.ask_review(window, cx))).into_any_element());
            }
            if stop_here {
                let row = stop(ui::menu_row("task-stop", "stop", "Stop", None));
                rows.push(
                    row.on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.close_menus(cx);
                        this.task_action("stop", window, cx);
                    }))
                    .into_any_element(),
                );
            }
            if close {
                let row = stop(ui::menu_row("task-more-close", "x", "Close", None));
                rows.push(row.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.ask_close_task(window, cx))).into_any_element());
            }
            if delete {
                rows.extend((!rows.is_empty()).then(|| ui::menu_divider().into_any_element()));
                let row = stop(ui::danger_row("task-more-delete", "trash", "Delete task…"));
                rows.push(row.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.ask_delete(window, cx))).into_any_element());
            }
            self.task_menu("task-more-menu", 220., rows, cx)
        });
        Some(self.menu_anchor(tipped(ui::icon_button("task-more", "more"), "More".to_string()), Menu::More, menu, cx))
    }

    /// The hand-in's summary and open points, beside its first image where there is room.
    fn outcome(&self, t: &WorkCache, page: &WorkTask, cx: &mut Context<Self>) -> Div {
        let Some(h) = &page.handin else { return div() };
        let beside = self.content_width() >= BESIDE;
        let open = (!h.open.is_empty()).then(|| {
            let title = if h.open.len() == 1 { "Open point" } else { "Open points" };
            div()
                .pt(px(14.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().text_size(px(13.)).line_height(px(19.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(title))
                .children(h.open.iter().enumerate().map(|(i, text)| prose(format!("task-open-{}-{i}", h.id), text)))
        });
        let said = div()
            .flex_1()
            .min_w_0()
            .child(words(format!("task-summary-{}", h.id), &h.summary, 15.).line_height(px(22.)).text_color(TEXT))
            .children(open)
            .when(blocks::approved_beside(page), |d| d.child(decided(page).pb_0().pt(px(8.))));
        let most = if beside { (256., 144.) } else { (self.content_width().min(320.), 180.) };
        let image = blocks::lead_image(page).map(|i| self.proof_image(t, page, i, most, cx).flex_none());
        let body = div().relative().flex().map(|d| if beside { d.items_start().gap(px(16.)) } else { d.flex_col().gap(px(12.)) }).child(said).children(image);
        let (over, under) = blocks::outcome_insets(&self.bot_screens.tasks.reader.blocks);
        let row = div().pt(px(over)).pb(px(under));
        if !self.bot_screens.tasks.reader.arrivals.handin(HANDS_IN) {
            return row.child(body);
        }
        let id = SharedString::from(format!("task-handin-{}", h.id));
        row.child(body.with_animation(id, Animation::new(HANDS_IN).with_easing(ease_out_quint()), |d, t| d.opacity(t).top(px(8. * (1. - t)))))
    }

    /// The round, which opens the earlier ones once there are any. A `short` header names it by its number, so the
    /// steps and More keep their size.
    fn round_button(&self, row: &WorkRow, short: bool, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let label = |n: u32| if short { n.to_string() } else { format!("Round {n}") };
        let Some((_, cache)) = self.picked_task() else { return div().into_any_element() };
        let rounds = cache.page.as_ref().map(|p| p.rounds.clone()).unwrap_or_default();
        let shown = if cache.round > 0 { cache.round } else { row.round };
        if rounds.len() < 2 && rounds.iter().all(|r| r.round == row.round) {
            return div().flex_none().px(px(4.)).child(meta(format!("Round {}", row.round))).into_any_element();
        }
        let open = self.bot_screens.tasks.menu == Some(Menu::Rounds);
        let button = small("task-round", Variant::Secondary, Some("clock"), label(shown));
        let button = if short { tipped(button.px(px(6.)), format!("Round {shown}")) } else { button };
        let menu = open.then(|| {
            let picks = logic::round_picks(row, &rounds);
            let (n, current) = (picks.len(), row.round);
            let height = (n as f32 * ROUND).min(412.).min(window.viewport_size().height.as_f32() - 88.);
            let list = uniform_list(
                "task-round-list",
                n,
                cx.processor(move |_: &mut Desktop, range: std::ops::Range<usize>, _, cx| {
                    let row = |(n, by, when): &(u32, String, String)| {
                        let n = *n;
                        let name = if by.is_empty() { format!("Round {n}") } else { format!("Round {n} · {by}") };
                        stop(round_row(n, name, when.clone(), n == shown))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.show_round(if n == current { 0 } else { n }, cx)))
                    };
                    picks[range].iter().map(row).collect::<Vec<_>>()
                }),
            );
            self.task_menu("task-round-menu", 260., vec![list.w_full().h(px(height)).into_any_element()], cx)
        });
        self.menu_anchor(button, Menu::Rounds, menu, cx).into_any_element()
    }

    /// `button` opening `menu` under its right edge; a second press shuts it.
    pub(super) fn menu_anchor(&self, button: Stateful<Div>, which: Menu, menu: Option<AnyElement>, cx: &mut Context<Self>) -> Div {
        let button = self.menu_opener(button, which, cx);
        div().relative().flex_none().child(button).children(menu.map(|m| ui::dropdown_right(32., m)))
    }

    /// `button` opening the menu `which` by press or by key.
    pub(super) fn menu_opener(&self, button: Stateful<Div>, which: Menu, cx: &mut Context<Self>) -> Stateful<Div> {
        let open = self.bot_screens.tasks.menu == Some(which.clone());
        let this = cx.weak_entity();
        self.bot_screens.keys.opener(button, open, cx, move |_, cx| {
            let which = which.clone();
            _ = this.update(cx, |d, cx| {
                d.close_menus(cx);
                d.bot_screens.tasks.menu = Some(which);
                cx.notify();
            });
        })
    }

    /// A menu's surface over `rows`.
    pub(super) fn task_menu(&self, id: &'static str, width: f32, rows: Vec<AnyElement>, cx: &mut Context<Self>) -> AnyElement {
        let list = ui::pop(div().id(SharedString::from(format!("{id}-list"))).occlude().w(px(width)).max_h(px(420.)).overflow_y_scroll().p(px(4.)))
            .flex()
            .flex_col()
            .children(rows)
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.bot_screens.tasks.menu = None;
                cx.notify();
            }));
        ui::menu_in(id, self.bot_screens.keys.menu(id, list)).into_any_element()
    }

    pub(super) fn show_round(&mut self, round: u32, cx: &mut Context<Self>) {
        self.bot_screens.tasks.menu = None;
        if let Some(key) = self.bot_screens.tasks.picked.clone() {
            let sent_back = self.agents.work.row(&key).is_some_and(|r| r.round > 1);
            let scope = if round == 0 && sent_back { agents::bots::work::Scope::Round } else { agents::bots::work::Scope::All };
            self.agents.work.round(&self.outbox.local, &key, round);
            self.agents.work.changes(&self.outbox.local, &key, round, scope);
            self.settle_task_page(false, cx);
        }
        cx.notify();
    }

    /// The state, who asked and the start of the request, which opens in full.
    fn byline(&self, page: &WorkTask, width: f32, cx: &mut Context<Self>) -> Div {
        let row = &page.row;
        let view = self.bot_screens.tasks.picked.as_ref().map(|k| self.bot_screens.tasks.reader.view(k)).unwrap_or_default();
        let open = blocks::request_open(page, &view);
        let by = logic::requester(row, &self.bot_named(&row.bot_id).0);
        let first = crate::util::first_line(&page.request.text);
        let opened = SharedString::from(format!("Opened {}", clock(row.created_at)));
        // Too narrow to share a line, the request goes under the requester, its text in line with the title.
        let under = self.paper_width() < 400.;
        let request = div()
            .id("task-request")
            .h(px(24.))
            .px(px(4.))
            .map(|d| if under { d.ml(px(-4.)) } else { d.flex_1() })
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_2).text_color(TEXT))
            .child(div().min_w_0().truncate().child(if open { "Request".to_string() } else { first }))
            .child(ui::disclosure(open, 13., TEXT_2))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.turn_page(|v| v.request = Some(!open), cx)));
        let by = div()
            .id("task-by")
            .map(|d| if under { d.flex_1().min_w_0() } else { d.flex_none().max_w(relative(0.35)) })
            .truncate()
            .child(by)
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(opened.clone()).build(window, cx));
        let line = div().flex().items_center().gap(px(8.)).text_size(px(12.)).text_color(TEXT_2).child(state_tag(&row.state)).child(by);
        let said = blocks::says_more(page).then_some(request);
        let (line, below) = match said {
            Some(request) if under => (line, Some(div().flex().pt(px(2.)).text_size(px(12.)).text_color(TEXT_2).child(request))),
            Some(request) => (line.child("·").child(request), None),
            None => (line, None),
        };
        let place = (width < 520.).then(|| meta(self.task_place(row)).pt(px(4.)));
        div().pb(px(12.)).child(line).children(below).children(place)
    }

    /// A planned task's place in its bot's queue, and what moves it.
    fn queue_box(&self, page: &WorkTask, cx: &mut Context<Self>) -> Div {
        let row = &page.row;
        let (bot, _) = self.bot_named(&row.bot_id);
        let paused = self.agents.bots.bot(&row.bot_id).is_some_and(|b| b.paused) || row.reason == "paused";
        let (head, said) = logic::planned(row, &bot, paused);
        let wake = paused.then(|| wake_button(&row.bot_id, cx));
        let moves = page.offers("move").then(|| {
            let q = row.queue.unwrap_or_default();
            let step = |id, glyph, label: &'static str, up: bool, can: bool, cx: &mut Context<Self>| {
                let b = small(id, Variant::Secondary, Some(glyph), label);
                if can { b.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.move_task(up, cx))) } else { off(b) }
            };
            let id = row.bot_id.clone();
            [
                step("task-up", "chevron-up", "Move up", true, q.position > 1, cx),
                step("task-down", "chevron-down", "Move down", false, q.position < q.of, cx),
                small("task-queue", Variant::Ghost, None, "View queue").on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.clear_task_filters(window, cx);
                    let bot = id.clone();
                    this.filter_tasks(|f| (f.bots, f.states) = (vec![bot], vec!["planned".into()]), cx);
                })),
            ]
        });
        let buttons =
            (wake.is_some() || moves.is_some()).then(|| div().flex().flex_wrap().gap(px(8.)).pt(px(4.)).children(wake).children(moves.into_iter().flatten()));
        well().child(heading(head)).child(prose("task-queue-why", &said)).children(buttons)
    }

    /// Why the task needs its owner when no question does.
    fn trouble(&self, page: &WorkTask) -> Div {
        let row = &page.row;
        let (head, ink) = match row.reason.as_str() {
            "failed" => ("Failed", FAILED_TEXT),
            "start_failed" => ("Couldn’t start twice. Retry when you’re ready.", FAILED_TEXT),
            "not_handed_in" => ("Stopped without handing in", TEXT),
            "stopped" => ("You stopped it", TEXT),
            "branch_gone" | "branch_elsewhere" => ("Can’t continue", TEXT),
            "reopened" => ("Reopened", TEXT),
            other => (other, TEXT),
        };
        let said = logic::reason_said(row);
        let guide = match row.reason.as_str() {
            "branch_gone" => Some("Restore the branch, then retry."),
            "branch_elsewhere" => Some("Zoes won’t start work in that folder. Retry when the branch is free."),
            _ => None,
        };
        let reply = (!page.last_reply.is_empty())
            .then(|| div().flex().flex_col().gap(px(4.)).child(chip("Last reply")).child(prose("task-last-reply", &page.last_reply)));
        let why = well()
            .child(heading(head.to_string()).text_color(ink))
            .when(!said.is_empty(), |d| d.child(div().id("task-reason").child(prose("task-reason-text", &said))))
            .children(guide.map(|text| note(text).mt(px(-2.))))
            .children(reply);
        let arrivals = &self.bot_screens.tasks.reader.arrivals;
        let time = Enter::Fade.time();
        div().child(match arrivals.trouble(time) {
            true => why
                .with_animation(("task-trouble", arrivals.troubles), Animation::new(time).with_easing(ease_out_quint()), |d, t| d.opacity(t))
                .into_any_element(),
            false => why.into_any_element(),
        })
    }

    /// What a working task does right now.
    fn live(&self, page: &WorkTask, cx: &mut Context<Self>) -> Div {
        let row = &page.row;
        let (bot, _) = self.bot_named(&row.bot_id);
        let step = match row.reason.as_str() {
            "handing_in" => "Handing in".to_string(),
            "reminded" => format!("{bot} hasn’t handed in yet."),
            "paused" => format!("{bot} is paused."),
            _ => page.latest.as_ref().map_or_else(|| "Starting…".into(), |l| l.text.clone()),
        };
        let look = logic::look("working");
        let skipped = (page.skipped > 0).then(|| note(format!("{} skipped", crate::util::plural(page.skipped as usize, "run", "runs"))));
        let reader = &self.bot_screens.tasks.reader;
        let step = div().min_w_0().child(step);
        let step = match reader.arrivals.step(STEPS) {
            true => step.with_animation(("task-step", reader.arrivals.steps), Animation::new(STEPS), |d, t| d.opacity(t)).into_any_element(),
            false => step.into_any_element(),
        };
        let body = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .text_color(TEXT_BODY)
                    .child(icon(look.icon, 16., look.color))
                    .child(step),
            )
            .children(skipped)
            .children((row.reason == "paused").then(|| div().flex().child(wake_button(&row.bot_id, cx))));
        div().pb(px(12.)).child(body)
    }

    /// What the owner last sent back, word for word; its notes follow it.
    fn feedback(&self, t: &WorkCache, i: usize, id: &str) -> Div {
        let Some(c) = t.comments.get(i) else { return div() };
        let said = (!c.text.is_empty()).then(|| quoted().child(prose(format!("task-returned-{id}"), &c.text)));
        let body = div().id(SharedString::from(format!("task-feedback-{id}"))).relative().flex().flex_col().gap(px(8.)).child(heading("Your feedback"));
        let (body, row) = (body.children(said), section());
        if self.bot_screens.tasks.reader.returned.is_none_or(|at| at.elapsed() >= RETURNS) {
            return row.child(body);
        }
        row.child(body.with_animation("task-returned", Animation::new(RETURNS).with_easing(ease_out_quint()), |d, t| d.opacity(t).top(px(6. * (1. - t)))))
    }

    /// What stands in for a task not read yet, not readable, or deleted.
    fn task_unread(&self, cx: &mut Context<Self>) -> Div {
        let cache = self.picked_task().map(|(_, t)| t);
        let (state, body) = if cache.is_some_and(|t| t.gone) {
            let draft = self.bot_screens.tasks.picked.as_ref().map(|k| self.task_draft(k)).unwrap_or_default();
            let words = std::iter::once(draft.back.clone()).chain(draft.notes.iter().map(|n| format!("{}:{}  {}", n.note.path, n.note.line, n.note.text)));
            let kept = words.chain([draft.comment]).filter(|w| !w.trim().is_empty()).collect::<Vec<_>>().join("\n\n");
            let kept = (!kept.is_empty()).then(|| {
                let text = div().id("task-removed-draft").max_w(px(480.)).max_h(px(240.)).overflow_y_scroll().text_size(px(13.)).line_height(px(19.));
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(chip("Unsent feedback"))
                    .child(text.text_color(TEXT_BODY).child(selectable("task-removed-text", kept)))
            });
            let gone = div().flex().flex_col().items_center().gap(px(12.)).child(note("This task was removed.")).children(kept).child(
                small("task-removed-back", Variant::Secondary, None, "Tasks").on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.put_task_away();
                    cx.notify();
                })),
            );
            ("task-removed", gone)
        } else if let Some(why) = cache.and_then(|t| t.failed.get(&Part::Page)) {
            ("task-failed", retry_row("task-retry", "Couldn’t load this task.", &why.message, Part::Page, cx))
        } else {
            ("task-loading", div().children(logic::loading(self.bot_screens.tasks.reader.turned.elapsed()).map(note)))
        };
        div().size_full().flex().items_center().justify_center().p(px(24.)).child(body.id(state))
    }

    /// The paper with no task on it.
    fn nothing_open(&self, cx: &mut Context<Self>) -> Div {
        let t = &self.bot_screens.tasks;
        let list = &self.agents.work.list;
        let rest = || div().size_full().flex().flex_col().items_center().justify_center().gap(px(16.)).p(px(24.));
        if !list.listed || (t.rows.is_empty() && list.failed.is_some()) {
            return rest();
        }
        let filtered = t.filter != Default::default();
        let away: Vec<String> = t.rows.iter().filter(|r| logic::waits(r) && r.copy).map(|r| self.task_machine(&r.host)).collect();
        if let Some(host) = away.first() {
            return rest().child(note(format!("{host} is offline.")));
        }
        if filtered {
            return rest().child(heading("Nothing to review here").id("tasks-caught-up")).child(
                small("task-rest-clear", Variant::Secondary, None, "Clear filters")
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.clear_task_filters(window, cx))),
            );
        }
        rest().child(ui::seal(32.)).child(heading("Nothing to review").id("tasks-caught-up")).child(self.new_task_button("task-rest-new", cx))
    }

    pub(in crate::bots) fn paper_view(&self) -> Div {
        let t = &self.bot_screens.tasks;
        let foot = t.picked.is_some().then(|| t.foot.clone());
        div().flex_1().min_w_0().min_h_0().flex().flex_col().child(region::cached(&t.paper, StyleRefinement::default().w_full().flex_1().min_h_0())).child(
            div()
                .relative()
                .flex_none()
                .w_full()
                .children(foot)
                .child(div().absolute().bottom(relative(1.)).left_0().right_0().h(px(52.)).child(t.said.clone())),
        )
    }
}

fn wake_button(bot: &str, cx: &mut Context<Desktop>) -> Stateful<Div> {
    let bot = bot.to_string();
    small("task-wake", Variant::Secondary, None, "Wake").on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_bot_paused(&bot, false, cx)))
}

pub(super) fn quoted() -> Div {
    div().px(px(12.)).py(px(8.)).border_l_2().border_color(SEPARATOR_STRONG)
}

/// A round to pick: its number and who handed it in, over when.
fn round_row(n: u32, name: String, when: String, chosen: bool) -> Stateful<Div> {
    div()
        .id(("task-round-pick", n as usize))
        .w_full()
        .h(px(ROUND))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|s| s.bg(FILL_2))
        .child(icon("clock", 13., TEXT_2))
        .child(div().flex_1().min_w_0().child(div().truncate().text_size(px(13.5)).line_height(px(19.)).text_color(TEXT).child(name)).child(meta(when)))
        .when(chosen, |d| d.child(icon("check", 13., TEXT_2)))
}

/// The request in full: its text, criteria and files.
fn request(page: &WorkTask) -> Div {
    let r = &page.request;
    let line = |text: String| div().max_w(px(640.)).text_size(px(13.)).line_height(px(19.)).text_color(TEXT_BODY).child(text);
    let criteria = (!r.criteria.is_empty()).then(|| {
        let rows = r.criteria.iter().map(|c| div().flex().gap(px(8.)).child(note("•")).child(line(c.text.clone()).min_w_0().flex_1()));
        div().flex().flex_col().gap(px(4.)).child(chip("Acceptance criteria")).children(rows)
    });
    let files = r.files.iter().enumerate().map(|(i, f)| {
        let path = SharedString::from(f.path.clone());
        let row = div().id(("task-request-file", i)).flex().items_center().gap(px(6.)).child(icon("file", 13., TEXT_2));
        row.child(meta(f.name.clone()).min_w_0().truncate())
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(path.clone()).build(window, cx))
    });
    let files = (!r.files.is_empty()).then(|| div().flex().flex_col().gap(px(4.)).children(files));
    div().pb(px(12.)).child(quoted().flex().flex_col().gap(px(10.)).child(prose("task-request-text", &r.text)).children(criteria).children(files))
}

fn remembered(bot: &str, cx: &mut Context<Desktop>) -> Div {
    let bot = bot.to_string();
    let open = small("task-open-memory", Variant::Secondary, None, "Open memory");
    let open = open.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.return_to_bot(&bot, crate::bots::tab::Tab::Manage, window, cx)));
    div().pb(px(14.)).flex().items_center().gap(px(8.)).child(icon("check", 14., SUCCESS_TEXT)).child(note("Remembered").text_color(TEXT)).child(open)
}

/// A line's note in full: where it is, then its words.
fn line_note(id: String, n: &WorkNote) -> Div {
    let place = format!("{}:{}{}", logic::middle(&n.path, 72), n.line, if n.side == "old" { " · Old line" } else { "" });
    let place = div().text_size(px(12.)).line_height(px(17.)).font_family(code_font()).text_color(TEXT).child(place);
    let row = quoted().py(px(4.)).flex().flex_col().gap(px(2.)).child(place).child(prose(format!("{id}-text"), &n.text));
    div().pb(px(4.)).child(row.id(SharedString::from(id)))
}

fn section() -> Div {
    div().pt(px(4.)).pb(px(8.))
}

/// How a settled task was settled, and when.
pub(super) fn settled(page: &WorkTask) -> String {
    let row = &page.row;
    let at = clock(page.decision.as_ref().map_or(row.state_at, |d| d.at));
    let merged = page.decision.as_ref().is_some_and(|d| d.kind == "merge");
    match (row.state.as_str(), row.reason.as_str()) {
        ("approved", _) if merged => format!("Merged and approved by you · {at}"),
        ("approved", _) => format!("Approved by you · {at}"),
        (_, "owner") => format!("Closed by you · {at}"),
        _ => logic::reason(row),
    }
}

fn decided(page: &WorkTask) -> Div {
    let row = &page.row;
    let line = |lead: AnyElement, text: String, ink: Token| {
        div()
            .pb(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(14.))
            .line_height(px(21.))
            .text_color(ink)
            .child(lead)
            .child(div().min_w_0().child(text))
    };
    if row.state == "approved" {
        return line(ui::seal(16.).into_any_element(), settled(page), SUCCESS_TEXT);
    }
    let look = logic::look(&row.state);
    line(icon(look.icon, 16., look.color).into_any_element(), settled(page), TEXT_BODY)
}
