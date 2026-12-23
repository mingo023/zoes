//! Who worked on a task and what happened: its runs, its activity and its comments.

use super::blocks::Fold;
use super::footer::Editing;
use super::logic;
use super::page::{clock, link_row, meta, note, prose, quoted, small};
use super::{Menu, evidence::code};
use crate::desktop::Desktop;
use crate::modals::focus::stop;
use agents::bots::work::{WorkCache, WorkEvent, WorkMemory, WorkRun, WorkTask};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Value, json};
use theme::*;
use ui::{Mood, StatusMark, Variant};
use workspace::{Panel, Place};

/// A run's state in words, and the dot beside it.
fn run_state(state: &str) -> (&str, StatusMark) {
    match state {
        "starting" => ("Starting", StatusMark::Ring(WORKING)),
        "working" => ("Working", StatusMark::Dot(WORKING)),
        "asking" => ("Needs you", StatusMark::Dot(WAITING_TEXT)),
        "done" => ("Done", StatusMark::Dot(SUCCESS_TEXT)),
        "failed" => ("Failed", StatusMark::Dot(FAILED_TEXT)),
        "stopped" => ("Stopped", StatusMark::Ring(TEXT_2)),
        other => (other, StatusMark::None),
    }
}

/// What an event says happened, before its own words.
fn happened(e: &WorkEvent) -> String {
    let what = match e.kind.as_str() {
        "opened" => "Opened task",
        "queued" => "Queued",
        "started" => "Started",
        "question" => "Asked a question",
        "permission" => "Requested permission",
        "answered" => "Answered",
        "handed_in" => return format!("Handed in round {}", e.round),
        "sent_back" => "Sent back",
        "commented" => "Commented",
        "reported" => "Reported back",
        "reminded" => "Asked for a hand-in",
        "skipped" => "Skipped · Previous task still open",
        "approved" => "Approved",
        "merged" => "PR merged",
        "stopped" => "Stopped",
        "failed" => "Failed",
        "closed" => "Closed",
        "reopened" => "Reopened",
        "crashed" => "Zoes restarted",
        "command" => return format!("Ran {}", crate::util::first_line(&e.text)),
        "file" if !e.file.is_empty() => return format!("Changed {}", e.file),
        "step" | "file" => return e.text.clone(),
        other => other,
    };
    what.into()
}

/// The rest of an event, for the row that opens; none when its line said it all.
fn rest(e: &WorkEvent) -> Option<&str> {
    let said = happened(e);
    let more = !e.text.is_empty() && e.kind != "step" && !said.ends_with(&e.text) && e.text != said && !(e.kind == "command" && !e.text.contains('\n'));
    (more && e.kind != "opened").then_some(e.text.as_str())
}

impl Desktop {
    pub(super) fn run_row(&self, page: &WorkTask, i: usize, cx: &mut Context<Self>) -> Div {
        let Some(run) = page.runs.get(i) else { return div() };
        let fold = Fold::Run(run.id.clone());
        let open = self.bot_screens.tasks.picked.as_ref().is_some_and(|k| self.bot_screens.tasks.reader.view(k).open.contains(&fold));
        let own = matches!(run.kind.as_str(), "own" | "handoff");
        let who = if own { self.bot_named(if run.actor.is_empty() { &page.row.bot_id } else { &run.actor }) } else { (run.name.clone(), Default::default()) };
        let lead = if own { ui::mascot(who.1, 24., Mood::Idle).into_any_element() } else { provider_icon(&run.agent, 16., TEXT).into_any_element() };
        let (word, mark) = run_state(&run.state);
        let settled = run.state == "done";
        let narrow = self.paper_width() < 520.;
        let facts = logic::run_facts(run, logic::said_above(page));
        let name = div().min_w_0().text_color(TEXT).child(format!("{} · {}", who.0, provider_name(&run.agent)));
        let state = (!settled).then(|| ui::status_pill(word.to_string(), mark));
        let continued = run.continued.then(|| meta("Continued by a new worker").id("task-continued"));
        let line = || div().flex().flex_wrap().items_center().gap(px(8.));
        // Narrow, who did it goes over how it went and what it used.
        let said = if narrow {
            let how = line().children(state).children(continued).child(meta(facts).min_w_0());
            div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(name).child(how)
        } else {
            line().flex_1().min_w_0().child(name.truncate()).children(state).children(continued).child(div().flex_1()).child(meta(facts))
        };
        // Both slots are as tall as the first line, which the icons sit on.
        let slot = || div().h(px(19.)).flex().flex_none().items_center().justify_center();
        let head = stop(div().id(SharedString::from(format!("task-run-{}", run.id))))
            .min_h(px(40.))
            .py(px(6.))
            .px(px(4.))
            .mx(px(-4.))
            .flex()
            .map(|d| if narrow { d.items_start() } else { d.items_center() })
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(FILL_1))
            .text_size(px(13.))
            .line_height(px(19.))
            .child(slot().w(px(24.)).child(lead))
            .child(said)
            .child(slot().w(px(12.)).child(ui::disclosure(open, 12., TEXT_2)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.fold_task(fold.clone(), cx)));
        let body = open.then(|| self.run_body(run, cx));
        div().when(i > 0, |d| d.border_t_1().border_color(SEPARATOR)).child(head).children(body)
    }

    fn run_body(&self, run: &WorkRun, cx: &mut Context<Self>) -> Div {
        let session = small(
            SharedString::from(format!("task-session-{}", run.id)),
            Variant::Secondary,
            None,
            if run.session_open { "Open session" } else { "Session closed" },
        );
        let session = if run.session_open {
            let id = run.session_id.clone();
            session.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.focus_agent(&id, window, cx)))
        } else {
            super::page::off(session)
        };
        let tree = (!run.tree.is_empty() || !run.branch.is_empty()).then(|| {
            let label = if run.tree_open { "Worktree" } else { "Worktree removed" };
            let button = small(SharedString::from(format!("task-tree-{}", run.id)), Variant::Secondary, Some("worktree"), label);
            if !run.tree_open {
                return super::page::off(button).into_any_element();
            }
            let which = Menu::Tree(run.id.clone());
            let menu = (self.bot_screens.tasks.menu == Some(which.clone())).then(|| {
                let row = |id: &'static str, glyph, label, how: TreePlace| {
                    let tree = run.tree.clone();
                    stop(ui::menu_row(id, glyph, label, None))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_run_tree(&tree, how, window, cx)))
                        .into_any_element()
                };
                let rows = vec![
                    row("task-tree-editor", "code", "Editor", TreePlace::Editor),
                    row("task-tree-terminal", "terminal", "Terminal", TreePlace::Terminal),
                    row("task-tree-changes", "diff-multiple", "Changes", TreePlace::Changes),
                ];
                self.task_menu("task-tree-menu", 180., rows, cx)
            });
            self.menu_anchor(button, which, menu, cx).into_any_element()
        });
        let when = if run.ended_at > 0 { format!("{} to {}", clock(run.started_at), clock(run.ended_at)) } else { format!("Since {}", clock(run.started_at)) };
        div()
            .pl(px(32.))
            .pb(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().flex_wrap().items_center().gap(px(8.)).child(meta(when)).when(!run.branch.is_empty(), |d| {
                d.child(div().flex().items_center().gap(px(4.)).child(icon("branch", 13., TEXT_2)).child(meta(run.branch.clone())))
            }))
            .when(!run.error.is_empty(), |d| d.child(note(run.error.clone()).text_color(FAILED_TEXT)))
            .when(!run.report.is_empty(), |d| d.child(prose(format!("task-report-{}", run.id), &run.report)))
            .when(run.log_gone, |d| d.child(note("The full log is no longer available.").id("task-log-gone")))
            .child(div().flex().flex_wrap().gap(px(8.)).child(session).children(tree))
    }

    pub(super) fn event_row(&self, t: &WorkCache, i: usize, cx: &mut Context<Self>) -> Div {
        let Some(e) = t.events.get(i) else { return div() };
        let fold = Fold::Event(e.id.clone());
        let more = rest(e);
        let expands = more.is_some() || !e.result.is_empty();
        let open = expands && self.bot_screens.tasks.picked.as_ref().is_some_and(|k| self.bot_screens.tasks.reader.view(k).open.contains(&fold));
        let narrow = self.paper_width() < 520.;
        let said = div().min_w_0().text_color(TEXT_BODY).child(happened(e));
        let at = div().flex_none().text_size(px(12.)).text_color(TEXT_2).child(clock(e.at));
        let more_mark = expands.then(|| div().h(px(if narrow { 17. } else { 19. })).flex().flex_none().items_center().child(ui::disclosure(open, 12., TEXT_2)));
        let line =
            div().id(SharedString::from(format!("task-event-{}", e.id))).min_h(px(27.)).px(px(12.)).py(px(4.)).flex().text_size(px(13.)).line_height(px(19.));
        let line = if narrow {
            // Who and when over what happened, which gets the whole width.
            let whole = SharedString::from(e.actor.name.clone());
            let actor = div().id("task-event-actor").min_w_0().truncate().child(e.actor.name.clone());
            let actor = actor.tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx));
            let head = div().flex().items_center().gap(px(8.)).text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2);
            line.flex_col().child(head.child(actor).child(at).child(div().flex_1()).children(more_mark)).child(said)
        } else {
            let actor = div().flex_none().text_color(TEXT_2).child(e.actor.name.clone());
            line.items_start().gap(px(8.)).child(actor).child(said.flex_1()).child(at).children(more_mark)
        };
        let line = line.when(expands, |d| {
            d.cursor_pointer().hover(|s| s.bg(FILL_1)).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.fold_task(fold.clone(), cx)))
        });
        let body = open.then(|| {
            div()
                .px(px(12.))
                .pb(px(8.))
                .flex()
                .flex_col()
                .items_start()
                .gap(px(6.))
                .children(more.map(|text| {
                    if e.kind == "command" {
                        code(text.to_string()).into_any_element()
                    } else {
                        prose(format!("task-event-text-{}", e.id), text).into_any_element()
                    }
                }))
                .when(!e.result.is_empty(), |d| d.child(note(e.result.clone())))
        });
        div().border_l_1().border_color(SEPARATOR_STRONG).child(line).children(body)
    }

    pub(super) fn comment_row(&self, t: &WorkCache, i: usize, cx: &mut Context<Self>) -> Div {
        let Some(c) = t.comments.get(i) else { return div() };
        let sent_back = c.kind == "sendback";
        let place = |n: usize| {
            let note = &c.notes[n];
            let known =
                t.changes.as_ref().and_then(|ch| ch.branches.iter().position(|b| b.id == note.branch_id && b.files.iter().any(|f| f.path == note.path)));
            let path = note.path.clone();
            let jump = link_row(SharedString::from(format!("task-note-{}-{n}", c.id)))
                .font_family(code_font())
                .text_size(px(12.))
                .text_color(TEXT)
                .child(format!("{}:{}", logic::middle(&note.path, 48), note.line));
            let jump = match known {
                Some(b) => jump.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.show_file(b, &path, cx))),
                None => jump.cursor_default(),
            };
            quoted().py(px(2.)).flex().flex_col().gap(px(2.)).child(div().flex().child(jump)).child(prose(format!("task-note-text-{}-{n}", c.id), &note.text))
        };
        div()
            .pb(px(14.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().text_size(px(13.)).line_height(px(19.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(c.name.clone()))
                    .when(sent_back, |d| d.child(meta(format!("Sent back round {}", c.round))))
                    .child(meta(clock(c.at))),
            )
            .when(!c.text.is_empty(), |d| d.child(prose(format!("task-comment-{}", c.id), &c.text)))
            .children((0..c.notes.len()).map(place))
    }

    pub(super) fn memory_row(&self, page: &WorkTask, i: usize, cx: &mut Context<Self>) -> Div {
        let Some(m) = page.memory.get(i) else { return div() };
        let button = |id: &'static str, v, label, act: fn(&mut Self, WorkMemory, &mut Window, &mut Context<Self>), cx: &mut Context<Self>| {
            let m = m.clone();
            small((id, i), v, None, label).on_click(cx.listener(move |this, _: &ClickEvent, window, cx| act(this, m.clone(), window, cx)))
        };
        let buttons = (!page.copy).then(|| {
            div()
                .pt(px(4.))
                .flex()
                .gap(px(8.))
                .child(button("task-memory-keep", Variant::Primary, "Remember", |d, m, _, cx| d.remember(m, cx), cx))
                .child(button("task-memory-edit", Variant::Secondary, "Edit", |d, m, window, cx| d.open_editor(Editing::Memory(m), window, cx), cx))
                .child(button(
                    "task-memory-drop",
                    Variant::Ghost,
                    "Dismiss",
                    |d, m, _, cx| {
                        d.outbox.local.draft_dismiss(&m.id);
                        cx.notify();
                    },
                    cx,
                ))
        });
        super::page::well()
            .child(super::page::chip(if m.project.is_empty() { "Suggested memory".to_string() } else { format!("Suggested memory · {}", m.project) }))
            .when(!m.quote.is_empty(), |d| d.child(note(format!("You wrote “{}”", m.quote))))
            .child(prose(format!("task-memory-{}", m.id), &m.text))
            .children(buttons)
    }

    /// Keeps a suggested memory, in the words `m` has.
    pub(super) fn remember(&mut self, m: WorkMemory, cx: &mut Context<Self>) {
        let Some((key, t)) = self.picked_task() else { return };
        let as_is = t.page.iter().flat_map(|p| &p.memory).any(|p| *p == m);
        let edits = if as_is { Value::Null } else { json!({ "memory": { "text": m.text, "quote": m.quote, "project": m.project, "botTask": key.task } }) };
        self.outbox.local.draft_accept(&m.id, edits);
        self.turn_page(
            |v| {
                v.remembered.retain(|r| r.id != m.id);
                v.remembered.push(m);
            },
            cx,
        );
    }

    /// Opens a run's worktree where the owner asked.
    fn open_run_tree(&mut self, tree: &str, how: TreePlace, window: &mut Window, cx: &mut Context<Self>) {
        self.bot_screens.tasks.menu = None;
        self.show_tree(tree, cx);
        window.focus(&self.root, cx);
        match how {
            TreePlace::Editor => self.show_panel(Panel::Files, cx),
            TreePlace::Terminal => self.new_shell(Place::Pane(None), cx),
            TreePlace::Changes => self.open_changes(None, false, cx),
        }
        cx.notify();
    }
}

#[derive(Clone, Copy)]
enum TreePlace {
    Editor,
    Terminal,
    Changes,
}

#[cfg(test)]
mod tests {
    use super::{WorkEvent, happened, rest};

    fn event(kind: &str, text: &str) -> WorkEvent {
        WorkEvent { kind: kind.into(), text: text.into(), round: 2, ..Default::default() }
    }

    #[test]
    fn an_event_reads_as_what_happened() {
        let said = |kind: &str, text: &str| happened(&event(kind, text));
        assert_eq!(said("command", "npm test\n--watch"), "Ran npm test");
        assert_eq!(said("handed_in", "It works"), "Handed in round 2");
        assert_eq!(said("step", "Reading the cart"), "Reading the cart");
        assert_eq!(said("napped", ""), "napped");
    }

    #[test]
    fn an_event_opens_only_when_it_has_more_to_say() {
        assert_eq!(rest(&event("question", "Which orders?")), Some("Which orders?"));
        assert_eq!(rest(&event("step", "Reading the cart")), None);
        assert_eq!(rest(&event("command", "npm test")), None);
        assert_eq!(rest(&event("command", "npm test\n--watch")), Some("npm test\n--watch"));
    }
}
