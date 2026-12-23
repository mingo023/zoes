//! A bot's memory in Manage: what it suggests remembering and its facts as New, Kept and Archived, or the history of
//! changes to them.

pub(crate) mod logic;

use super::keys::{MenuKeys, Roving, choices};
use super::manage::{line, record};
use super::tasks::ids::segment;
use super::tasks::small;
use super::writes::{Write, Writes};
use crate::desktop::Desktop;
use crate::modals::focus::stop;
use crate::util::now_ms;
use agents::bots::{Fact, FactChange, Memory, MemoryEntry};
use chrono::Local;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use logic::{Action, Group, Lesson, Row, Scope, actions, entry_meta, entry_title, merge_lines, scope_label, tidy_undo_note, when};
use serde_json::Value;
use theme::*;
use ui::Variant;
use ui::nested_scroll::{Wheeled, inner_wheel};

/// Past this many rows the list scrolls on its own.
const FLAT: usize = 8;
const HEIGHT: f32 = 420.;

/// The bot shown and its memory; none until the first `bot.memory` for it came.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Frame {
    pub bot: String,
    pub name: String,
    pub memory: Option<Memory>,
    /// The Projects the bot works in.
    pub scopes: Vec<Scope>,
    /// The lessons it suggests, open.
    pub lessons: Vec<Lesson>,
    /// The page is too narrow for a field and its buttons side by side.
    pub stacked: bool,
}

pub(crate) struct MemoryView {
    frame: Frame,
    pub(crate) history: bool,
    archived_open: bool,
    menu: Option<String>,
    /// A fact or a lesson, by id.
    editing: Option<String>,
    /// A lesson to start editing once its page has shown it.
    want_edit: Option<String>,
    text: Entity<InputState>,
    rows: Vec<Row>,
    list: ListState,
    wheel: Wheeled,
    /// The page's own scrolling, which the list hands the wheel to at its ends.
    page: Wheeled,
    writes: Writes,
    keys: MenuKeys,
    at: Roving,
    /// The button of what was last edited, which has the focus back after.
    opener: FocusHandle,
    edited: String,
    /// Holds the focus while a row is edited.
    form: FocusHandle,
}

impl MemoryView {
    pub(crate) fn new(writes: Writes, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| InputState::new(window, cx));
        Self {
            frame: Frame::default(),
            history: false,
            archived_open: false,
            menu: None,
            editing: None,
            want_edit: None,
            text,
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(200.)),
            wheel: Wheeled::default(),
            page: Wheeled::default(),
            writes,
            keys: MenuKeys::new(cx),
            at: Roving::new(cx),
            opener: cx.focus_handle().tab_stop(true),
            edited: String::new(),
            form: cx.focus_handle(),
        }
    }

    pub(crate) fn set(&mut self, frame: Frame, page: Wheeled, cx: &mut Context<Self>) {
        if self.frame.bot != frame.bot {
            (self.history, self.archived_open, self.menu, self.editing) = (false, false, None, None);
            self.rows.clear();
            self.list.reset(0);
        }
        self.page = page;
        if self.frame != frame {
            self.frame = frame;
            cx.notify();
        }
    }

    /// Edits lesson `id` as soon as the page shows it.
    pub(crate) fn edit_lesson(&mut self, id: &str, cx: &mut Context<Self>) {
        self.want_edit = Some(id.to_string());
        cx.notify();
    }

    pub(crate) fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    pub(crate) fn shut_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            self.keys.shut(cx);
            cx.notify();
        }
    }

    fn change(&mut self, fact: &str, change: FactChange, cx: &mut Context<Self>) {
        self.menu = None;
        let (verb, what) = match &change {
            FactChange::Keep => ("keep", "keep this memory"),
            FactChange::Archive => ("archive", "archive this memory"),
            FactChange::Text(_) => ("text", "save the memory"),
            FactChange::Project(_) => ("project", "change where this applies"),
            FactChange::Forget => ("forget", "forget this memory"),
        };
        let (bot, id, edits) = (self.frame.bot.clone(), fact.to_string(), matches!(change, FactChange::Text(_)));
        let write = Write::new(format!("fact-{fact}/{verb}"), what, move |out| out.bot_memory_set(&bot, &id, &change));
        self.writes.send(if edits { write.then(self.edit_done(fact, cx)) } else { write }, cx);
        cx.notify();
    }

    /// Puts the row back once pocketd took its new text.
    fn edit_done(&self, id: &str, cx: &mut Context<Self>) -> impl Fn(&mut Desktop, &mut Window, &mut Context<Desktop>) + 'static {
        let (view, id) = (cx.entity(), id.to_string());
        move |_, window, cx| {
            view.update(cx, |m, cx| {
                if m.editing.as_ref() == Some(&id) {
                    m.escape(window, cx);
                }
            })
        }
    }

    /// Leaves the edit that is open, giving what opened it the focus.
    pub(crate) fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.editing.take() else { return false };
        self.writes.forget(&format!("fact-{id}"));
        self.writes.forget(&format!("lesson-{id}"));
        if self.form.contains_focused(window, cx) {
            window.focus(&self.opener, cx);
        }
        cx.notify();
        true
    }

    /// `button`, tracked when it is what `id` was last edited from.
    fn opens(&self, id: &str, button: Stateful<Div>) -> Stateful<Div> {
        if self.edited == id { button.track_focus(&self.opener) } else { button }
    }

    fn act(&mut self, f: &Fact, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::Keep => self.change(&f.id, FactChange::Keep, cx),
            Action::Archive => self.change(&f.id, FactChange::Archive, cx),
            Action::Forget => self.change(&f.id, FactChange::Forget, cx),
            Action::Edit => self.start_edit(&f.id, f.text.clone(), window, cx),
        }
    }

    fn start_edit(&mut self, id: &str, text: String, window: &mut Window, cx: &mut Context<Self>) {
        (self.menu, self.editing, self.edited) = (None, Some(id.to_string()), id.to_string());
        self.text.update(cx, |s, cx| {
            s.set_value(text, window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    fn remember(&mut self, lesson: &Lesson, edited: Option<String>, cx: &mut Context<Self>) {
        let (id, edits) = (lesson.id.clone(), edited.map_or(Value::Null, |t| lesson.edits(&t)));
        let write = Write::new(format!("lesson-{id}/remember"), "remember this", move |out| out.draft_accept(&id, edits.clone()));
        self.writes.send(write.then(self.edit_done(&lesson.id, cx)), cx);
        cx.notify();
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fact) = self.editing.clone() else { return };
        let text = self.text.read(cx).value().trim().to_string();
        if let Some(lesson) = self.frame.lessons.iter().find(|l| l.id == fact && !text.is_empty()).cloned() {
            return self.remember(&lesson, Some(text), cx);
        }
        let same = self.frame.memory.as_ref().and_then(|m| m.facts.iter().find(|f| f.id == fact)).is_some_and(|f| f.text == text);
        if text.is_empty() || same {
            self.escape(window, cx);
            return;
        }
        self.change(&fact, FactChange::Text(text), cx);
    }

    /// The rows as they are now; the list keeps its place when some of them change.
    fn place_rows(&mut self, memory: &Memory) {
        let rows = logic::rows(memory, &self.frame.lessons, self.history, self.archived_open);
        if let Some((gone, came)) = super::tasks::logic::splice(&self.rows, &rows) {
            self.list.splice(gone, came);
            self.rows = rows;
        }
    }

    fn row(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let (Some(memory), Some(row)) = (&self.frame.memory, self.rows.get(i)) else { return Empty.into_any_element() };
        let id = match row {
            Row::Lesson(id) | Row::Fact(id) | Row::Entry(id) => id.clone(),
            Row::Head(group, _) => format!("{group:?}"),
            Row::Note => "note".into(),
        };
        let drawn = match row {
            Row::Head(group, n) => Some(self.group_head(*group, *n, memory, cx)),
            Row::Lesson(id) => self.frame.lessons.iter().find(|l| l.id == *id).map(|l| self.lesson_row(l, cx)),
            Row::Fact(id) => memory.facts.iter().find(|f| f.id == *id).map(|f| self.fact_row(f, cx)),
            Row::Entry(id) => memory.history.iter().find(|e| e.id == *id).map(|e| self.entry_row(e, memory, cx)),
            Row::Note => Some(line("Undo works on the latest change to each fact.").text_size(px(12.)).into_any_element()),
        };
        div().id(record(super::manage::logic::Group::Memory, "", &id)).w_full().children(drawn).into_any_element()
    }

    fn group_head(&self, group: Group, n: usize, memory: &Memory, cx: &mut Context<Self>) -> AnyElement {
        let name = match group {
            Group::Suggested => "Suggested",
            Group::New => "New",
            Group::Kept => "Kept",
            Group::Archived => "Archived",
        };
        let head = div()
            .id(SharedString::from(format!("memory-{group:?}")))
            .h(px(32.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(TEXT_2)
            .child(name)
            .child(div().font_weight(FontWeight::NORMAL).child(n.to_string()))
            .child(div().flex_1());
        match group {
            Group::New if n > 1 => {
                let ids: Vec<String> = memory.facts.iter().filter(|f| f.state == "new").map(|f| f.id.clone()).collect();
                let keep = small("memory-keep-all", Variant::Ghost, None, "Keep all").on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    for id in &ids {
                        this.change(id, FactChange::Keep, cx);
                    }
                }));
                head.child(keep).into_any_element()
            }
            Group::Archived => stop(head)
                .cursor_pointer()
                .rounded(px(8.))
                .hover(|s| s.bg(FILL_1))
                .child(icon(if self.archived_open { "chevron-down" } else { "chevron-right" }, 12., TEXT_2))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.archived_open = !this.archived_open;
                    cx.notify();
                }))
                .into_any_element(),
            _ => head.into_any_element(),
        }
    }

    /// The field in a row's place while its text is edited.
    fn edit_row(&self, key: &str, save: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let field = ui::field_box()
            .id("field-text")
            .flex_1()
            .min_w_0()
            .h(px(32.))
            .px(px(10.))
            .flex()
            .items_center()
            .child(Input::new(&self.text).appearance(false).p_0().text_size(px(13.)));
        let cancel =
            small("memory-edit-cancel", Variant::Ghost, None, "Cancel").on_click(cx.listener(|this, _: &ClickEvent, window, cx| _ = this.escape(window, cx)));
        let label = if self.writes.failed(key) { "Retry" } else { self.writes.label(key, save, "Saving…") };
        let save = small("memory-edit-save", Variant::Secondary, None, label);
        let save = self.writes.press(key, save, cx.listener(|this, _: &ClickEvent, window, cx| this.save_edit(window, cx)));
        let buttons = div().flex().flex_none().justify_end().gap(px(4.)).child(cancel).child(save);
        let row = div().track_focus(&self.form).px(px(10.)).py(px(8.)).flex();
        let row = if self.frame.stacked { row.flex_col().gap(px(8.)).child(field.flex_none()) } else { row.items_center().gap(px(4.)).child(field) };
        let row = row.child(buttons);
        div().child(row).children(self.writes.said(key).map(|d| d.px(px(10.)).pb(px(6.)))).into_any_element()
    }

    fn fact_row(&self, f: &Fact, cx: &mut Context<Self>) -> AnyElement {
        if self.editing.as_deref() == Some(f.id.as_str()) {
            return self.edit_row(&format!("fact-{}", f.id), "Save", cx);
        }
        let key = format!("fact-{}", f.id);
        let from = [f.source.label.clone(), when(f, now_ms(), &Local), scope_label(&f.project, &self.frame.scopes)];
        let from: Vec<String> = from.into_iter().filter(|s| !s.is_empty()).collect();
        let text = div()
            .flex_1()
            .min_w(px(140.))
            .child(div().text_size(px(13.)).line_height(px(19.)).text_color(if f.state == "archived" { TEXT_2 } else { TEXT }).child(f.text.clone()))
            .child(div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(from.join(" · ")));
        let new = f.state == "new";
        let answers = new.then(|| {
            let buttons = actions(&f.state).iter().map(|&a| {
                let fact = f.clone();
                let label = match a {
                    Action::Keep => self.writes.label(&format!("{key}/keep"), a.label(), "Saving…"),
                    Action::Forget => self.writes.label(&format!("{key}/forget"), a.label(), "Removing…"),
                    _ => a.label(),
                };
                let button =
                    small(SharedString::from(format!("fact-{}-{a:?}", f.id)), if a == Action::Keep { Variant::Secondary } else { Variant::Ghost }, None, label);
                let button = if a == Action::Edit { self.opens(&f.id, button) } else { button };
                self.writes.press(&key, button, cx.listener(move |this, _: &ClickEvent, window, cx| this.act(&fact, a, window, cx)))
            });
            div().flex().flex_none().gap(px(4.)).children(buttons)
        });
        let more = (!new || !self.frame.scopes.is_empty()).then(|| self.more(f, cx));
        let row = row(SharedString::from(format!("fact-{}", f.id))).child(text).children(answers).children(more);
        div().child(row).children(self.writes.note(&key)).into_any_element()
    }

    /// A lesson the bot suggests: Remember, Edit or Dismiss; editing swaps its text for a field.
    fn lesson_row(&self, l: &Lesson, cx: &mut Context<Self>) -> AnyElement {
        if self.editing.as_deref() == Some(l.id.as_str()) {
            return self.edit_row(&format!("lesson-{}", l.id), "Remember", cx);
        }
        let details = l.lines().into_iter().map(|(label, value)| {
            let value = if label == "You wrote" { format!("“{value}”") } else { value };
            div()
                .flex()
                .gap(px(6.))
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(TEXT_2)
                .child(div().flex_none().child(label))
                .child(div().flex_1().min_w_0().child(value))
        });
        let text = div().flex_1().min_w(px(140.)).child(div().text_size(px(13.)).line_height(px(19.)).text_color(TEXT).child(l.text.clone())).children(details);
        let (remember, edit, dismiss, of) = (l.clone(), l.clone(), l.id.clone(), format!("lesson-{}", l.id));
        let (remembers, dismisses) = (format!("{of}/remember"), format!("{of}/dismiss"));
        let away = Write::new(dismisses.clone(), "dismiss this", move |out| out.draft_dismiss(&dismiss));
        let key = |what: &str| SharedString::from(format!("lesson-{}-{what}", l.id));
        let buttons = div()
            .flex()
            .flex_none()
            .max_w_full()
            .flex_wrap()
            .gap(px(4.))
            .child(self.writes.press(
                &of,
                small(key("dismiss"), Variant::Ghost, None, self.writes.label(&dismisses, "Dismiss", "Dismissing…")),
                cx.listener(move |this, _: &ClickEvent, _, cx| this.writes.send(away.clone(), cx)),
            ))
            .child(self.writes.press(
                &of,
                self.opens(&l.id, small(key("edit"), Variant::Ghost, None, "Edit")),
                cx.listener(move |this, _: &ClickEvent, window, cx| this.start_edit(&edit.id, edit.text.clone(), window, cx)),
            ))
            .child(self.writes.press(
                &of,
                small(key("remember"), Variant::Secondary, None, self.writes.label(&remembers, "Remember", "Saving…")),
                cx.listener(move |this, _: &ClickEvent, _, cx| this.remember(&remember, None, cx)),
            ));
        let row = row(SharedString::from(format!("lesson-{}", l.id))).child(text).child(buttons);
        div().child(row).children(self.writes.note(&of)).into_any_element()
    }

    fn more(&self, f: &Fact, cx: &mut Context<Self>) -> Div {
        let open = self.menu.as_deref() == Some(f.id.as_str());
        let id = f.id.clone();
        let view = cx.weak_entity();
        let trigger = self.keys.opener(
            div()
                .id(SharedString::from(format!("fact-more-{}", f.id)))
                .size(px(24.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .cursor_pointer()
                .when(open, |d| d.bg(FILL_3))
                .hover(|s| s.bg(FILL_3))
                .child(icon("more", 14., TEXT_2)),
            open,
            cx,
            move |_, cx| {
                _ = view.update(cx, |this, cx| {
                    this.menu = Some(id.clone());
                    cx.notify();
                });
            },
        );
        let trigger = if f.state == "new" { trigger } else { self.opens(&f.id, trigger) };
        let key = format!("fact-{}", f.id);
        let menu = open.then(|| {
            let shown = if f.state == "new" { &[][..] } else { actions(&f.state) };
            let items = shown.iter().map(|&a| {
                let fact = f.clone();
                let id = SharedString::from(format!("fact-menu-{a:?}"));
                let item = if a == Action::Forget {
                    ui::danger_row(id, "trash", a.label())
                } else {
                    ui::menu_row(id, if a == Action::Edit { "pencil" } else { "check" }, a.label(), None)
                };
                self.writes.press(&key, stop(item), cx.listener(move |this, _: &ClickEvent, window, cx| this.act(&fact, a, window, cx))).into_any_element()
            });
            let scopes = (!self.frame.scopes.is_empty()).then(|| {
                let choices = std::iter::once(Scope { id: String::new(), name: "All projects".into() }).chain(self.frame.scopes.iter().cloned());
                let rows = choices.map(|s| {
                    let (fact, project) = (f.id.clone(), s.id.clone());
                    let row = stop(ui::menu_pick(
                        SharedString::from(format!("fact-scope-{}", if s.id.is_empty() { "all".into() } else { segment(&s.id) })),
                        div(),
                        &s.name,
                        f.project == s.id,
                    ));
                    let pick = cx.listener(move |this, _: &ClickEvent, _, cx| this.change(&fact, FactChange::Project(project.clone()), cx));
                    self.writes.press(&key, row, pick).into_any_element()
                });
                div().flex().flex_col().when(f.state != "new", |d| d.child(ui::menu_divider())).child(ui::menu_label("Applies to")).children(rows)
            });
            let list = ui::pop(div().occlude().w(px(200.)).p(px(4.)).rounded(px(R_POPOVER)).flex().flex_col())
                .children(items)
                .children(scopes)
                .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.menu = None;
                    cx.notify();
                }));
            ui::dropdown_right(28., ui::menu_in("fact-menu-in", self.keys.menu("fact-menu", list)))
        });
        div().relative().child(trigger).children(menu)
    }

    fn entry_row(&self, e: &MemoryEntry, memory: &Memory, cx: &mut Context<Self>) -> AnyElement {
        let removal = matches!(e.change.as_str(), "archived" | "forgotten");
        let (bot, entry) = (self.frame.bot.clone(), e.id.clone());
        let text = div()
            .flex_1()
            .min_w(px(140.))
            .child(div().text_size(px(13.)).line_height(px(19.)).text_color(if removal { TEXT_2 } else { TEXT }).child(entry_title(e)))
            .child(div().text_size(px(12.)).line_height(px(17.)).text_color(TEXT_2).child(entry_meta(e, &self.frame.name, &memory.facts, &Local)));
        let key = format!("entry-{}", e.id);
        let undo = e.undoable.then(|| {
            let write = Write::new(key.clone(), "undo this", move |out| out.bot_memory_undo(&bot, &entry));
            let undo = small(SharedString::from(format!("undo-{}", e.id)), Variant::Ghost, None, self.writes.label(&key, "Undo", "Undoing…"));
            self.writes.press(&key, undo, cx.listener(move |this, _: &ClickEvent, _, cx| this.writes.send(write.clone(), cx)))
        });
        let head = row(SharedString::from(format!("entry-{}", e.id))).child(text).children(undo);
        div().child(head).children(self.writes.note(&key)).when(e.change == "tidied", |d| d.child(tidy_lines(e))).into_any_element()
    }
}

fn row(id: SharedString) -> Stateful<Div> {
    div().id(id).min_h(px(48.)).px(px(10.)).py(px(6.)).flex().flex_wrap().items_center().gap(px(8.)).rounded(px(8.)).hover(|s| s.bg(FILL_1))
}

/// What a tidy-up did, listed under its row: the lines it merged and the ones it moved to the archive.
fn tidy_lines(e: &MemoryEntry) -> Div {
    let heading = |label: &'static str, n: usize| {
        div()
            .mt(px(2.))
            .flex()
            .items_baseline()
            .gap(px(6.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(TEXT_2)
            .child(label)
            .child(div().font_weight(FontWeight::NORMAL).text_color(TEXT_2).child(n.to_string()))
    };
    let line = |text: String, color: Token| div().truncate().text_size(px(12.)).line_height(px(16.)).text_color(color).child(text);
    let list = |lines: Vec<Div>| div().flex().flex_col().gap(px(4.)).children(lines);
    let mut body = div().flex().flex_col().gap(px(6.)).pl(px(22.)).pr(px(10.)).pb(px(10.));
    if !e.merged.is_empty() {
        let lines = e
            .merged
            .iter()
            .map(|m| {
                let (from, into) = merge_lines(m);
                div().flex().flex_col().min_w_0().child(line(from, TEXT)).child(line(into, TEXT_2))
            })
            .collect();
        body = body.child(heading("Merged", e.merged.len())).child(list(lines));
    }
    if !e.archived.is_empty() {
        let lines = e.archived.iter().map(|t| line(t.clone(), TEXT)).collect();
        body = body.child(heading("Moved to archive", e.archived.len())).child(list(lines));
    }
    body.child(div().text_size(px(12.)).text_color(TEXT_2).child(tidy_undo_note(e)))
}

impl Render for MemoryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(memory) = self.frame.memory.clone() else { return line("Loading memory…") };
        if let Some(l) = self.want_edit.as_ref().and_then(|id| self.frame.lessons.iter().find(|l| l.id == *id)).cloned() {
            self.want_edit = None;
            self.history = false;
            self.start_edit(&l.id, l.text, window, cx);
        }
        if memory.facts.is_empty() && memory.history.is_empty() && self.frame.lessons.is_empty() {
            return line(i18n::tf("Things you ask {} to remember will appear here.", &[&self.frame.name]));
        }
        self.place_rows(&memory);
        let head = (!memory.history.is_empty()).then(|| {
            let views = [(false, "Memories"), (true, "History")];
            let view = cx.weak_entity();
            let pick = move |history: &bool, _: &mut Window, cx: &mut App| {
                _ = view.update(cx, |this, cx| {
                    (this.history, this.menu, this.editing) = (*history, None, None);
                    this.at.go(0);
                    this.list.scroll_to(ListOffset::default());
                    cx.notify();
                });
            };
            div().px(px(10.)).pb(px(4.)).flex().child(choices("memory-view", &views, self.history, true, pick))
        });
        let count = self.rows.len();
        let body = if count == 0 {
            line(i18n::tf("Things you ask {} to remember will appear here.", &[&self.frame.name]))
        } else if count <= FLAT {
            div().children((0..count).map(|i| self.row(i, cx)))
        } else {
            let state = self.list.clone();
            let stops: Vec<usize> = (0..count).filter(|i| !matches!(self.rows[*i], Row::Head(..) | Row::Note)).collect();
            self.at.settle(&stops);
            let rows = list(
                state.clone(),
                cx.processor(|this, i: usize, _, cx| this.at.row(i, div().id(("memory-row", i)).w_full().child(this.row(i, cx))).into_any_element()),
            )
            .size_full();
            let rows = div().id("memory-rows").size_full().on_scroll(inner_wheel(&state, &self.wheel, &self.page)).child(rows);
            let rows = div().relative().h(px(HEIGHT)).child(rows).vertical_scrollbar(&state);
            self.at.among(rows, stops, move |i| state.scroll_to_reveal_item(i))
        };
        div().children(head).child(body)
    }
}
