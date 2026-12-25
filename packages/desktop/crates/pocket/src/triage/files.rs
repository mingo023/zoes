use super::detail::Tab;
use super::{Triage, TriageEvent};
use git::github::{self, Thread};
use git::{FilePatch, Kind, Line, file_patches};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use theme::*;

const OVERDRAW: f32 = 600.;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Head(usize),
    Line(usize, usize),
    /// Why a file shows no lines.
    Bare(usize),
}

#[derive(Default)]
enum Read {
    #[default]
    Not,
    Loading(#[expect(dead_code, reason = "dropping it stops the read")] Task<()>),
    Failed,
    Done(Vec<FilePatch>),
}

/// The open PR's changed files, read when its Files tab first shows.
pub(super) struct Files {
    read: Read,
    folded: HashSet<usize>,
    rows: Vec<Row>,
    list: ListState,
    /// The review comment whose lines to scroll to once the diff is read.
    reveal: Option<Thread>,
}

impl Default for Files {
    fn default() -> Self {
        Self { read: Read::Not, folded: HashSet::new(), rows: Vec::new(), list: ListState::new(0, ListAlignment::Top, px(OVERDRAW)), reveal: None }
    }
}

fn rows(files: &[FilePatch], folded: &HashSet<usize>) -> Vec<Row> {
    let of = |(i, f): (usize, &FilePatch)| {
        let body: Vec<Row> = match f.lines.len() {
            _ if folded.contains(&i) => Vec::new(),
            0 => vec![Row::Bare(i)],
            n => (0..n).map(|l| Row::Line(i, l)).collect(),
        };
        std::iter::once(Row::Head(i)).chain(body)
    };
    files.iter().enumerate().flat_map(of).collect()
}

/// The row of the line `thread` is about; its file's head when the diff doesn't show that line.
fn row_of(files: &[FilePatch], rows: &[Row], thread: &Thread) -> Option<usize> {
    let file = files.iter().position(|f| f.path == thread.path)?;
    let about = |l: &Line| thread.line.is_some_and(|n| (if thread.left { l.old } else { l.new }) == Some(n as usize));
    let line = rows.iter().position(|r| matches!(r, Row::Line(i, l) if *i == file && about(&files[file].lines[*l])));
    line.or_else(|| rows.iter().position(|r| *r == Row::Head(file)))
}

/// How many lines stay in view above a revealed one.
const ABOVE: usize = 4;

impl Files {
    fn reveal(&mut self) {
        let Read::Done(files) = &self.read else { return };
        let Some(thread) = self.reveal.take() else { return };
        if let Some(i) = files.iter().position(|f| f.path == thread.path) {
            self.folded.remove(&i);
        }
        self.lay_out();
        if let Read::Done(files) = &self.read
            && let Some(ix) = row_of(files, &self.rows, &thread)
        {
            self.list.scroll_to(ListOffset { item_ix: ix.saturating_sub(ABOVE), offset_in_item: px(0.) });
        }
    }

    pub(super) fn count(&self) -> Option<usize> {
        match &self.read {
            Read::Done(files) => Some(files.len()),
            _ => None,
        }
    }

    fn lay_out(&mut self) {
        let offset = self.list.logical_scroll_top();
        if let Read::Done(files) = &self.read {
            self.rows = rows(files, &self.folded);
        }
        self.list.reset(self.rows.len());
        self.list.scroll_to(offset);
    }
}

impl Triage {
    pub(super) fn show_code(&mut self, thread: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.files.reveal = self.shown().and_then(|pr| pr.threads.iter().find(|t| t.id == thread).cloned());
        self.files.reveal();
        self.show_tab(Tab::Files, window, cx);
    }

    pub(super) fn read_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.files.read, Read::Loading(_) | Read::Done(_)) {
            return;
        }
        let Some(item) = self.list.open.clone() else { return };
        let Some((gh, dir)) = self.gh(&item) else {
            self.files.read = Read::Failed;
            return;
        };
        let task = cx.background_executor().spawn(async move { gh.run(&github::diff_argv(&item.url), &dir, "").map(|d: String| file_patches(&d)) });
        self.files.read = Read::Loading(cx.spawn_in(window, async move |this, cx| {
            let read = task.await;
            this.update(cx, |t, cx| {
                t.files.read = read.map_or(Read::Failed, Read::Done);
                t.files.lay_out();
                t.files.reveal();
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub(super) fn files_view(&self, cx: &mut Context<Self>) -> Div {
        let middle = |child: Div| div().flex_1().min_h_0().flex().items_center().justify_center().text_size(px(12.5)).text_color(TEXT_3).child(child);
        match &self.files.read {
            Read::Not | Read::Loading(_) => {
                middle(div().flex().items_center().gap(px(8.)).child(spinner("triage-files-loading", 14., TEXT_3)).child("Loading the changes…"))
            }
            Read::Failed => {
                let retry = self.act("triage-files-retry", "Try again").on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.read_files(window, cx)));
                let open = self.act("triage-files-open", "Open on GitHub").on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    if let Some(url) = this.open_url() {
                        cx.emit(TriageEvent::OpenUrl(format!("{url}/files")));
                    }
                }));
                let said = div().text_size(px(13.)).text_color(TEXT_2).child("Couldn't read the changes. GitHub won't send a very large diff.");
                middle(div().px(px(20.)).flex().flex_col().items_center().gap(px(12.)).child(said).child(div().flex().gap(px(8.)).child(retry).child(open)))
            }
            Read::Done(files) if files.is_empty() => middle(div().child("No files changed")),
            Read::Done(_) => {
                let rows = list(self.files.list.clone(), cx.processor(|this, ix, _, cx| this.file_row(ix, cx))).size_full();
                div().relative().flex_1().min_h_0().child(rows).vertical_scrollbar(&self.files.list)
            }
        }
    }

    fn file_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Read::Done(files) = &self.files.read else { return div().into_any_element() };
        let Some(row) = self.files.rows.get(ix).copied() else { return div().into_any_element() };
        let last = !matches!(self.files.rows.get(ix + 1), Some(Row::Line(..) | Row::Bare(_)));
        let body = match row {
            Row::Head(i) => self.file_head(i, &files[i], cx).into_any_element(),
            Row::Line(i, l) => diff_line(&files[i].lines[l]).into_any_element(),
            Row::Bare(_) => div().px(px(12.)).py(px(9.)).text_size(px(12.5)).text_color(TEXT_3).child("No text changes to show").into_any_element(),
        };
        let head = matches!(row, Row::Head(_));
        let card = div()
            .w_full()
            .max_w(px(1100.))
            .mx_auto()
            .overflow_hidden()
            .border_l_1()
            .border_r_1()
            .border_color(SEPARATOR)
            .when(head, |d| d.border_t_1().rounded_t(px(10.)))
            .when(last, |d| d.border_b_1().rounded_b(px(10.)))
            .child(body);
        div().w_full().px(px(20.)).when(head, |d| d.pt(px(if ix == 0 { 16. } else { 0. }))).when(last, |d| d.pb(px(12.))).child(card).into_any_element()
    }

    fn file_head(&self, i: usize, file: &FilePatch, cx: &mut Context<Self>) -> Stateful<Div> {
        let folded = self.files.folded.contains(&i);
        div()
            .id(("triage-file", i))
            .h(px(36.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(8.))
            .bg(FILL_1)
            .cursor_pointer()
            .hover(|s| s.bg(FILL_2))
            .text_size(px(12.5))
            .child(icon(if folded { "chevron-right" } else { "chevron-down" }, 12., TEXT_3))
            .child(div().flex_1().min_w_0().truncate().text_ellipsis_middle().font_family(MONO).text_size(px(12.)).text_color(TEXT).child(file.path.clone()))
            .child(div().flex_none().text_color(SUCCESS_TEXT).child(format!("+{}", file.added)))
            .child(div().flex_none().text_color(FAILED_TEXT).child(format!("−{}", file.removed)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if !this.files.folded.remove(&i) {
                    this.files.folded.insert(i);
                }
                this.files.lay_out();
                cx.notify();
            }))
    }
}

fn diff_line(line: &Line) -> Div {
    let (sign, bg) = match line.kind {
        Kind::Add => ("+", Some(DIFF_ADD_BG)),
        Kind::Del => ("−", Some(DIFF_DEL_BG)),
        Kind::Context | Kind::Hunk => ("", None),
    };
    let number = line.new.or(line.old).map(|n| n.to_string()).unwrap_or_default();
    let row = div().w_full().min_h(px(20.)).flex().font_family(MONO).text_size(px(12.)).line_height(px(20.));
    if line.kind == Kind::Hunk {
        return row.px(px(12.)).py(px(3.)).bg(FILL_1).text_color(TEXT_3).child(div().min_w_0().truncate().child(line.text.clone()));
    }
    row.when_some(bg, |d, bg| d.bg(bg))
        .child(div().w(px(46.)).pr(px(8.)).flex_none().text_right().text_color(TEXT_4).child(number))
        .child(div().w(px(16.)).flex_none().text_color(TEXT_3).child(sign))
        .child(div().flex_1().min_w_0().pr(px(12.)).text_color(TEXT_BODY).child(line.text.replace('\t', "    ")))
}

#[cfg(test)]
mod tests {
    use super::{Row, row_of, rows};
    use git::file_patches;
    use git::github::Thread;
    use std::collections::HashSet;

    #[test]
    fn a_folded_file_keeps_its_head_and_one_without_text_says_so() {
        let files = file_patches(
            "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-one\n+two\ndiff --git a/x.png b/x.png\nBinary files a/x.png and b/x.png differ\n",
        );
        assert_eq!(rows(&files, &HashSet::new()), [Row::Head(0), Row::Line(0, 0), Row::Line(0, 1), Row::Line(0, 2), Row::Head(1), Row::Bare(1)]);
        assert_eq!(rows(&files, &HashSet::from([0, 1])), [Row::Head(0), Row::Head(1)]);
    }

    #[test]
    fn a_comment_is_found_at_its_line_on_its_side_else_at_its_file() {
        let files = file_patches("diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,2 +1,2 @@\n-one\n+two\n same\n");
        let rows = rows(&files, &HashSet::new());
        let at = |path: &str, line, left| row_of(&files, &rows, &Thread { path: path.into(), line, left, ..Thread::default() });
        assert_eq!([at("a.rs", Some(1), true), at("a.rs", Some(1), false)], [Some(2), Some(3)]);
        assert_eq!([at("a.rs", Some(40), false), at("a.rs", None, false), at("b.rs", Some(1), false)], [Some(0), Some(0), None]);
    }
}
