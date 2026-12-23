//! The task page's foot: what the owner can do with the task, and the one editor there for a comment, a note on a line
//! or what to send back. Everything typed is kept as a draft until pocketd took it.

use super::acts::{self, Then};
use super::drafts::At;
use super::page::{link_row, meta, note, off, small, text_box};
use super::{drafts, ids, logic};
use crate::desktop::Desktop;
use crate::modals::focus::{filled_stop, restore, stop};
use agents::bots::work::{Change, Part, TaskKey, WorkCache, WorkChanges, WorkMemory, WorkNote, WorkRow, WorkTask};
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::{Duration, Instant};
use store::prefs::bots::{DraftNote, TaskDraft};
use theme::*;
use ui::Variant;

const OPENS: Duration = Duration::from_millis(150);
const COUNTS: Duration = Duration::from_millis(180);
/// The room the scrollbar takes, so it never covers what a row ends with.
const SCROLLBAR: f32 = 16.;
/// The height of a staged note's row.
const STAGED: f32 = 26.;

/// What the editor at the foot writes.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Editing {
    /// A note on that line of the diff.
    Note(WorkNote),
    Back,
    Comment,
    /// A suggested memory, before it is kept.
    Memory(WorkMemory),
}

pub(super) struct Foot {
    input: Entity<TextareaState>,
    pub(super) editing: Option<Editing>,
    opened: Option<Instant>,
    openings: usize,
    /// When a note was last added.
    counted: Option<Instant>,
    staged: UniformListScrollHandle,
    /// The note the open editor gives a new line to, once the owner pressed one.
    moving: Option<WorkNote>,
    /// The task as the comment being written answers it, and whether it changed since then without a word being sent.
    pinned: String,
    changed: bool,
}

/// What a change in means that a comment may no longer answer the task.
fn pin(t: &WorkCache) -> String {
    t.page.as_ref().map(|p| format!("{} {}", p.row.round, p.row.state)).unwrap_or_default()
}

impl Foot {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Subscription) {
        let input = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 6));
        let sub = cx.subscribe(&input, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.keep_typed(cx);
            }
        });
        (
            Self {
                input,
                editing: None,
                opened: None,
                openings: 0,
                counted: None,
                staged: UniformListScrollHandle::new(),
                moving: None,
                pinned: String::new(),
                changed: false,
            },
            sub,
        )
    }
}

/// What a task in `state` offers while its computer can be reached, to draw it dimmed while it can't.
fn usual(row: &WorkRow) -> &'static [&'static str] {
    match (row.state.as_str(), row.reason.as_str()) {
        ("planned", _) => &["start"],
        ("working", _) | ("needs", "question" | "permission") => &["comment", "stop"],
        ("needs", "failed" | "start_failed" | "branch_gone" | "branch_elsewhere") => &["comment", "sendback", "retry"],
        ("needs", _) => &["comment", "sendback"],
        ("review", _) => &["comment", "sendback", "approve"],
        _ => &["reopen"],
    }
}

/// What the draft holds for `editing`; a memory keeps no draft.
fn drafted(d: &TaskDraft, editing: &Editing) -> Option<String> {
    match editing {
        Editing::Note(at) => Some(drafts::text(d, at)),
        Editing::Back => Some(d.back.clone()),
        Editing::Comment => Some(d.comment.clone()),
        Editing::Memory(_) => None,
    }
}

/// The names and links of the pull requests' checks that failed, as lines to send back.
pub(super) fn failing(changes: Option<&WorkChanges>) -> String {
    let runs = changes.iter().flat_map(|c| &c.branches).filter_map(|b| b.pr.as_ref()).flat_map(|p| &p.runs);
    runs.filter(|r| r.outcome == "failed").map(|r| format!("{} {}", r.name, r.url).trim_end().to_string()).collect::<Vec<_>>().join("\n")
}

pub(super) fn line_name(n: &WorkNote) -> String {
    format!("{} {}", if n.side == "old" { "Old line" } else { "Line" }, n.line)
}

impl Desktop {
    pub(super) fn task_draft(&self, key: &TaskKey) -> TaskDraft {
        self.store.bots.drafts.get(&drafts::id(key)).cloned().unwrap_or_default()
    }

    fn change_draft(&mut self, change: impl FnOnce(&mut TaskDraft), cx: &mut Context<Self>) {
        if let Some(key) = &self.bot_screens.tasks.picked {
            drafts::change(&mut self.store.bots.drafts, key, change);
            self.save_soon(cx);
        }
        cx.notify();
    }

    fn keep_typed(&mut self, cx: &mut Context<Self>) {
        let foot = &self.bot_screens.tasks.footer;
        let Some(editing) = foot.editing.clone() else { return };
        let text = foot.input.read(cx).value().to_string();
        // Until it is saved on its new line, a note's words stay with the old one.
        let editing = match (&foot.moving, editing) {
            (Some(old), Editing::Note(_)) => Editing::Note(old.clone()),
            (_, editing) => editing,
        };
        let kept = self.bot_screens.tasks.picked.as_ref().and_then(|key| drafted(&self.task_draft(key), &editing));
        // Opening the editor fills it with the draft, which the input reports as a change.
        if kept.as_ref() == Some(&text) {
            return;
        }
        self.bot_screens.tasks.receipt = None;
        let Some((round, revision)) = self.picked_task().map(|(_, t)| acts::at(t)).map(|a| (a.round, a.revision.to_string())) else { return };
        let at = At { round, revision: &revision };
        self.change_draft(
            |d| match &editing {
                Editing::Note(line) => drafts::typed(d, line, &text, at),
                Editing::Back => drafts::write(d, text, at),
                Editing::Comment => d.comment = text,
                Editing::Memory(_) => {}
            },
            cx,
        );
    }

    pub(super) fn open_editor(&mut self, editing: Editing, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.bot_screens.tasks.picked.clone() else { return };
        let draft = self.task_draft(&key);
        let bot = self.bot_named(&key.bot).0;
        let hint = match &editing {
            Editing::Note(_) => "Add a line note…".to_string(),
            Editing::Back => format!("What should {bot} change?"),
            Editing::Comment => "Add a comment…".into(),
            Editing::Memory(_) => "What to remember".into(),
        };
        let text = match &editing {
            Editing::Memory(m) => m.text.clone(),
            _ => drafted(&draft, &editing).unwrap_or_default(),
        };
        self.close_menus(cx);
        let pinned = self.agents.work.tasks.get(&key).map(pin).unwrap_or_default();
        let foot = &mut self.bot_screens.tasks.footer;
        if foot.editing.as_ref() != Some(&editing) {
            (foot.pinned, foot.changed) = (pinned, false);
            (foot.opened, foot.openings) = (Some(Instant::now()), foot.openings + 1);
        }
        // On the page before it takes the focus: one drawn frame without it and the root takes the focus back.
        foot.editing = Some(editing);
        foot.moving = None;
        foot.input.update(cx, |s, cx| {
            s.set_placeholder(hint, window, cx);
            restore(s, text, window, cx);
            s.focus(window, cx);
        });
        self.settle_task_page(false, cx);
        cx.notify();
    }

    pub(super) fn shut_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let shut = self.bot_screens.tasks.footer.editing.take();
        if let Some(editing) = &shut {
            let t = &self.bot_screens.tasks;
            // A note goes back to the line it is on.
            let on_line = matches!(editing, Editing::Note(_)) && t.reader.line.is_some();
            window.focus(if on_line { &t.reader.gutter } else { &self.root }, cx);
            self.settle_task_page(false, cx);
            cx.notify();
        }
        shut.is_some()
    }

    /// Shuts the editor if it is on task `key`.
    pub(super) fn shut_editor_of(&mut self, key: &TaskKey) {
        if self.bot_screens.tasks.picked.as_ref() == Some(key) {
            self.bot_screens.tasks.footer.editing = None;
        }
    }

    fn add_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Editing::Note(at)) = self.bot_screens.tasks.footer.editing.clone() else { return };
        let text = self.bot_screens.tasks.footer.input.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let old = self.bot_screens.tasks.footer.moving.take();
        if let Some(old) = &old {
            self.change_draft(|d| drafts::remove(d, old), cx);
        }
        self.stage_note(&WorkNote { text, ..at }, cx);
        self.shut_editor(window, cx);
    }

    /// Adds `note` to what goes back, on the code the page shows now.
    pub(super) fn stage_note(&mut self, note: &WorkNote, cx: &mut Context<Self>) {
        let now = self.picked_task().and_then(|(_, t)| self.as_it_stands(t, note)).unwrap_or_else(|| note.clone());
        let Some((round, revision)) = self.picked_task().map(|(_, t)| acts::at(t)).map(|a| (a.round, a.revision.to_string())) else { return };
        self.change_draft(|d| drafts::add(d, &now, &note.text, At { round, revision: &revision }), cx);
        self.bot_screens.tasks.footer.counted = Some(Instant::now());
    }

    /// The note's line on the code the page shows now.
    fn as_it_stands(&self, t: &WorkCache, at: &WorkNote) -> Option<WorkNote> {
        let branch = t.changes.as_ref()?.branches.iter().find(|b| b.id == at.branch_id)?;
        let patch = t.patches.iter().find(|(k, _)| k.branch == at.branch_id && k.path == at.path && !k.uncommitted).map(|(_, p)| p);
        let line = patch.and_then(|p| p.lines.iter().find(|l| if at.side == "old" { l.o == Some(at.line) } else { l.n == Some(at.line) }));
        Some(WorkNote { head: branch.head.clone(), snippet: line.map_or_else(|| at.snippet.clone(), |l| l.t.clone()), ..at.clone() })
    }

    /// Whether the task is still what the comment was written for. The first send after it changed only says so.
    fn still_fits(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(now) = self.picked_task().map(|(_, t)| pin(t)) else { return false };
        let foot = &mut self.bot_screens.tasks.footer;
        foot.changed = foot.pinned != now;
        foot.pinned = now;
        cx.notify();
        !foot.changed
    }

    fn send_task_back(&mut self, cx: &mut Context<Self>) {
        let Some((key, t)) = self.picked_task() else { return };
        let (Some(page), draft) = (&t.page, self.task_draft(key)) else { return };
        if !page.offers("sendback") || !drafts::sendable(&draft, acts::at(t)) || acts::pending(t).is_some() {
            return;
        }
        let notes: Vec<WorkNote> = drafts::added(&draft).map(|n| n.note.clone()).collect();
        let (key, round, text) = (key.clone(), page.row.round + 1, draft.back.trim().to_string());
        let change = Change::SendBack { revision: draft.revision.clone(), text: text.clone(), notes: notes.clone() };
        self.act_on_task(&key, change, Then::SentBack { round, text, notes }, cx);
    }

    /// Opens what the task came to since the feedback was begun, which stays open for it.
    fn review_round(&mut self, cx: &mut Context<Self>) {
        self.show_round(0, cx);
        let Some((round, revision)) = self.picked_task().map(|(_, t)| acts::at(t)).map(|a| (a.round, a.revision.to_string())) else { return };
        self.change_draft(|d| drafts::review(d, At { round, revision: &revision }), cx);
        self.bot_screens.tasks.reader.list.scroll_to(ListOffset::default());
    }

    fn send_task_comment(&mut self, cx: &mut Context<Self>) {
        if !self.still_fits(cx) {
            return;
        }
        let Some((key, t)) = self.picked_task() else { return };
        let text = self.task_draft(key).comment.trim().to_string();
        let sending = t.sending.iter().any(|s| (s.failed.is_none() || acts::lost(s)) && matches!(s.change, Change::Comment { .. }));
        if text.is_empty() || sending || !t.page.as_ref().is_some_and(|p| p.offers("comment")) {
            return;
        }
        let key = key.clone();
        self.act_on_task(&key, Change::Comment { text: text.clone() }, Then::Commented { text }, cx);
    }

    /// Does what the footer's `action` button does.
    pub(super) fn task_action(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, t)) = self.picked_task() else { return };
        let Some(page) = &t.page else { return };
        if !page.offers(action) || t.round != 0 || self.bot_screens.writes.down() || (action != "comment" && acts::pending(t).is_some()) {
            return;
        }
        let (key, revision, runs_revision) = (key.clone(), page.revision.clone(), page.runs_revision.clone());
        let mut send = |change| self.act_on_task(&key, change, Then::Nothing, cx);
        match action {
            "comment" => self.open_editor(Editing::Comment, window, cx),
            "sendback" => self.open_editor(Editing::Back, window, cx),
            "approve" => self.ask_approve(window, cx),
            "close" => self.ask_close_task(window, cx),
            "start" => send(Change::Start),
            "stop" => send(Change::Stop { revision, runs_revision }),
            "retry" => self.act_on_task(&key, Change::Retry, Then::Retried, cx),
            "reopen" => send(Change::Reopen),
            _ => {}
        }
    }

    pub(super) fn task_foot(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((key, t)) = self.picked_task() else { return Empty.into_any_element() };
        let Some(page) = t.page.as_ref().filter(|_| !t.gone) else { return Empty.into_any_element() };
        let mut failed = self.failed_changes(key, t, cx);
        failed.extend(self.moved_line(key, cx));
        let draft = self.task_draft(key);
        let body = if t.round != 0 && t.round != page.row.round {
            let latest = ui::button("task-latest-round", Variant::Secondary, None, "Latest round");
            Some(div().flex().justify_end().child(latest.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.show_round(0, cx)))).into_any_element())
        } else {
            match self.bot_screens.tasks.footer.editing.clone() {
                Some(editing) => Some(self.editor(&editing, t, page, &draft, window, cx)),
                None => self.task_buttons(t, page, &draft, cx).map(|d| d.into_any_element()),
            }
        };
        if body.is_none() && failed.is_empty() {
            return Empty.into_any_element();
        }
        div()
            .id("task-footer")
            .border_t_1()
            .border_color(SEPARATOR)
            .child(self.column().py(px(12.)).flex().flex_col().gap(px(8.)).children(failed).children(body))
            .into_any_element()
    }

    /// A line for each change pocketd refused, with Retry where sending it again makes sense.
    fn failed_changes(&self, key: &TaskKey, t: &WorkCache, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let cut = self.task_away(key);
        let failed = t.sending.iter().enumerate().filter(|(_, s)| s.failed.is_some() || cut);
        failed
            .map(|(i, s)| {
                let said = acts::refusal(s, self.seen_when_sent(&s.request), t);
                let stale = s.failed.as_ref().is_some_and(|f| f.code == agents::bots::work::STALE);
                let unknown = s.failed.is_none() || acts::lost(s);
                let checking = [Part::Page, Part::Comments].iter().any(|p| self.agents.work.reading(key, p));
                let (k, request) = (key.clone(), s.request.clone());
                let retry = (!stale && s.failed.is_some() && !(unknown && checking)).then(|| {
                    let (key, request) = (k.clone(), request.clone());
                    let b = small(("task-act-retry", i), Variant::Secondary, None, "Retry");
                    if cut { off(b) } else { b.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.retry_change(&key, &request, cx))) }
                });
                let shut = (!unknown).then(|| {
                    stop(ui::icon_button_sized(("task-act-shut", i), "x", 24., TEXT_2))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.drop_change(&k, &request, cx)))
                });
                let id = format!(
                    "{}-{}",
                    acts::slug(&s.change),
                    if stale {
                        "stale"
                    } else if unknown {
                        "unknown"
                    } else {
                        "failed"
                    }
                );
                let ink = if unknown { WAITING_TEXT } else { FAILED_TEXT };
                let said =
                    note(said).id(SharedString::from(id)).flex_1().min_w_0().text_color(ink).when(stale, |d| d.track_focus(&self.bot_screens.tasks.notice));
                let row = div().id(("task-act", i)).flex().items_center().gap(px(8.)).child(said).children(retry).children(shut);
                div().id(SharedString::from(format!("request-{}", s.request))).child(row)
            })
            .collect()
    }

    /// Why a decision was called off, until it is read or another is made.
    fn moved_line(&self, key: &TaskKey, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let m = self.bot_screens.tasks.moved.as_ref().filter(|m| m.key == *key)?;
        let said = note(m.said.clone()).id(SharedString::from(m.id.clone())).track_focus(&self.bot_screens.tasks.notice);
        let shut = stop(ui::icon_button_sized("task-moved-shut", "x", 24., TEXT_2)).on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.bot_screens.tasks.moved = None;
            window.focus(&this.root, cx);
            cx.notify();
        }));
        let row = div().id("task-moved").flex().items_center().gap(px(8.));
        Some(row.child(said.flex_1().min_w_0().text_color(WAITING_TEXT)).child(shut))
    }

    /// Whether Stop has no room beside the two decisions, and stands in More.
    pub(super) fn stop_in_more(&self, page: &WorkTask) -> bool {
        let decisions = ["sendback", "retry", "approve"].iter().filter(|a| page.offers(a)).count();
        self.paper_width() < 400. && page.offers("stop") && decisions > 1
    }

    fn task_buttons(&self, t: &WorkCache, page: &WorkTask, draft: &TaskDraft, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let usual = usual(&page.row);
        let away = self.bot_screens.writes.down();
        let has = |action: &str| page.offers(action) || (page.copy && usual.contains(&action));
        let width = self.paper_width();
        let pending = acts::pending(t);
        let button = |action: &'static str, v, icon, label: AnyElement, tip: &'static str, cx: &mut Context<Self>| {
            let ring = if v == Variant::Primary { filled_stop } else { stop };
            let b = ring(ui::button(SharedString::from(format!("task-{action}")), v, icon, label)).when(width < 400., |d| d.px(px(10.)));
            let b = b.when(!tip.is_empty(), |d| d.tooltip(move |window, cx| Tooltip::new(tip).build(window, cx)));
            if pending.is_some() || away || !page.offers(action) {
                return off(b);
            }
            b.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.task_action(action, window, cx)))
        };
        let says = |of: fn(&Change) -> bool, label: &str| {
            pending.filter(|c| of(c)).map_or_else(|| label.to_string(), |c| acts::named(c).0.to_string()).into_any_element()
        };
        let comment = has("comment").then(|| {
            let label = if width < 520. { Empty.into_any_element() } else { "Comment".into_any_element() };
            let b =
                stop(ui::button("task-comment", Variant::Ghost, Some("comment"), label)).tooltip(|window, cx| Tooltip::new("Comment · C").build(window, cx));
            if page.offers("comment") && !away {
                b.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.task_action("comment", window, cx)))
            } else {
                off(b)
            }
        });
        let mut right: Vec<Stateful<Div>> = Vec::new();
        if has("stop") && !self.stop_in_more(page) {
            right.push(button("stop", Variant::Secondary, Some("stop"), says(|c| matches!(c, Change::Stop { .. }), "Stop"), "", cx));
        }
        if has("sendback") {
            let leads = !has("approve") && !has("retry");
            let v = if leads { Variant::Primary } else { Variant::Secondary };
            let label = div()
                .flex()
                .gap(px(4.))
                .child(says(|c| matches!(c, Change::SendBack { .. }), "Send back"))
                .children(self.note_count(drafts::added(draft).count()));
            right.push(button("sendback", v, None, label.into_any_element(), "Send back · S", cx));
        }
        if has("retry") {
            right.push(button("retry", Variant::Primary, (width >= 360.).then_some("reload"), says(|c| *c == Change::Retry, "Retry"), "", cx));
        }
        if has("reopen") {
            right.push(button("reopen", Variant::Secondary, None, says(|c| *c == Change::Reopen, "Reopen"), "", cx));
        }
        if has("start") {
            let label = if page.row.reason == "start" { "Start" } else { "Start now" };
            right.push(button("start", Variant::Primary, Some("play"), says(|c| *c == Change::Start, label), "", cx));
        }
        if has("approve") {
            let check = (width >= 400.).then_some("check");
            right.push(button("approve", Variant::Primary, check, says(|c| matches!(c, Change::Approve { .. }), "Approve"), "Approve · A", cx));
        }
        let unsaid = pending.and_then(|c| acts::unsaid(c, self.stop_in_more(page))).map(note);
        if comment.is_none() && right.is_empty() && unsaid.is_none() {
            return None;
        }
        let state = pending.map_or_else(
            || "task-actions".into(),
            |c| format!("{}-{}", acts::slug(c), if matches!(c, Change::SendBack { .. }) { "sending" } else { "pending" }),
        );
        let row = div().id(SharedString::from(state)).flex().items_center();
        Some(
            row.gap(px(if width < 520. { 4. } else { 8. }))
                .children(comment.filter(|_| unsaid.is_none() || width >= 400.))
                .child(div().flex_1().min_w_0().flex().justify_end().whitespace_nowrap().children(unsaid))
                .children(right),
        )
    }

    /// "(2)" after Send back, which nudges when a note joins it.
    fn note_count(&self, n: usize) -> Option<AnyElement> {
        let count = (n > 0).then(|| div().relative().child(format!("({n})")))?;
        let fresh = self.bot_screens.tasks.footer.counted.is_some_and(|at| at.elapsed() < COUNTS);
        Some(match fresh {
            true => count
                .with_animation(("task-note-count", n), Animation::new(COUNTS).with_easing(ease_out_quint()), |d, t| d.opacity(t).top(px(2. * (1. - t))))
                .into_any_element(),
            false => count.into_any_element(),
        })
    }

    fn editor(&self, editing: &Editing, t: &WorkCache, page: &WorkTask, draft: &TaskDraft, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let foot = &self.bot_screens.tasks.footer;
        let blank = foot.input.read(cx).value().trim().is_empty();
        let field = text_box(&foot.input, 0., ui::ring(ACCENT_RING, 2.)).id("task-editor-field");
        let cancel = stop(ui::button("task-editor-cancel", Variant::Ghost, None, "Cancel"))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| _ = this.shut_editor(window, cx)));
        let actions = || div().flex().flex_wrap().items_center().gap(px(8.));
        let sent_by = |id: &'static str, sending: bool, send: Stateful<Div>| div().id(if sending { id } else { "task-editor-send" }).child(send);
        let body = div().flex().flex_col().gap(px(8.));
        let now = acts::at(t);
        let away = self.bot_screens.writes.down();
        let body = match editing {
            Editing::Note(at) => {
                let staged = drafts::is_added(draft, at);
                let of = foot.moving.as_ref().unwrap_or(at);
                let staged = staged || foot.moving.is_some();
                // Its words wait for the owner to say which line they are about now.
                let astray = foot.moving.is_none() && drafts::astray(draft, at, now);
                let remove = staged.then(|| {
                    let at = of.clone();
                    stop(ui::button("task-note-remove", Variant::Ghost, None, "Remove note")).text_color(FAILED_TEXT).on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.change_draft(|d| drafts::remove(d, &at), cx);
                            this.shut_editor(window, cx);
                        },
                    ))
                });
                let add = filled_stop(ui::button("task-note-add", Variant::Primary, None, if staged { "Save note" } else { "Add note" }));
                let add = if blank || astray { off(add) } else { add.on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.add_note(window, cx))) };
                let head = div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(format!(
                        "{} · {}",
                        logic::middle(&at.path, 64),
                        line_name(at)
                    )))
                    .when(astray, |d| d.child(meta("Earlier version").id("earlier-version").flex_none().text_color(WAITING_TEXT)));
                let was = astray.then(|| {
                    let snippet = (!at.snippet.is_empty()).then(|| div().flex().child(super::evidence::code(at.snippet.trim().to_string())));
                    div().flex().flex_col().gap(px(4.)).children(snippet).child(meta("Click the line this is about now."))
                });
                body.child(head).children(was).child(field).child(actions().children(remove).child(div().flex_1()).child(cancel).child(add))
            }
            Editing::Back => {
                let most = (window.viewport_size().height.as_f32() * 0.4 - 190.).max(64.);
                let list = self.staged_notes(drafts::added(draft).count(), most, cx);
                let wrong = page.handin.as_ref().is_some_and(|h| h.checks.iter().any(|c| c.status == "failed"));
                let failing = failing(t.changes.as_ref());
                let more = (!failing.is_empty() && !draft.back.contains(&failing)).then(|| {
                    stop(small("task-back-failing", Variant::Secondary, None, "Send back the failing checks")).on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            let failing = failing.clone();
                            this.change_draft(|d| d.back = [d.back.trim(), &failing].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"), cx);
                            this.open_editor(Editing::Back, window, cx);
                        },
                    ))
                });
                let sending = acts::pending(t).is_some_and(|c| matches!(c, Change::SendBack { .. }));
                let send = filled_stop(ui::button("task-back-send", Variant::Primary, None, if sending { "Sending…" } else { "Send back" }));
                let ready = !sending && !away && page.offers("sendback") && drafts::sendable(draft, now);
                let send = if ready { send.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send_task_back(cx))) } else { off(send) };
                let overtaken = drafts::overtaken(draft, now).map(|said| {
                    let review = small("task-review-round", Variant::Secondary, None, format!("Review round {}", now.round));
                    div()
                        .id("send-back-stale")
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.))
                        .child(note(said).min_w_0().text_color(WAITING_TEXT))
                        .child(review.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.review_round(cx))))
                });
                body.children(list)
                    .child(field)
                    .when(wrong, |d| d.child(meta("Failed checks will be included.")))
                    .children(overtaken)
                    .child(actions().children(more).child(div().flex_1()).child(cancel).child(sent_by("send-back-sending", sending, send)))
            }
            Editing::Comment => {
                let sending = t.sending.iter().any(|s| (s.failed.is_none() || acts::lost(s)) && matches!(s.change, Change::Comment { .. }));
                let send = filled_stop(ui::button("task-comment-send", Variant::Primary, None, if sending { "Sending…" } else { "Send comment" }));
                let send = if blank || sending || away || !page.offers("comment") {
                    off(send)
                } else {
                    send.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send_task_comment(cx)))
                };
                body.child(field)
                    .children(foot.changed.then(|| note("This task changed. Check your comment before sending.").id("comment-stale").text_color(WAITING_TEXT)))
                    .child(actions().child(div().flex_1()).child(cancel).child(sent_by("comment-sending", sending, send)))
            }
            Editing::Memory(m) => {
                let keep = filled_stop(ui::button("task-memory-save", Variant::Primary, None, "Remember"));
                let m = m.clone();
                let keep = if blank {
                    off(keep)
                } else {
                    keep.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        let text = this.bot_screens.tasks.footer.input.read(cx).value().trim().to_string();
                        this.remember(WorkMemory { text, ..m.clone() }, cx);
                        this.shut_editor(window, cx);
                    }))
                };
                body.child(field).child(actions().child(div().flex_1()).child(cancel).child(keep))
            }
        };
        let kind = match editing {
            Editing::Note(_) => "note",
            Editing::Back => "back",
            Editing::Comment => "comment",
            Editing::Memory(_) => "memory",
        };
        let offline = page.copy.then(|| note(self.host_said(&page.row.host)).id("task-editor-offline").pb(px(6.)).text_color(TEXT_BODY));
        let body = div().id(SharedString::from(format!("task-editor-{kind}"))).children(offline).child(body);
        let entering = foot.opened.is_some_and(|at| at.elapsed() < OPENS);
        if !entering {
            return body.into_any_element();
        }
        body.relative()
            .with_animation(("task-editor-in", foot.openings), Animation::new(OPENS).with_easing(ease_out_quint()), |d, t| d.opacity(t).top(px(8. * (1. - t))))
            .into_any_element()
    }

    /// The notes that go with the send back, at most `most` high; only the rows in view are built.
    fn staged_notes(&self, n: usize, most: f32, cx: &mut Context<Self>) -> Option<Div> {
        let handle = &self.bot_screens.tasks.footer.staged;
        let scrolls = n as f32 * STAGED > most;
        let path = if self.paper_width() < 520. { 16 } else { 40 };
        let rows = cx.processor(move |this: &mut Desktop, range: std::ops::Range<usize>, _, cx| {
            let Some((key, t)) = this.picked_task() else { return Vec::new() };
            let draft = this.task_draft(key);
            drafts::added(&draft)
                .enumerate()
                .skip(range.start)
                .take(range.len())
                .map(|(i, n)| staged(n, i, path, t, cx).when(scrolls, |d| d.pr(px(SCROLLBAR))))
                .collect::<Vec<_>>()
        });
        let list = uniform_list("task-staged", n, rows).size_full().track_scroll(handle);
        (n > 0).then(|| div().relative().h(px((n as f32 * STAGED).min(most))).child(list).vertical_scrollbar(handle))
    }

    /// Puts the note editor on a line the owner pressed.
    pub(super) fn note_line(&mut self, at: WorkNote, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, t)) = self.picked_task() else { return };
        let (draft, now, foot) = (self.task_draft(key), acts::at(t), &self.bot_screens.tasks.footer);
        let open = match &foot.editing {
            Some(Editing::Note(old)) => foot.moving.clone().or_else(|| drafts::astray(&draft, old, now).then(|| old.clone())),
            _ => None,
        };
        let old = open.or_else(|| drafts::astray(&draft, &at, now).then(|| at.clone()));
        let Some(old) = old else {
            if drafts::full(&draft) && !drafts::is_added(&draft, &at) {
                return self.fail(format!("Send up to {} line notes at once.", drafts::MOST_NOTES), cx);
            }
            return self.open_editor(Editing::Note(at), window, cx);
        };
        let text = drafts::text(&draft, &old);
        self.open_editor(Editing::Note(at), window, cx);
        let foot = &mut self.bot_screens.tasks.footer;
        foot.moving = Some(old);
        foot.input.update(cx, |s, cx| restore(s, text, window, cx));
    }

    /// Moves the planned task on the page one place in its bot's queue.
    pub(super) fn move_task(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some((key, t)) = self.picked_task() else { return };
        let Some(page) = &t.page else { return };
        let known = self.agents.work.tasks.values().filter_map(|t| t.row.as_ref());
        if let Some(before) = logic::step_before(&page.row, known, up) {
            let key = key.clone();
            self.act_on_task(&key, Change::Move { before }, Then::Nothing, cx);
        }
    }

    /// What was just done, over the footer for a moment.
    pub(super) fn task_receipt(&mut self) -> AnyElement {
        let Some(r) = &self.bot_screens.tasks.receipt else { return Empty.into_any_element() };
        let check = r.check.then(|| {
            div().size(px(22.)).flex().flex_none().items_center().justify_center().child(div().with_animation(
                ("task-receipt-check", r.n),
                Animation::new(Duration::from_millis(420)),
                |d, t| d.child(ui::seal(16. * crate::star::pop(t))),
            ))
        });
        let line = div()
            .relative()
            .max_w_full()
            .px(px(16.))
            .py(px(9.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(16.))
            .bg(POPOVER)
            .shadow(vec![ui::ring(SEPARATOR, 1.), ui::shadow(SHADOW, 6., 20.)])
            .text_size(px(13.))
            .line_height(px(19.))
            .text_color(TEXT)
            .children(check)
            .child(div().id(SharedString::from(format!("task-receipt-{}", r.of))).min_w_0().truncate().child(r.text.clone()));
        // Kept for the receipt's whole life: taking it off would give the check a new identity and replay its pop.
        let line = line.with_animation(("task-receipt", r.n), Animation::new(OPENS).with_easing(ease_out_quint()), |d, t| d.opacity(t).top(px(8. * (1. - t))));
        div().size_full().px(px(16.)).pb(px(12.)).flex().items_end().justify_center().child(line).into_any_element()
    }
}

/// A note that goes with the send back, its path at most `path` long; its place opens it again.
fn staged(d: &DraftNote, i: usize, path: usize, t: &WorkCache, cx: &mut Context<Desktop>) -> Stateful<Div> {
    let n = &d.note;
    let (at, gone) = (n.clone(), n.clone());
    let place = format!("{} · {}", logic::middle(&n.path, path), line_name(n));
    let branch = t.changes.as_ref().and_then(|c| c.branches.iter().position(|b| b.id == n.branch_id));
    div()
        .id(SharedString::from(ids::note(n)))
        .w_full()
        .h(px(STAGED))
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(px(12.))
        .child(link_row(("task-staged-place", i)).font_family(code_font()).text_color(TEXT).child(place).on_click(cx.listener(
            move |this, _: &ClickEvent, window, cx| {
                if let Some(b) = branch {
                    this.show_file(b, &at.path, cx);
                }
                this.open_editor(Editing::Note(at.clone()), window, cx);
            },
        )))
        .child(div().flex_1().min_w_0().truncate().text_color(TEXT_BODY).child(n.text.clone()))
        .when(drafts::earlier(d, acts::at(t)), |d| d.child(meta("Earlier version").flex_none().text_color(WAITING_TEXT)))
        .child(
            stop(ui::icon_button_sized(("task-staged-remove", i), "x", 22., TEXT_2))
                .tooltip(|window, cx| Tooltip::new("Remove note").build(window, cx))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.change_draft(|d| drafts::remove(d, &gone), cx))),
        )
}

#[cfg(test)]
mod tests {
    use super::{WorkCache, WorkChanges, WorkRow, WorkTask, failing, pin, usual};
    use agents::bots::work::{WorkBranch, WorkCheckRun, WorkPr};

    #[test]
    fn only_the_checks_that_failed_are_sent_back() {
        let run = |name: &str, outcome: &str| WorkCheckRun { name: name.into(), outcome: outcome.into(), url: format!("https://ci/{name}") };
        let pr = WorkPr { runs: vec![run("lint", "passed"), run("e2e", "failed")], ..Default::default() };
        let changes = WorkChanges { branches: vec![WorkBranch { pr: Some(pr), ..Default::default() }], ..Default::default() };
        assert_eq!(failing(Some(&changes)), "e2e https://ci/e2e");
        assert_eq!(failing(None), "");
    }

    #[test]
    fn a_comment_outlives_a_commit_but_not_a_round_or_a_state() {
        let page = |state: &str, round, revision: &str| {
            let row = WorkRow { state: state.into(), round, ..Default::default() };
            pin(&WorkCache { page: Some(WorkTask { row, revision: revision.into(), ..Default::default() }), ..Default::default() })
        };
        assert_eq!(page("review", 2, "9f2c"), page("review", 2, "c41d"));
        assert!(page("review", 2, "9f2c") != page("review", 3, "9f2c") && page("review", 2, "9f2c") != page("closed", 2, "9f2c"));
    }

    #[test]
    fn what_an_offline_task_dims_is_what_it_would_offer() {
        let row = |state: &str, reason: &str| usual(&WorkRow { state: state.into(), reason: reason.into(), ..Default::default() }).to_vec();
        assert_eq!(row("needs", "question"), ["comment", "stop"]);
        assert_eq!(row("needs", "branch_gone"), ["comment", "sendback", "retry"]);
        assert_eq!(row("needs", "stopped"), ["comment", "sendback"]);
    }
}
