//! What a task changed: each branch with its commits and pull request, its files, and the one file whose diff shows.

use super::acts;
use super::blocks::{self, Fold};
use super::drafts;
use super::footer::Editing;
use super::ids;
use super::logic;
use super::page::{chip, link_row, note, off, retry_row, small};
use crate::desktop::Desktop;
use crate::git_ui::diff;
use crate::modals::focus::{self, stop};
use crate::syntax::Spans;
use agents::bots::work::{Change, Part, PatchKey, Scope, TaskKey, WorkBranch, WorkCache, WorkFileChange, WorkLine, WorkNote, WorkPatch};
use git::{Kind, Line};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use std::rc::Rc;
use theme::*;
use ui::Variant;

/// A diff row's height, and the most of a diff the page shows at once.
const ROW: f32 = 20.;
const MOST: f32 = 320.;
/// Under this width of paper the diff's gutter tightens and the scope goes under its heading.
const NARROW: f32 = 520.;

/// A file's diff ready to draw, and the patch it was made from.
pub(super) struct Shown {
    of: WorkPatch,
    lines: Rc<Vec<Line>>,
    colors: Rc<Vec<Spans>>,
    widest: Option<usize>,
}

impl Shown {
    fn read(of: WorkPatch) -> (WorkPatch, Vec<Line>, Vec<Spans>) {
        let lines = lines(&of.lines);
        let colors = colors(&of.path, &lines);
        (of, lines, colors)
    }
}

/// pocketd's rows as the diff view's lines.
fn lines(rows: &[WorkLine]) -> Vec<Line> {
    let kind = |k: &str| match k {
        "h" => Kind::Hunk,
        "a" => Kind::Add,
        "d" => Kind::Del,
        _ => Kind::Context,
    };
    rows.iter().map(|r| Line { kind: kind(&r.k), old: r.o.map(|n| n as usize), new: r.n.map(|n| n as usize), text: r.t.clone() }).collect()
}

/// Each line's colours. A diff has gaps, so its lines are coloured under their own numbering.
fn colors(path: &str, lines: &[Line]) -> Vec<Spans> {
    let mut local = lines.to_vec();
    let (mut old, mut new) = (String::new(), String::new());
    for (i, l) in local.iter_mut().enumerate() {
        for (n, side) in [(&mut l.old, &mut old), (&mut l.new, &mut new)] {
            if n.is_some() {
                *n = Some(i + 1);
                side.push_str(&l.text);
            }
            side.push('\n');
        }
    }
    let (before, after) = diff::syntax(path, &old, &new);
    diff::highlights(&local, &before, &after)
}

fn letter(status: &str) -> &'static str {
    match status {
        "A" | "?" => "New",
        "D" => "Deleted",
        "R" => "Renamed",
        _ => "",
    }
}

impl Desktop {
    /// Reads the diff the page shows, and lays it out off the UI thread once it is here.
    pub(super) fn read_shown_diff(&mut self, key: &TaskKey, cx: &mut Context<Self>) {
        let Some(cache) = self.agents.work.tasks.get(key) else { return };
        let Some(file) = blocks::shown_file(cache, &self.bot_screens.tasks.reader.view(key)) else { return };
        let part = Part::Patch(file.clone());
        let Some(patch) = cache.patches.get(&file) else {
            if !cache.failed.contains_key(&part) {
                self.agents.work.read(&self.outbox.local, key, part);
            }
            return;
        };
        let at = (key.clone(), file);
        if self.bot_screens.tasks.reader.diffs.get(&at).is_some_and(|s| s.of == *patch) {
            return;
        }
        let patch = patch.clone();
        let made = cx.background_spawn(async move { Shown::read(patch) });
        cx.spawn(async move |this, cx| {
            let (of, lines, colors) = made.await;
            this.update(cx, |d, cx| {
                let still = d.agents.work.tasks.get(&at.0).and_then(|t| t.patches.get(&at.1)) == Some(&of);
                if !still {
                    return;
                }
                let widest = (0..lines.len()).max_by_key(|i| lines[*i].text.len());
                let reader = &mut d.bot_screens.tasks.reader;
                reader.diffs.insert(at, Shown { of, lines: lines.into(), colors: colors.into(), widest });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Colours the diffs again for a new theme; their lines stay where they are.
    pub(crate) fn recolor_task_diffs(&mut self, cx: &mut Context<Self>) {
        for shown in self.bot_screens.tasks.reader.diffs.values_mut() {
            (shown.of, shown.colors) = Default::default();
        }
        if let Some(key) = self.bot_screens.tasks.picked.clone() {
            self.read_shown_diff(&key, cx);
        }
    }

    /// The heading with its total lines and files, and which of them show: under it on a narrow page.
    pub(super) fn changes_head(&self, title: Div, t: &WorkCache, cx: &mut Context<Self>) -> Div {
        let scope = t.changes_of.1;
        let row = title.children(t.changes.as_ref().map(|c| {
            let files: usize = c.branches.iter().map(|b| b.files.len()).sum();
            ui::change_size(c.added, c.removed, files as u32, 12.).font_family(ui_font()).line_height(px(17.))
        }));
        let moved = t.page.as_ref().is_some_and(|p| p.row.changed_since && p.row.state == "review" && t.round == 0);
        let row = row.when(moved, |d| d.child(chip("Changed since hand-in").id("task-changed-since").text_color(WAITING_TEXT)));
        let later = t.page.as_ref().is_some_and(|p| p.row.round > 1) && t.round == 0;
        if !later || t.changes.as_ref().is_some_and(|c| c.rewritten) {
            return row;
        }
        let pick = cx.listener(|this, scope: &Scope, _, cx| {
            if let Some(key) = this.bot_screens.tasks.picked.clone() {
                this.agents.work.changes(&this.outbox.local, &key, 0, *scope);
                this.settle_task_page(false, cx);
                cx.notify();
            }
        });
        let switch = ui::segmented_control("task-scope", &[(Scope::Round, "Since you sent it back"), (Scope::All, "Everything")], scope, true, pick);
        match self.paper_width() < NARROW {
            true => div().child(row).child(div().flex().pb(px(8.)).child(switch)),
            false => row.child(div().flex_1()).child(switch),
        }
    }

    pub(super) fn branch_row(&self, t: &WorkCache, b: usize, cx: &mut Context<Self>) -> Div {
        let Some(branch) = t.changes.as_ref().and_then(|c| c.branches.get(b)) else { return div() };
        let view = self.bot_screens.tasks.picked.as_ref().map(|k| self.bot_screens.tasks.reader.view(k)).unwrap_or_default();
        let (commits, runs) = (Fold::Commits(branch.id.clone()), Fold::PrRuns(branch.id.clone()));
        let range = format!("{} → {}", logic::short(&branch.base), logic::short(&branch.head));
        let row = div()
            .pt(px(if b == 0 { 0. } else { 10. }))
            .pb(px(6.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.))
            .line_height(px(17.))
            .text_color(TEXT_2)
            .child(icon("branch", 14., TEXT_2))
            .child(div().min_w_0().truncate().text_color(TEXT_BODY).child(branch.branch.clone()))
            .child("·");
        let range = match branch.commits.len() {
            0 => div().child(range).into_any_element(),
            n => {
                let open = view.open.contains(&commits);
                link_row(("task-commits", b))
                    .child(range)
                    .child("·")
                    .child(crate::util::plural(n, "commit", "commits"))
                    .child(ui::disclosure(open, 11., TEXT_2))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.fold_task(commits.clone(), cx)))
                    .into_any_element()
            }
        };
        let Some(pr) = &branch.pr else { return row.child(range) };
        let (state, glyph) = pr_state(&pr.state, pr.draft);
        let url = pr.url.clone();
        let row = row.child(range).child(
            link_row(("task-pr", b))
                .ml(px(6.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(TEXT_BODY)
                .child(icon(glyph, 14., TEXT_2))
                .child(format!("#{} · {state}", pr.number))
                .on_click(move |_, _, cx| cx.open_url(&url)),
        );
        let row = row.children(self.task_merge_button(t, branch, cx));
        if !pr.problem.is_empty() {
            return row.child("Couldn’t update the pull request.");
        }
        if pr.runs.is_empty() {
            return row;
        }
        let open = view.open.contains(&runs);
        row.child(
            link_row(("task-pr-runs", b))
                .child(pr_checks(pr.runs.iter().map(|r| r.outcome.as_str()), self.paper_width() < NARROW))
                .child(ui::disclosure(open, 11., TEXT_2))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.fold_task(runs.clone(), cx))),
        )
    }

    /// Merges the branch's pull request, beside it.
    fn task_merge_button(&self, t: &WorkCache, branch: &WorkBranch, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let page = t.page.as_ref().filter(|p| p.offers("merge") && t.round == 0)?;
        branch.pr.as_ref().filter(|p| p.state == "OPEN")?;
        let merging = acts::pending(t).is_some_and(|c| matches!(c, Change::Merge { branch: b, .. } if *b == branch.id));
        let b = small(SharedString::from(format!("task-merge-{}", branch.id)), Variant::Secondary, None, if merging { "Merging…" } else { "Merge" });
        if acts::pending(t).is_some() || page.copy {
            return Some(off(b));
        }
        let id = branch.id.clone();
        Some(b.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.ask_merge(&id, window, cx))))
    }

    pub(super) fn fold_task(&mut self, fold: Fold, cx: &mut Context<Self>) {
        self.turn_page(
            |v| {
                if !v.open.remove(&fold) {
                    v.open.insert(fold);
                }
            },
            cx,
        );
    }

    pub(super) fn commit_row(&self, t: &WorkCache, b: usize, i: usize) -> Div {
        let Some(c) = t.changes.as_ref().and_then(|c| c.branches.get(b)?.commits.get(i)) else { return div() };
        div()
            .pl(px(20.))
            .pb(px(4.))
            .flex()
            .gap(px(8.))
            .text_size(px(12.))
            .line_height(px(17.))
            .text_color(TEXT_2)
            .child(div().flex_none().font_family(code_font()).child(logic::short(&c.sha)))
            .child(div().min_w_0().truncate().text_color(TEXT_BODY).child(c.subject.clone()))
    }

    pub(super) fn pr_run_row(&self, t: &WorkCache, b: usize, i: usize) -> Div {
        let Some(run) = t.changes.as_ref().and_then(|c| c.branches.get(b)?.pr.as_ref()?.runs.get(i)) else { return div() };
        let (mark, word, color) = outcome(&run.outcome);
        let row = div()
            .pl(px(20.))
            .pb(px(4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(12.))
            .line_height(px(17.))
            .child(ui::step_mark(mark, 14.))
            .child(div().min_w_0().truncate().text_color(TEXT_BODY).child(run.name.clone()))
            .child(div().flex_none().text_color(color).child(word.to_string()));
        if run.url.is_empty() {
            return row;
        }
        let url = run.url.clone();
        row.child(
            ui::icon_button_sized(SharedString::from(format!("task-pr-run-{b}-{i}")), "external", 20., TEXT_2).on_click(move |_, _, cx| cx.open_url(&url)),
        )
    }

    /// A file's header, which opens its diff in place of the one open.
    pub(super) fn file_row(&self, t: &WorkCache, b: usize, i: usize, loose: bool, width: f32, cx: &mut Context<Self>) -> Div {
        let Some(branch) = t.changes.as_ref().and_then(|c| c.branches.get(b)) else { return div() };
        let files = if loose { &branch.uncommitted } else { &branch.files };
        let (Some(f), Some(key)) = (files.get(i), self.bot_screens.tasks.picked.as_ref()) else { return div() };
        let Some(file) = blocks::file_key(t, b, &f.path, loose) else { return div() };
        let open = blocks::shown_file(t, &self.bot_screens.tasks.reader.view(key)).as_ref() == Some(&file);
        let gone = branch.source == "saved";
        let next = if open { None } else { Some(file) };
        let name = logic::middle(&f.path, if width < 520. { 34 } else { 72 });
        let tip = SharedString::from(f.path.clone());
        let hint = open && !loose && width >= 520. && t.page.as_ref().is_some_and(|p| p.offers("sendback")) && t.round == 0;
        let head = div()
            .id(SharedString::from(format!("task-file-{b}-{i}-{loose}")))
            .when(open, |d| d.track_focus(&self.bot_screens.tasks.reader.file))
            .h(px(32.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .border_1()
            .border_color(SEPARATOR)
            .bg(FILL_1)
            .rounded_t(px(8.))
            .when(!open, |d| d.rounded_b(px(8.)))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(TEXT)
            .when(!gone, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(FILL_2))
                    .child(ui::disclosure(open, 14., TEXT_BODY))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.bot_screens.tasks.reader.line = None;
                        this.turn_page(|v| v.file = Some(next.clone()), cx);
                    }))
                    .map(stop)
            })
            .child(div().min_w_0().truncate().child(name))
            .child(div().flex_none().font_weight(FontWeight::NORMAL).text_size(px(12.)).text_color(TEXT_2).child(letter(&f.status)))
            .child(div().flex_1())
            .when(hint, |d| {
                d.child(div().flex_none().text_size(px(12.)).font_weight(FontWeight::NORMAL).text_color(TEXT_2).child("Click a line number to add a note"))
            })
            .when(!hint, |d| d.children(size(f)))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx));
        div().when(!open, |d| d.pb(px(6.))).child(head)
    }

    /// The open file's diff: its own scroll area, at most 320 high, that keeps the wheel until its end.
    pub(super) fn diff_block(&self, t: &WorkCache, file: &PatchKey, width: f32, cx: &mut Context<Self>) -> Div {
        let Some(key) = self.bot_screens.tasks.picked.clone() else { return div() };
        let frame = div()
            .mb(px(6.))
            .border_1()
            .border_t_0()
            .border_color(SEPARATOR)
            .rounded_b(px(8.))
            .overflow_hidden()
            .bg(SURFACE_SUNKEN)
            .font_family(code_font())
            .text_size(px(12.))
            .line_height(px(ROW));
        let part = Part::Patch(file.clone());
        let reader = &self.bot_screens.tasks.reader;
        let Some(shown) = reader.diffs.get(&(key.clone(), file.clone())) else {
            if let Some(page) = t.page.as_ref().filter(|p| p.copy) {
                return frame.p(px(10.)).font_family(ui_font()).child(self.needs_online(page, "diff"));
            }
            if let Some(why) = t.failed.get(&part) {
                return frame.p(px(10.)).font_family(ui_font()).child(retry_row("task-diff-retry", "Couldn’t load this diff.", &why.message, part, cx));
            }
            return frame.p(px(10.)).font_family(ui_font()).child(note("Loading diff…"));
        };
        let words = |text: String| div().p(px(10.)).font_family(ui_font()).child(note(text));
        let renamed = (!shown.of.old_path.is_empty() && shown.of.old_path != shown.of.path).then(|| words(format!("Renamed from {}", shown.of.old_path)));
        if shown.of.binary {
            return frame.children(renamed).child(words("Binary file".into()));
        }
        if shown.of.too_large {
            return frame.children(renamed).child(words("This file is too large to show here.".into()));
        }
        if shown.lines.is_empty() {
            return frame.when(renamed.is_none(), |d| d.child(words("No text changes".into()))).children(renamed);
        }
        let gutter = if width < NARROW { 76. } else { 96. };
        let notes = self.noted(t, &key, file);
        let desktop = cx.weak_entity();
        let (rows, colors) = (shown.lines.clone(), shown.colors.clone());
        let (at, gutter_focus) = (reader.line, reader.gutter.clone());
        let head = t.changes.iter().flat_map(|c| &c.branches).find(|b| b.id == file.branch).map(|b| logic::short(&b.head)).unwrap_or_default();
        let list = uniform_list("task-diff", rows.len(), move |range, window, _| {
            let at = at.filter(|_| gutter_focus.is_focused(window));
            let draw = |i: usize| {
                let l = &rows[i];
                let place = notes.as_ref().and_then(|n| n.on(l));
                let noted = place.as_ref().zip(notes.as_ref()).is_some_and(|(p, n)| n.marked.contains(&(p.side == "old", p.line)));
                let press = place.map(|at| {
                    let desktop = desktop.clone();
                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        _ = desktop.update(cx, |d, cx| {
                            d.bot_screens.tasks.reader.line = Some(i);
                            d.note_line(at.clone(), window, cx);
                        })
                    }
                });
                diff_line(l, colors.get(i).cloned().unwrap_or_default(), i, gutter, noted, at == Some(i), press).id(ids::line(&head, l, i))
            };
            range.map(draw).collect::<Vec<_>>()
        })
        .track_scroll(&reader.diff)
        .with_width_from_item(shown.widest)
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .size_full()
        .on_scroll(ui::nested_scroll::inner_wheel(&reader.diff, &reader.diff_wheel, &reader.wheel));
        let cut = shown.of.truncated.map(|c| words(format!("Showing the first {} of {} lines.", c.shown, c.total)));
        let height = (shown.lines.len() as f32 * ROW).min(MOST);
        let lines = div().relative().h(px(height)).child(list).vertical_scrollbar(&reader.diff);
        let lines = lines.track_focus(&reader.gutter).on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| this.gutter_key(ev, window, cx)));
        frame.children(renamed).child(lines).children(cut)
    }

    /// Moves by line in the diff that has the focus, and opens the note on the line it is on.
    fn gutter_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, t)) = self.picked_task() else { return };
        let reader = &self.bot_screens.tasks.reader;
        let Some(file) = blocks::shown_file(t, &reader.view(key)) else { return };
        let (Some(shown), Some(notes)) = (reader.diffs.get(&(key.clone(), file.clone())), self.noted(t, key, &file)) else { return };
        if ev.keystroke.modifiers.modified() {
            return;
        }
        let takes = |i: &usize| notes.on(&shown.lines[*i]).is_some();
        let (at, count) = (reader.line, shown.lines.len());
        let to = match ev.keystroke.key.as_str() {
            "down" => (at.map_or(0, |i| i + 1)..count).find(takes),
            "up" => (0..at.unwrap_or(0).min(count)).rfind(takes),
            "enter" if ev.is_held => return cx.stop_propagation(),
            "enter" => {
                cx.stop_propagation();
                if let Some(note) = at.and_then(|i| notes.on(shown.lines.get(i)?)) {
                    self.note_line(note, window, cx);
                }
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        if let Some(to) = to {
            reader.diff.scroll_to_item(to, ScrollStrategy::Nearest);
            self.bot_screens.tasks.reader.line = Some(to);
            cx.notify();
        }
    }

    /// Where notes can go on `file`, and the lines that hold one; none on what can't be sent back from here.
    fn noted(&self, t: &WorkCache, key: &TaskKey, file: &PatchKey) -> Option<Rc<Notes>> {
        t.page.as_ref().filter(|p| p.offers("sendback") && t.round == 0 && !file.uncommitted)?;
        let head = t.changes.as_ref()?.branches.iter().find(|b| b.id == file.branch)?.head.clone();
        let draft = self.task_draft(key);
        let now = acts::at(t);
        let here = |n: &WorkNote| n.branch_id == file.branch && n.path == file.path && !drafts::astray(&draft, n, now);
        let notes = drafts::added(&draft).map(|n| &n.note).filter(|n| here(n));
        let mut marked: HashSet<(bool, u32)> = notes.map(|n| (n.side == "old", n.line)).collect();
        if let Some(Editing::Note(at)) = self.bot_screens.tasks.footer.editing.as_ref()
            && here(at)
        {
            marked.insert((at.side == "old", at.line));
        }
        Some(Rc::new(Notes { of: WorkNote { branch_id: file.branch.clone(), path: file.path.clone(), head, ..Default::default() }, marked }))
    }
}

struct Notes {
    of: WorkNote,
    /// Each line with a note: whether it is on the old side, and its number.
    marked: HashSet<(bool, u32)>,
}

impl Notes {
    /// The note a press on `l` writes: on the old line where it was deleted, else on the new one.
    fn on(&self, l: &Line) -> Option<WorkNote> {
        let (side, line) = match l.kind {
            Kind::Hunk => return None,
            Kind::Del => ("old", l.old?),
            _ => ("new", l.new?),
        };
        Some(WorkNote { side: side.into(), line: line as u32, snippet: l.text.clone(), ..self.of.clone() })
    }
}

fn size(f: &WorkFileChange) -> Option<Div> {
    (f.added + f.removed > 0).then(|| ui::diffstat(f.added as usize, f.removed as usize))
}

fn diff_line(
    l: &Line,
    colors: Spans,
    i: usize,
    gutter: f32,
    noted: bool,
    focused: bool,
    press: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
) -> Div {
    let (bg, sign, ink, text) = match l.kind {
        Kind::Hunk => (Some(FILL_1), "", TEXT_2, TEXT_2),
        Kind::Add => (Some(DIFF_ADD_BG), "+", SUCCESS_TEXT, TEXT),
        Kind::Del => (Some(DIFF_DEL_BG), "-", FAILED_TEXT, TEXT),
        Kind::Context => (None, "", TEXT_2, TEXT_BODY),
    };
    let number = |n: Option<usize>| div().w(px((gutter - 28.) / 2.)).flex_none().flex().justify_end().text_color(TEXT_2).children(n.map(|n| n.to_string()));
    let mark = div().w(px(18.)).h_full().flex().flex_none().items_center().justify_center();
    let mark = match (noted, press.is_some()) {
        (true, _) => mark.child(icon("comment", 13., TEXT)),
        (false, true) => mark.invisible().group_hover("task-gutter", |s| s.visible()).child(icon("plus", 13., TEXT_2)),
        _ => mark,
    };
    let numbers = div()
        .id(("task-gutter", i))
        .group("task-gutter")
        .w(px(gutter))
        .h_full()
        .mr(px(6.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .when(noted, |d| d.bg(ACCENT_BG))
        .when(focused, |d| d.shadow(vec![ui::ring(ACCENT_RING, 2.).inset()]).child(focus::mark("focused")))
        .child(number(l.old))
        .child(number(l.new))
        .child(mark)
        .when_some(press, |d, press| {
            let line = l.new.filter(|_| l.kind != Kind::Del).or(l.old).unwrap_or_default();
            let tip = SharedString::from(if noted { format!("Edit note on line {line}") } else { format!("Add note on line {line}") });
            d.cursor_pointer()
                .hover(|s| s.bg(ACCENT_BG))
                .on_click(press)
                .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
        });
    div()
        .h(px(ROW))
        .min_w_full()
        .pr(px(12.))
        .flex()
        .items_center()
        .when_some(bg, |d, bg| d.bg(bg))
        .child(numbers)
        .child(div().w(px(14.)).flex_none().text_color(ink).child(sign))
        .child(div().whitespace_nowrap().text_color(text).child(StyledText::new(SharedString::from(l.text.clone())).with_highlights(colors)))
}

fn pr_state(state: &str, draft: bool) -> (String, &'static str) {
    match state {
        "MERGED" => ("Merged".into(), "merge"),
        "CLOSED" => ("Closed".into(), "pull-request-closed"),
        "OPEN" if draft => ("Draft".into(), "pull-request-draft"),
        "OPEN" => ("Open".into(), "pull-request"),
        other => (other.into(), "pull-request"),
    }
}

fn outcome(said: &str) -> (ui::StepMark, &str, Token) {
    match said {
        "passed" => (ui::StepMark::Done, "Passed", SUCCESS_TEXT),
        "failed" => (ui::StepMark::Failed, "Failed", FAILED_TEXT),
        "skipped" => (ui::StepMark::Next, "Skipped", TEXT_2),
        "pending" => (ui::StepMark::Next, "Pending", WAITING_TEXT),
        other => (ui::StepMark::Next, other, TEXT_2),
    }
}

/// "1 failed · 1 pending · 2 passed", worst first.
fn outcomes<'a>(runs: impl Iterator<Item = &'a str>) -> String {
    let runs: Vec<&str> = runs.collect();
    let count = |said: &str| runs.iter().filter(|r| **r == said).count();
    let said = ["failed", "pending", "passed", "skipped"].into_iter().map(|s| (count(s), s)).filter(|(n, _)| *n > 0);
    said.map(|(n, s)| format!("{n} {s}")).collect::<Vec<_>>().join(" · ")
}

/// The pull request's checks; only the failed ones are counted where there is little room.
fn pr_checks<'a>(runs: impl Iterator<Item = &'a str>, brief: bool) -> String {
    if !brief {
        return format!("PR checks · {}", outcomes(runs));
    }
    match runs.filter(|r| *r == "failed").count() {
        0 => "PR checks".into(),
        n => format!("PR checks · {n} failed"),
    }
}

/// A branch's own line under its files: where the uncommitted ones start.
pub(super) fn uncommitted() -> Div {
    div().pt(px(6.)).pb(px(6.)).child(chip("Uncommitted"))
}

#[cfg(test)]
mod tests {
    use super::{HashSet, Kind, Line, Notes, WorkLine, WorkNote, colors, lines, outcomes, pr_checks};

    #[test]
    fn a_diffs_rows_keep_their_sides_and_numbers() {
        let row = |k: &str, o, n| WorkLine { k: k.into(), o, n, t: "x".into(), ..Default::default() };
        let got = lines(&[row("h", None, None), row("d", Some(3), None), row("a", None, Some(4)), row("c", Some(5), Some(6))]);
        assert_eq!(
            got.iter().map(|l| (l.kind, l.old, l.new)).collect::<Vec<_>>(),
            [(Kind::Hunk, None, None), (Kind::Del, Some(3), None), (Kind::Add, None, Some(4)), (Kind::Context, Some(5), Some(6))]
        );
    }

    #[test]
    fn colours_follow_lines_far_into_a_file() {
        let line = |new, text: &str| Line { kind: Kind::Context, old: Some(new), new: Some(new), text: text.into() };
        let got = colors("a.rs", &[line(90_000, "let a = 1;"), line(90_001, "// done")]);
        assert_eq!(got.len(), 2);
        assert!(!got[0].is_empty() && !got[1].is_empty());
    }

    #[test]
    fn pull_request_checks_read_worst_first() {
        assert_eq!(outcomes(["passed", "failed", "passed", "pending"].into_iter()), "1 failed · 1 pending · 2 passed");
    }

    #[test]
    fn little_room_keeps_only_the_failed_checks() {
        let runs = ["passed", "failed", "pending"];
        assert_eq!((pr_checks(runs.into_iter(), true), pr_checks(["passed"].into_iter(), true)), ("PR checks · 1 failed".into(), "PR checks".into()));
        assert_eq!(pr_checks(runs.into_iter(), false), "PR checks · 1 failed · 1 pending · 1 passed");
    }

    #[test]
    fn a_note_goes_on_the_old_line_only_where_it_was_deleted() {
        let notes = Notes { of: WorkNote { path: "a.rs".into(), ..Default::default() }, marked: HashSet::new() };
        let on = |kind, old, new| notes.on(&Line { kind, old, new, text: "x".into() }).map(|n| (n.side, n.line));
        assert_eq!(on(Kind::Del, Some(3), None), Some(("old".into(), 3)));
        assert_eq!(on(Kind::Context, Some(3), Some(5)), Some(("new".into(), 5)));
        assert_eq!(on(Kind::Hunk, None, None), None);
    }
}
