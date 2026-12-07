//! The page for one bot file or proposed skill: rendered markdown, Edit to write (double-click, Esc to stop), saved on
//! blur, the conflict bar, and Approve / Reject for a skill that waits for the owner.

use super::file_doc::{EMPTY_SOUL, FileDoc, Status, counts, title};
use super::logic::{SkillState, skill_rows, without_front_matter};
use super::{BotSettings, BotSettingsEvent, Page};
use agents::bots::Roster;
use gpui_kit::base::text::TextView;
use gpui_kit::component::input::{Editor as CodeEditor, EditorState, InputEvent};
use gpui_kit::component::text::TextViewState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::{Segment, Variant};

pub(crate) struct Editor {
    pub(crate) doc: FileDoc,
    code: Entity<EditorState>,
    md: Entity<TextViewState>,
    editing: bool,
    /// For a proposed skill: its name and why the bot proposed it.
    draft: Option<(String, String)>,
    _subs: Vec<Subscription>,
}

impl Editor {
    pub(super) fn new(bot: &str, path: &str, request: &str, window: &mut Window, cx: &mut Context<BotSettings>) -> Self {
        let mut doc = FileDoc::new(bot, path);
        doc.reading(request);
        Self::with(doc, None, window, cx)
    }

    pub(super) fn draft(roster: &Roster, draft: &str, window: &mut Window, cx: &mut Context<BotSettings>) -> Self {
        let d = roster.drafts.iter().find(|d| d.id == draft);
        let text = |k: &str| d.and_then(|d| d.body.get(k)).and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let bot = d.map(|d| d.bot_id.clone()).unwrap_or_default();
        let mut e = Self::with(
            FileDoc::new(&bot, &format!("skills/{}/SKILL.md", text("name"))),
            Some((text("name"), d.map(|d| d.why.clone()).unwrap_or_default())),
            window,
            cx,
        );
        e.show_text(&text("body"), window, cx);
        e
    }

    fn with(doc: FileDoc, draft: Option<(String, String)>, window: &mut Window, cx: &mut Context<BotSettings>) -> Self {
        let code = cx.new(|cx| EditorState::new(window, cx).line_number(false).soft_wrap(true));
        let md = cx.new(|cx| TextViewState::markdown("", cx));
        let focus = code.focus_handle(cx);
        let subs = vec![
            cx.subscribe(&code, |this, code, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let text = code.read(cx).value().to_string();
                    if let Some(e) = this.editor.as_mut() {
                        e.doc.edit(&text);
                        e.md.update(cx, |md, cx| md.set_text(without_front_matter(&text), cx));
                    }
                    cx.notify();
                }
            }),
            cx.on_blur(&focus, window, |this, _, cx| this.save(cx)),
        ];
        Self { doc, code, md, editing: false, draft, _subs: subs }
    }

    /// Puts `text` in both the editor and the rendered view (a load, or Use theirs).
    pub(super) fn show_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<BotSettings>) {
        self.code.update(cx, |c, cx| c.set_value(text.to_string(), window, cx));
        self.md.update(cx, |md, cx| md.set_text(without_front_matter(text), cx));
    }
}

impl BotSettings {
    fn set_editing(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        if e.doc.read_only() || e.doc.status() == Status::Loading {
            return;
        }
        e.editing = on;
        if !on {
            self.save(cx);
        }
        cx.notify();
    }

    fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        if let Some(w) = e.doc.keep_mine() {
            cx.emit(BotSettingsEvent::Write { bot: e.doc.bot_id.clone(), path: e.doc.path.clone(), content: w.content, base: w.base });
        }
        cx.notify();
    }

    fn use_theirs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        if let Some(text) = e.doc.use_theirs() {
            e.show_text(&text, window, cx);
        }
        cx.notify();
    }

    /// A double-click on the text starts Edit.
    fn edit_on_double_click(cx: &mut Context<Self>) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
            if ev.click_count == 2 {
                this.set_editing(true, cx);
            }
        })
    }

    /// The Approve / Reject pair for what waits for the owner on this page, if anything does.
    fn verdict(&self, cx: &mut Context<Self>) -> Option<Div> {
        let e = self.editor.as_ref()?;
        let bot = self.bot.as_deref()?;
        let (approve, reject) = match &self.page {
            Page::Draft(id) => (BotSettingsEvent::AcceptDraft(id.clone()), BotSettingsEvent::DismissDraft(id.clone())),
            _ => {
                let skills = self.roster.skills.get(bot).map(Vec::as_slice).unwrap_or_default();
                let row = skill_rows(bot, skills, &[]).into_iter().find(|r| r.path().as_deref() == Some(e.doc.path.as_str()))?;
                let SkillState::Unapproved { sha } = row.state else { return None };
                let name = row.name;
                (BotSettingsEvent::ApproveSkill { bot: bot.into(), name: name.clone(), sha }, BotSettingsEvent::RejectSkill { bot: bot.into(), name })
            }
        };
        let emit = |ev: BotSettingsEvent| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                cx.emit(ev.clone());
                this.back(cx);
            })
        };
        Some(
            div()
                .flex()
                .gap(px(8.))
                .child(ui::button("bot-file-reject", Variant::Secondary, None, "Reject").on_click(emit(reject)))
                .child(ui::button("bot-file-approve", Variant::Primary, None, "Approve").on_click(emit(approve))),
        )
    }

    pub(super) fn editor_view(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(e) = self.editor.as_ref() else { return div() };
        let status = e.doc.status();
        let back = if self.from_root { "Back to Settings" } else { "Back to Home" };
        let heading = match &e.draft {
            Some((name, _)) => name.clone(),
            None => title(&e.doc.path),
        };
        let top = div()
            .px(px(14.))
            .pt(px(10.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(ui::link("bot-file-back", back).on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.back(cx))))
            .child(
                // As tall as the small Read | Edit control (24 + 3 above and below), so a read-only file's heading sits
                // where Soul's and Memory's do.
                div()
                    .min_h(px(30.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).child(heading))
                    .when(!e.doc.read_only(), |d| {
                        let modes = vec![
                            Segment { icon: None, value: false, label: "Read".into(), badge: None },
                            Segment { icon: None, value: true, label: "Edit".into(), badge: None },
                        ];
                        d.child(ui::segmented(modes, e.editing, true, false, |this: &mut Self, on, cx| this.set_editing(on, cx), cx))
                    }),
            )
            .when_some(e.draft.as_ref().map(|(_, why)| why.clone()).filter(|w| !w.trim().is_empty()), |d, why| {
                d.child(div().text_size(px(12.)).line_height(px(16.)).text_color(TEXT_3).child(format!("Proposed: {why}")))
            });
        let conflict = (status == Status::Conflict).then(|| {
            div()
                .mx(px(14.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(8.))
                .bg(FILL_2)
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().text_size(px(12.5)).text_color(TEXT).child(e.doc.conflict_line()))
                .when(e.doc.theirs_ready(), |d| {
                    d.child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                ui::button("bot-file-keep", Variant::Secondary, None, "Keep mine")
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.keep_mine(cx))),
                            )
                            .child(
                                ui::button("bot-file-theirs", Variant::Secondary, None, "Use theirs")
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.use_theirs(window, cx))),
                            ),
                    )
                })
        });
        let body = if e.editing {
            div()
                .flex_1()
                .min_h_0()
                .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        this.set_editing(false, cx);
                    }
                }))
                .child(CodeEditor::new(&e.code).bordered(false).size_full().font_family(SANS).text_size(px(13.)))
        } else if e.doc.text().trim().is_empty() && e.draft.is_none() && status != Status::Loading {
            div()
                .flex_1()
                .p(px(14.))
                .text_size(px(13.))
                .text_color(TEXT_3)
                .child(if e.doc.read_only() { "Empty." } else { EMPTY_SOUL })
                .on_mouse_down(MouseButton::Left, Self::edit_on_double_click(cx))
        } else {
            div()
                .flex_1()
                .min_h_0()
                .px(px(14.))
                .on_mouse_down(MouseButton::Left, Self::edit_on_double_click(cx))
                .child(TextView::new(&e.md).selectable(true).scrollable(true).size_full().font_family(SANS).text_size(px(13.)))
        };
        let verdict = self.verdict(cx);
        let foot_note = if verdict.is_some() {
            "Approve to let runs use this skill.".to_string()
        } else if e.draft.is_some() || e.doc.read_only() {
            "Read only. A skill changes only when you approve a new version.".to_string()
        } else {
            format!("{} · {}", counts(e.doc.text()), status.label())
        };
        // The note wraps so Approve / Reject keep their room.
        let foot = div()
            .px(px(14.))
            .py(px(8.))
            .border_t(px(0.5))
            .border_color(SEPARATOR)
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().min_w_0().text_size(px(11.5)).text_color(if matches!(status, Status::Failed(_)) { FAILED } else { TEXT_3 }).child(foot_note))
            .children(verdict);
        div().size_full().flex().flex_col().gap(px(8.)).child(top).children(conflict).child(body).child(foot)
    }
}

impl BotSettings {
    /// Capture: switch Read / Edit as the segmented control does.
    pub(crate) fn edit_for_capture(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set_editing(on, cx);
    }

    /// Capture: type `text` into the open file and leave it, as a blur would.
    pub(crate) fn type_for_capture(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = self.editor.as_mut() {
            e.doc.edit(text);
            e.show_text(text, window, cx);
        }
        self.save(cx);
    }
}
