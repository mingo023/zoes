//! What a bot's threads made: their pull requests, and the code each one changed.

use super::logic::{Tab, ThreadNow};
use super::menu::Menu;
use super::panel::empty;
use super::threads::mark;
use crate::desktop::Desktop;
use crate::desktop::chrome::Screen;
use crate::git_ui::diff::{At, code, hunk, options, read_diff};
use crate::git_ui::pull_requests::{detail, glyph, tone};
use crate::syntax::Spans;
use crate::util::{ago, now_ms};
use agents::Summary;
use agents::bots::Bot;
use git::{FileStat, Kind, Line};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use theme::*;

/// How long what git said of a thread's worktree is shown before it is asked again.
const STALE: Duration = Duration::from_secs(4);

/// The worktree `a` has to itself, so whose name and code are its own; `None` in a project's folder or in none.
fn own_tree(a: &Summary, is_project: impl Fn(&str) -> bool) -> Option<&str> {
    Some(a.tree.as_str()).filter(|t| !t.is_empty() && !agents::locals::is_local(t) && !is_project(t))
}

#[derive(Clone, Debug, PartialEq)]
struct Changed {
    file: FileStat,
    /// Not committed yet; else in a commit since the branch left its base.
    open: bool,
}

impl Changed {
    fn key(&self) -> String {
        format!("{}{}", if self.open { "+" } else { "=" }, self.file.path)
    }
}

/// What git said of a worktree.
struct Found {
    base: Option<String>,
    files: Vec<Changed>,
}

fn find(cwd: &str) -> Option<Found> {
    let run = hosts::runner_for(cwd);
    let repo = git::read(&run, cwd, true)?;
    let base = repo.base.clone();
    let committed = base.as_deref().and_then(|b| git::compare::read(&run, cwd, b).ok().flatten()).unwrap_or_default();
    let open = repo.files.iter().map(|f| Changed { file: f.clone(), open: true });
    Some(Found { base, files: open.chain(committed.into_iter().map(|file| Changed { file, open: false })).collect() })
}

/// A file's diff, and the counts it was read at.
struct Diff {
    stat: (usize, usize),
    lines: Vec<Line>,
    colors: Vec<Spans>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    /// Over the files not committed yet (`true`) or the committed ones.
    Section(bool),
    Head(usize),
    Line(usize, usize),
    /// A file whose diff isn't read yet.
    Pending(usize),
    /// The space under a card.
    Gap,
}

/// The rows of `files`: each a head over its lines, which `shut` ones leave out. `lines` is how many a file has, once read.
fn rows(files: &[Changed], shut: &HashSet<String>, lines: impl Fn(&str) -> Option<usize>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mixed = files.iter().any(|f| f.open) && files.iter().any(|f| !f.open);
    for (i, f) in files.iter().enumerate() {
        if mixed && (i == 0 || files[i - 1].open != f.open) {
            rows.push(Row::Section(f.open));
        }
        rows.push(Row::Head(i));
        let key = f.key();
        if !shut.contains(&key) {
            match lines(&key) {
                Some(n) => rows.extend((0..n).map(|j| Row::Line(i, j))),
                None => rows.push(Row::Pending(i)),
            }
        }
        rows.push(Row::Gap);
    }
    rows
}

/// The Changes tab.
pub(super) struct Work {
    /// The thread picked, over the latest with code.
    thread: Option<String>,
    /// The worktree the rest was read from.
    tree: String,
    base: Option<String>,
    /// `None` until git has answered for `tree`.
    files: Option<Vec<Changed>>,
    asked: Option<Instant>,
    diffs: HashMap<String, Diff>,
    reading: HashSet<String>,
    shut: HashSet<String>,
    rows: Vec<Row>,
    list: ListState,
}

impl Default for Work {
    fn default() -> Self {
        Self {
            thread: None,
            tree: String::new(),
            base: None,
            files: None,
            asked: None,
            diffs: HashMap::new(),
            reading: HashSet::new(),
            shut: HashSet::new(),
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(400.)),
        }
    }
}

impl Work {
    fn show(&mut self, tree: &str) {
        if self.tree != tree {
            *self = Self { thread: self.thread.take(), tree: tree.into(), ..Self::default() };
        }
    }

    /// Whether git is due an ask at `now`, which it then counts as made.
    fn due(&mut self, now: Instant) -> bool {
        let due = self.asked.is_none_or(|at| now.duration_since(at) >= STALE);
        if due {
            self.asked = Some(now);
        }
        due
    }

    fn lay_out(&mut self) {
        let diffs = &self.diffs;
        let next = rows(self.files.as_deref().unwrap_or_default(), &self.shut, |k| diffs.get(k).map(|d| d.lines.len()));
        if next != self.rows {
            let top = self.list.logical_scroll_top();
            self.list.reset(next.len());
            self.list.scroll_to(ListOffset { item_ix: top.item_ix.min(next.len().saturating_sub(1)), ..top });
            self.rows = next;
        }
    }

    fn found(&mut self, tree: &str, found: Option<Found>) {
        if self.tree != tree {
            return;
        }
        let Some(Found { base, files }) = found else {
            self.files.get_or_insert_default();
            return;
        };
        let keys: HashSet<String> = files.iter().map(Changed::key).collect();
        self.diffs.retain(|k, _| keys.contains(k));
        (self.base, self.files) = (base, Some(files));
        self.lay_out();
    }

    /// The file `i` when its diff was never read, or read before its counts changed.
    fn unread(&self, i: usize) -> Option<&Changed> {
        let f = self.files.as_ref()?.get(i)?;
        let key = f.key();
        let fresh = self.diffs.get(&key).is_some_and(|d| d.stat == (f.file.added, f.file.removed));
        (!fresh && !self.reading.contains(&key)).then_some(f)
    }
}

impl Desktop {
    pub(super) fn thread_tree<'a>(&self, a: &'a Summary) -> Option<&'a str> {
        own_tree(a, |t| self.agents.projects.contains_key(t))
    }

    /// The threads of `bot` that have code of their own.
    pub(super) fn code_threads(&self, bot: &Bot) -> Vec<ThreadNow<'_>> {
        self.bot_threads(bot).into_iter().filter(|t| t.session.is_some_and(|a| self.thread_tree(a).is_some())).collect()
    }

    /// Every thread's own worktree: the sidebar lists none of them.
    pub(crate) fn thread_trees(&self) -> impl Iterator<Item = &str> {
        self.agents.list.iter().filter(|a| !a.bot_id.is_empty()).filter_map(|a| self.thread_tree(a))
    }

    /// The worktree whose pull request the page shows, so is asked about first.
    pub(crate) fn bot_tree(&self) -> Option<String> {
        if self.screen != Screen::Bots {
            return None;
        }
        let bot = self.bot_shown()?;
        if *super::tabs_of(&self.bots, &self.agents, &bot.id).at() == Tab::Prs {
            let threads = self.code_threads(bot);
            return self.prs.stalest(threads.iter().filter_map(|t| t.session).map(|a| a.tree.as_str())).map(str::to_string);
        }
        self.thread_tree(self.chat_session(&self.bot_body_chat()?)?).map(str::to_string)
    }

    pub(super) fn changed_thread(&self, bot: &Bot) -> Option<ThreadNow<'_>> {
        let threads = self.code_threads(bot);
        let picked = self.bots.work.thread.as_deref().and_then(|id| threads.iter().find(|t| t.thread.id == id));
        picked.or(threads.first()).copied()
    }

    pub(super) fn show_changes_of(&mut self, thread: &str, cx: &mut Context<Self>) {
        self.bots.work.thread = Some(thread.to_string());
        cx.notify();
    }

    /// The line over the chat of the thread `id`, run by `a`, for its pull request or its code, which opens its changes.
    pub(super) fn thread_work_line(&self, id: &str, a: &Summary, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        self.thread_tree(a)?;
        let pr = self.prs.get(&a.tree);
        let counts = self.repos.get(&a.tree).map(|r| r.files.iter().fold((0, 0), |(x, y), f| (x + f.added, y + f.removed)));
        let (added, removed) = pr.map(|p| (p.additions as usize, p.deletions as usize)).or(counts).unwrap_or_default();
        if pr.is_none() && added + removed == 0 {
            return None;
        }
        let branch = self.repos.get(&a.tree).map(|r| r.branch.clone()).unwrap_or_default();
        let lead = pr.map_or(("branch", TEXT_3), glyph);
        let id = id.to_string();
        Some(
            div()
                .id("thread-work")
                .h(px(36.))
                .pl(px(11.))
                .pr(px(9.))
                .flex()
                .items_center()
                .gap(px(9.))
                .rounded(px(10.))
                .bg(CARD)
                .border(px(0.5))
                .border_color(SEPARATOR_STRONG)
                .cursor_pointer()
                .hover(|s| s.bg(FILL_1))
                .text_size(px(12.5))
                .child(icon(lead.0, 14., lead.1))
                .children(pr.map(|p| div().flex_none().text_color(TEXT_2).child(format!("#{}", p.number))))
                .when(!branch.is_empty(), |d| d.child(div().min_w_0().truncate().text_color(if pr.is_some() { TEXT_3 } else { TEXT_2 }).child(branch)))
                .child(ui::diffstat(added, removed))
                .child(div().flex_1())
                .children(pr.map(|p| div().flex_none().text_size(px(12.)).text_color(tone(p)).child(detail(p))))
                .child(icon("chevron-right", 14., TEXT_4))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.show_changes_of(&id, cx);
                    this.open_bot_tab(Tab::Changes, window, cx);
                })),
        )
    }

    /// The Pull requests tab.
    pub(super) fn bot_prs(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let now = now_ms();
        let mut open = Vec::new();
        let mut past = Vec::new();
        for (i, t) in self.code_threads(bot).into_iter().enumerate() {
            let Some(pr) = t.session.and_then(|a| self.prs.get(&a.tree)) else { continue };
            let row = self.pr_row(i, pr, t, &ago(pr.opened as i64, now), cx).into_any_element();
            if pr.state == git::github::PrState::Open { open.push(row) } else { past.push(row) }
        }
        if open.is_empty() && past.is_empty() {
            let hint = i18n::tf("The ones {} opens show up here.", &[&bot.name]);
            return empty("pull-request", "No pull requests yet", hint).flex_1().into_any_element();
        }
        let section = |name: &'static str, rows: Vec<AnyElement>| {
            (!rows.is_empty()).then(|| {
                let head = div()
                    .h(px(26.))
                    .px(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(TEXT_3)
                    .child(i18n::t(name))
                    .child(div().font_weight(FontWeight::NORMAL).text_color(TEXT_4).child(rows.len().to_string()));
                div().flex().flex_col().gap(px(4.)).child(head).child(div().mx(px(-10.)).flex().flex_col().gap(px(2.)).children(rows))
            })
        };
        let body = div()
            .w_full()
            .max_w(px(720.))
            .mx_auto()
            .px(px(28.))
            .py(px(22.))
            .flex()
            .flex_col()
            .gap(px(22.))
            .children(section("Open", open))
            .children(section("Merged and closed", past));
        div().id("bot-prs").flex_1().min_h_0().overflow_y_scroll().child(body).into_any_element()
    }

    fn pr_row(&self, i: usize, pr: &git::github::Pr, thread: ThreadNow, when: &str, cx: &mut Context<Self>) -> Div {
        let (mark, ink) = glyph(pr);
        let (id, url) = (thread.thread.id.clone(), pr.url.clone());
        let place = div().truncate().text_size(px(11.5)).text_color(TEXT_3).child(format!("#{} · {}", pr.number, thread.title()));
        let body = div()
            .id(("bot-pr", i))
            .flex_1()
            .min_w_0()
            .h(px(52.))
            .pl(px(10.))
            .pr(px(8.))
            .flex()
            .items_center()
            .gap(px(11.))
            .cursor_pointer()
            .child(icon(mark, 16., ink))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().truncate().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(pr.title.clone()))
                    .child(place),
            )
            .child(div().flex_none().text_size(px(12.)).text_color(tone(pr)).child(detail(pr)))
            .child(ui::diffstat(pr.additions as usize, pr.deletions as usize))
            .child(div().min_w(px(30.)).flex_none().flex().justify_end().text_size(px(12.)).text_color(TEXT_3).child(when.to_string()))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_thread(&id, window, cx)));
        let out = ui::icon_button_sized(("bot-pr-open", i), "external", 24., TEXT_2)
            .tooltip(|window, cx| Tooltip::new(i18n::t("Open on GitHub")).build(window, cx))
            .on_click(move |_, _, cx| cx.open_url(&url));
        div().flex().items_center().pr(px(6.)).rounded(px(10.)).hover(|s| s.bg(FILL_1)).child(body).child(out)
    }

    /// The Changes tab: what one thread changed, file by file.
    pub(super) fn bot_changes(&mut self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let Some(tree) = self.changed_thread(bot).and_then(|t| Some(t.session?.tree.clone())) else {
            return empty("branch", "No changes yet", "Code a thread changes shows up here.").flex_1().into_any_element();
        };
        self.bots.work.show(&tree);
        let bar = self.changed_thread(bot).map(|t| self.changes_bar(t, &tree, cx));
        if self.bots.work.due(Instant::now()) {
            self.read_changes(tree, cx);
        }
        let body = match &self.bots.work.files {
            None => div().flex_1().flex().items_center().justify_center().text_size(px(13.)).text_color(TEXT_3).child(i18n::t("Reading…")).into_any_element(),
            Some(files) if files.is_empty() => empty("branch", "No changes yet", "Code this thread changes shows up here.").flex_1().into_any_element(),
            Some(_) => {
                let state = self.bots.work.list.clone();
                let rows = list(state.clone(), cx.processor(|this, ix, _, cx| this.change_row(ix, cx))).size_full().pt(px(14.)).pb(px(20.));
                div().relative().flex_1().min_h_0().child(rows).vertical_scrollbar(&state).into_any_element()
            }
        };
        div().flex_1().min_h_0().flex().flex_col().children(bar).child(body).into_any_element()
    }

    fn changes_bar(&self, thread: ThreadNow, tree: &str, cx: &mut Context<Self>) -> Div {
        let pick = ui::chip("bot-changes-thread", true)
            .h(px(28.))
            .max_w(px(320.))
            .child(mark("bot-changes-mark", thread.phase, 14.))
            .child(div().min_w_0().truncate().child(thread.title()))
            .child(icon("chevron-down", 12., TEXT_3));
        let files = self.bots.work.files.as_deref().unwrap_or_default();
        let (added, removed) = files.iter().fold((0, 0), |(x, y), f| (x + f.file.added, y + f.file.removed));
        let count = if files.len() == 1 { i18n::t("1 file").to_string() } else { i18n::tf("{} files", &[&files.len().to_string()]) };
        let id = thread.thread.id.clone();
        let open = super::page::small("bot-changes-open", ui::Variant::Secondary, i18n::t("Open thread"))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_thread(&id, window, cx)));
        let pr = self.prs.get(tree).map(|p| {
            let url = p.url.clone();
            super::page::small("bot-changes-pr", ui::Variant::Secondary, format!("#{}", p.number)).on_click(move |_, _, cx| cx.open_url(&url))
        });
        div()
            .flex_none()
            .px(px(12.))
            .py(px(9.))
            .flex()
            .items_center()
            .gap(px(9.))
            .border_b(px(0.5))
            .border_color(SEPARATOR)
            .child(self.hang_bot_menu(Menu::Changes, pick, 32., false, cx))
            .when(!files.is_empty(), |d| d.child(div().flex_none().text_size(px(12.)).text_color(TEXT_3).child(count)).child(ui::diffstat(added, removed)))
            .child(div().flex_1())
            .children(pr)
            .child(open)
    }

    fn read_changes(&self, tree: String, cx: &mut Context<Self>) {
        let cwd = tree.clone();
        let read = cx.background_executor().spawn(async move { find(&cwd) });
        cx.spawn(async move |this, cx| {
            let found = read.await;
            this.update(cx, |this, cx| {
                this.bots.work.found(&tree, found);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Reads file `i`'s diff off the UI thread, once it scrolls into view.
    fn read_change(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(f) = self.bots.work.unread(i).cloned() else { return };
        let (key, tree) = (f.key(), self.bots.work.tree.clone());
        let at = match (&self.bots.work.base, f.open) {
            (Some(base), false) => At::Compare(base.clone()),
            _ => At::Working,
        };
        self.bots.work.reading.insert(key.clone());
        let (cwd, options) = (tree.clone(), options(&self.store.diff));
        let stat = (f.file.added, f.file.removed);
        let read = cx.background_executor().spawn(async move { read_diff(&cwd, f.file.path, at, HashSet::new(), options, &[]).lines() });
        cx.spawn(async move |this, cx| {
            let (lines, colors) = read.await;
            this.update(cx, |this, cx| {
                let work = &mut this.bots.work;
                if work.tree == tree {
                    work.reading.remove(&key);
                    work.diffs.insert(key, Diff { stat, lines, colors });
                    work.lay_out();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn change_row(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(&row) = self.bots.work.rows.get(ix) else { return Empty.into_any_element() };
        if let Row::Head(i) | Row::Pending(i) = row {
            self.read_change(i, cx);
        }
        let work = &self.bots.work;
        let files = work.files.as_deref().unwrap_or_default();
        let line = |i: usize, j: usize| {
            let diff = work.diffs.get(&files.get(i)?.key())?;
            let l = diff.lines.get(j)?;
            Some(match l.kind {
                Kind::Hunk => hunk(&diff.lines, j),
                _ => code(l, diff.colors.get(j), vec![if l.kind == Kind::Del { l.old } else { l.new }], false),
            })
        };
        let sides = |d: Div| d.mx(px(16.)).border_l(px(1.)).border_r(px(1.)).border_color(SEPARATOR);
        match row {
            Row::Section(open) => div()
                .px(px(20.))
                .pb(px(8.))
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(TEXT_3)
                .child(i18n::t(if open { "Not committed yet" } else { "Committed" }))
                .into_any_element(),
            Row::Head(i) => match files.get(i) {
                Some(f) => change_head(i, f, !work.shut.contains(&f.key()), cx).into_any_element(),
                None => Empty.into_any_element(),
            },
            Row::Line(i, j) => sides(div()).font_family(code_font()).text_size(px(12.)).children(line(i, j)).into_any_element(),
            Row::Pending(_) => sides(div()).h(px(28.)).into_any_element(),
            Row::Gap => div().mx(px(16.)).mb(px(12.)).border_t(px(1.)).border_color(SEPARATOR).into_any_element(),
        }
    }
}

fn change_head(i: usize, f: &Changed, open: bool, cx: &mut Context<Desktop>) -> Div {
    let (folder, name) = f.file.path.rsplit_once('/').unwrap_or(("", &f.file.path));
    let key = f.key();
    let head = div()
        .id(("bot-change", i))
        .h(px(36.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_1()
        .border_color(SEPARATOR)
        .rounded_t(px(10.))
        .bg(CARD)
        .cursor_pointer()
        .hover(|s| s.bg(FILL_1))
        .text_size(px(12.5))
        .child(ui::disclosure(open, 12., TEXT_3))
        .child(div().flex_none().font_weight(FontWeight::MEDIUM).text_color(TEXT).child(name.to_string()))
        .child(div().flex_1().min_w_0().truncate().text_color(TEXT_3).child(folder.to_string()))
        .child(ui::diffstat(f.file.added, f.file.removed))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            let work = &mut this.bots.work;
            if !work.shut.remove(&key) {
                work.shut.insert(key.clone());
            }
            work.lay_out();
            cx.notify();
        }));
    // A list row doesn't measure its own margin.
    div().px(px(16.)).child(head)
}

#[cfg(test)]
mod tests {
    use super::{Changed, Diff, Found, Row, Work, own_tree, rows};
    use agents::Summary;
    use git::FileStat;
    use std::collections::HashSet;

    fn changed(path: &str, open: bool, added: usize) -> Changed {
        Changed { file: FileStat { path: path.into(), added, removed: 0, staged: false, unstaged: open, status: 'M', old_path: None }, open }
    }

    #[test]
    fn a_file_shows_its_lines_once_read_and_only_its_head_when_shut() {
        let files = [changed("a.rs", true, 1), changed("b.rs", true, 1)];
        let shut = HashSet::from(["+b.rs".to_string()]);
        let got = rows(&files, &shut, |k| (k == "+a.rs").then_some(2));
        assert_eq!(got, [Row::Head(0), Row::Line(0, 0), Row::Line(0, 1), Row::Gap, Row::Head(1), Row::Gap]);
        assert_eq!(rows(&files[..1], &shut, |_| None), [Row::Head(0), Row::Pending(0), Row::Gap]);
    }

    #[test]
    fn one_file_both_committed_and_still_open_shows_under_each_heading() {
        let files = [changed("a.rs", true, 1), changed("a.rs", false, 4)];
        let shut: HashSet<String> = files.iter().map(Changed::key).collect();
        assert_eq!(rows(&files, &shut, |_| None), [Row::Section(true), Row::Head(0), Row::Gap, Row::Section(false), Row::Head(1), Row::Gap]);
    }

    #[test]
    fn a_diff_is_read_again_once_its_counts_change_and_an_answer_for_another_worktree_is_dropped() {
        let mut work = Work::default();
        work.show("/w/a");
        work.found("/w/a", Some(Found { base: None, files: vec![changed("a.rs", true, 1)] }));
        assert!(work.unread(0).is_some());
        work.diffs.insert("+a.rs".into(), Diff { stat: (1, 0), lines: vec![], colors: vec![] });
        assert!(work.unread(0).is_none());
        work.found("/w/a", Some(Found { base: None, files: vec![changed("a.rs", true, 2)] }));
        assert!(work.unread(0).is_some());
        work.found("/w/b", Some(Found { base: None, files: vec![] }));
        assert_eq!(work.files.as_ref().map(Vec::len), Some(1));
    }

    #[test]
    fn a_thread_in_a_projects_folder_has_no_worktree_of_its_own() {
        let at = |tree: &str| Summary { tree: tree.into(), ..Default::default() };
        let own = |tree: &str| own_tree(&at(tree), |t| t == "/p").map(str::to_string);
        assert_eq!([own(""), own("/p"), own("/w/fix")], [None, None, Some("/w/fix".into())]);
    }
}
