//! What a hand-in stands on: its checks, proof, decisions and open points, and a second opinion on it.

use super::acts;
use super::blocks::Fold;
use super::drafts;
use super::logic;
use super::page::{chip, link_row, meta, note, prose, retry_row, small};
use crate::bot_chat::attach::image_key;
use crate::desktop::Desktop;
use crate::lightbox::{Gallery as _, Loaded, Picture};
use crate::modals::focus::{self, stop};
use agents::bots::work::{Change, Part, TaskKey, WorkCache, WorkCheck, WorkNote, WorkTask};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;
use ui::{StepMark, Variant};

fn standing(check: &WorkCheck) -> (StepMark, &str, Token) {
    match check.status.as_str() {
        "passed" => (StepMark::Done, "Passed", SUCCESS_TEXT),
        "failed" => (StepMark::Failed, "Failed", FAILED_TEXT),
        "unchecked" => (StepMark::Next, "Not checked", TEXT),
        other => (StepMark::Next, other, TEXT),
    }
}

/// How the check was made and who says so; empty for one nobody made.
fn account(check: &WorkCheck) -> String {
    let source = match check.source.as_str() {
        "seen" => "Zoes saw this command finish without an error",
        "word" => "Bot’s word",
        other => other,
    };
    let how = if check.command.is_empty() { check.how.clone() } else { String::new() };
    let sha = if check.outdated { String::new() } else { logic::short(&check.commit) };
    [how, sha, source.into()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// What moved on since an outdated check was made.
fn outdated(check: &WorkCheck, head: &str) -> Option<String> {
    let (sha, head) = (logic::short(&check.commit), logic::short(head));
    check.outdated.then(|| match head {
        head if head.is_empty() => format!("Out of date · {sha} is not the latest commit"),
        // Files changed after the hand-in without a commit.
        head if head == sha => format!("Out of date · Files changed since {sha}"),
        head => format!("Out of date · {sha} predates {head}"),
    })
}

/// A proof image's id in the chat's image store; the preview reads its file name off the end.
fn kept_as(file: &str, name: &str) -> String {
    format!("{file}/{name}")
}

pub(super) fn code(text: impl Into<SharedString>) -> Div {
    div()
        .max_w_full()
        .min_w_0()
        .px(px(5.))
        .rounded(px(4.))
        .bg(FILL_3)
        .font_family(code_font())
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(TEXT)
        .truncate()
        .child(text.into())
}

pub(super) fn point(text: Option<&String>, id: String) -> Div {
    let Some(text) = text else { return div() };
    div().pb(px(6.)).child(prose(id, text))
}

impl Desktop {
    pub(super) fn check_row(&self, page: &WorkTask, i: usize, first: bool, width: f32, cx: &mut Context<Self>) -> Div {
        let Some(check) = page.handin.as_ref().and_then(|h| h.checks.get(i)) else { return div() };
        let (mark, word, ink) = standing(check);
        let head = self.picked_task().and_then(|(_, t)| t.changes.as_ref()?.branches.first().map(|b| b.head.clone())).unwrap_or_default();
        let (said, old) = (account(check), outdated(check, &head));
        let facts = (!said.is_empty() || !check.command.is_empty() || old.is_some()).then(|| {
            let line = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.))
                .when(!check.command.is_empty(), |d| d.child(code(check.command.clone())))
                .when(!said.is_empty(), |d| d.child(meta(said).max_w_full()));
            let line = div().pl(px(if width < 400. { 0. } else { 24. })).child(line).children(old.map(|m| meta(m).text_color(WAITING_TEXT)));
            match (check.source.as_str(), check.item_id.as_str()) {
                ("seen", item) if !item.is_empty() => {
                    let item = item.to_string();
                    stop(div().id(("task-check-source", i)))
                        .cursor_pointer()
                        .rounded(px(6.))
                        .hover(|s| s.bg(FILL_1))
                        .child(line)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.reveal_event(&item, cx)))
                        .into_any_element()
                }
                _ => line.into_any_element(),
            }
        });
        div()
            .min_h(px(46.))
            .py(px(6.))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(4.))
            .child(focus::mark(match check.status.as_str() {
                "passed" => "check-passed",
                "failed" => "check-failed",
                _ => "check-not-checked",
            }))
            .when(check.outdated, |d| d.child(focus::mark("check-outdated")))
            .when(!check.source.is_empty(), |d| d.child(focus::mark(if check.source == "seen" { "check-source-observed" } else { "check-source-bot" })))
            .when(!first, |d| d.border_t_1().border_color(SEPARATOR))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .child(div().h(px(19.)).flex().flex_none().items_center().child(ui::step_mark(mark, 16.)))
                    .child(div().flex_1().min_w_0().font_weight(FontWeight::MEDIUM).text_color(TEXT).child(check.text.clone()))
                    .child(div().flex_none().text_color(ink).child(word.to_string())),
            )
            .children(facts)
    }

    /// Opens the event `id` in Activity and brings it into view.
    fn reveal_event(&mut self, id: &str, cx: &mut Context<Self>) {
        let at = self.bot_screens.tasks.reader.blocks.iter().position(|b| matches!(b, super::Block::Event(_, e) if e == id));
        let Some(at) = at else { return };
        self.turn_page(|v| _ = v.open.insert(Fold::Event(id.to_string())), cx);
        self.bot_screens.tasks.reader.list.scroll_to(ListOffset { item_ix: at.saturating_sub(1), offset_in_item: px(0.) });
    }

    /// Asks for the images of the hand-in on the page, and hands the ones that came to the chat's image store.
    pub(super) fn read_shown_proof(&mut self, key: &TaskKey, cx: &mut Context<Self>) {
        let Some(cache) = self.agents.work.tasks.get(key) else { return };
        let Some(page) = &cache.page else { return };
        let wanted: Vec<_> = page.proof.iter().filter(|p| p.kind == "image" && !p.file_id.is_empty()).map(|p| (p.file_id.clone(), p.name.clone())).collect();
        for (file, name) in wanted {
            let part = Part::File(file.clone());
            let cache = &self.agents.work.tasks[key];
            if let Some(bytes) = cache.files.get(&file).cloned() {
                let (kept, id) = (&mut self.bot_screens.chat.images.loaded, kept_as(&file, &name));
                let at = image_key(&key.bot, &id);
                if let std::collections::hash_map::Entry::Vacant(place) = kept.entry(at) {
                    place.insert(Loaded::Waiting);
                    self.on_bot_attachment(&key.bot, &id, name, bytes.to_vec(), cx);
                }
            } else if !cache.failed.contains_key(&part) {
                self.agents.work.read(&self.outbox.local, key, part);
            }
        }
    }

    /// The image at most as large as `most`, its caption under it; a press opens it in full.
    pub(super) fn proof_image(&self, t: &WorkCache, page: &WorkTask, i: usize, most: (f32, f32), cx: &mut Context<Self>) -> Div {
        let Some(p) = page.proof.get(i) else { return div() };
        let part = Part::File(p.file_id.clone());
        if page.copy && !t.files.contains_key(&p.file_id) {
            return div().w(px(most.0)).child(meta(p.name.clone()).truncate()).child(self.needs_online(page, "file"));
        }
        if let Some(why) = t.failed.get(&part) {
            return div().w(px(most.0)).child(retry_row("task-proof-retry", &format!("Couldn’t open {}.", p.name), &why.message, part, cx));
        }
        let caption = if p.caption.is_empty() { p.name.clone() } else { p.caption.clone() };
        let url = image_key(&page.row.bot_id, &kept_as(&p.file_id, &p.name));
        let (w, h, shown) = match self.bot_screens.chat.images.loaded.get(&url) {
            Some(Loaded::Ready(path, (w, h))) => {
                let scale = (most.0 / w).min(most.1 / h).min(1.);
                (w * scale, h * scale, img(path.clone()).size_full().object_fit(ObjectFit::Contain).into_any_element())
            }
            Some(Loaded::Failed) => (most.0, 60., note(format!("Couldn’t open {}.", p.name)).p(px(12.)).into_any_element()),
            _ => (most.0, most.1, note("Loading proof…").p(px(12.)).into_any_element()),
        };
        let group = SharedString::from(format!("task-proof-{}", p.id));
        let pictures = vec![Picture { alt: caption.clone(), url }];
        let (drawn, at) = (self.bot_screens.chat.images.drawn.clone(), (group.clone(), 0));
        let held = self.bot_screens.chat.images.lightbox.as_ref().is_some_and(|l| l.shows(&group, 0));
        let probe = canvas(move |b, _, _| _ = drawn.borrow_mut().insert(at.clone(), b), |_, _, _, _| {}).absolute().inset_0();
        div().w(px(most.0)).child(
            stop(div().id(SharedString::from(format!("task-proof-image-{}", p.id))))
                .flex()
                .flex_col()
                .gap(px(6.))
                .cursor_pointer()
                .child(
                    div()
                        .relative()
                        .w(px(w))
                        .h(px(h))
                        .rounded(px(8.))
                        .overflow_hidden()
                        .bg(WELL)
                        .shadow(vec![ui::ring(SEPARATOR, 1.)])
                        .when(held, |d| d.opacity(0.))
                        .child(shown)
                        .child(probe),
                )
                .child(div().flex().items_center().gap(px(6.)).child(meta(caption).min_w_0()).child(icon("zoom-in", 14., TEXT_2)))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_lightbox(group.clone(), pictures.clone(), 0, window, cx))),
        )
    }

    pub(super) fn proof_block(&self, t: &WorkCache, page: &WorkTask, i: usize, cx: &mut Context<Self>) -> Div {
        let Some(p) = page.proof.get(i) else { return div() };
        let row = div().pb(px(12.));
        let caption = if p.caption.is_empty() { p.name.clone() } else { p.caption.clone() };
        match p.kind.as_str() {
            "image" => row.child(self.proof_image(t, page, i, (320., 180.), cx)),
            "output" => {
                let lines = p.output.lines().count();
                let fold = Fold::Output(p.id.clone());
                let open = lines <= 6 || self.bot_screens.tasks.picked.as_ref().is_some_and(|k| self.bot_screens.tasks.reader.view(k).open.contains(&fold));
                row.child(
                    div()
                        .px(px(12.))
                        .py(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(SEPARATOR)
                        .bg(WELL)
                        .font_family(code_font())
                        .text_size(px(12.))
                        .line_height(px(20.))
                        .when(!p.caption.is_empty(), |d| d.child(meta(p.caption.clone()).font_family(ui_font())))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .text_color(TEXT)
                                .child(icon("terminal", 15., TEXT_BODY))
                                .child(div().min_w_0().child(p.command.clone())),
                        )
                        .when(open, |d| {
                            let text = SharedString::from(p.output.clone());
                            let styled = StyledText::new(text.clone());
                            let id = SharedString::from(format!("task-output-{}", p.id));
                            d.child(div().text_color(TEXT_2).child(crate::chat::selectable::selectable(id, text, styled.layout().clone(), styled)))
                        })
                        .when(lines > 6, |d| {
                            d.child(
                                link_row(SharedString::from(format!("task-output-fold-{}", p.id)))
                                    .font_family(ui_font())
                                    .text_color(TEXT_2)
                                    .child(if open { "Hide output" } else { "Show output" })
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.fold_task(fold.clone(), cx))),
                            )
                        }),
                )
            }
            "link" => {
                let host = p.url.split("//").nth(1).unwrap_or(&p.url).split('/').next().unwrap_or_default().to_string();
                let url = p.url.clone();
                let open = small(SharedString::from(format!("task-proof-open-{}", p.id)), Variant::Secondary, Some("external"), "Open")
                    .on_click(move |_, _, cx| cx.open_url(&url));
                row.child(proof_row("link", if caption.is_empty() { p.url.clone() } else { caption }, host, vec![open]))
            }
            _ => {
                let reachable = !page.copy || t.files.contains_key(&p.file_id);
                let button = |id: &str, label: &'static str, open: bool| {
                    let b = small(SharedString::from(format!("task-proof-{id}-{}", p.id)), Variant::Secondary, None, label);
                    if !reachable {
                        return super::page::off(b);
                    }
                    let want = WantedFile { key: page.row.key(), file: p.file_id.clone(), name: p.name.clone(), open };
                    b.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.want_proof(want.clone(), cx)))
                };
                let buttons = vec![button("open", "Open", true), button("save", "Save as…", false)];
                let facts = if p.caption.is_empty() { logic::size(p.size) } else { format!("{} · {}", p.name, logic::size(p.size)) };
                let missing = (!reachable).then(|| self.needs_online(page, "file").pt(px(4.)));
                row.child(proof_row("file", caption, facts, buttons)).children(missing)
            }
        }
    }

    /// How the second opinion goes, or that it found nothing.
    pub(super) fn opinion_state(&self, t: &WorkCache, page: &WorkTask, i: usize, cx: &mut Context<Self>) -> Div {
        let Some(run) = page.runs.get(i) else { return div() };
        let row = div().pb(px(8.)).flex().flex_wrap().items_center().gap(px(8.)).child(provider_icon(&run.agent, 14., TEXT));
        match run.state.as_str() {
            "done" => row.child(note("No findings.").id("review-done")),
            "failed" => {
                let branch = super::sheets::reviewed(t).filter(|_| page.offers("review") && acts::pending(t).is_none()).map(|b| b.id.clone());
                let (key, agent) = (page.row.key(), run.agent.clone());
                let retry = branch.map(|branch| {
                    small("task-review-retry", Variant::Secondary, None, "Retry").on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.act_on_task(&key, Change::Review { branch: branch.clone(), agent: agent.clone() }, acts::Then::Nothing, cx);
                    }))
                });
                let said = format!("Review failed. {}", run.error);
                row.child(note(said.trim_end().to_string()).id("review-failed").min_w_0().text_color(FAILED_TEXT)).children(retry)
            }
            _ => row.child(note("Reviewing changes…").id("review-working")),
        }
    }

    pub(super) fn opinion_row(&self, t: &WorkCache, page: &WorkTask, i: usize, cx: &mut Context<Self>) -> Div {
        let Some(f) = page.findings.get(i) else { return div() };
        let place = format!("{}:{}", logic::middle(&f.path, 48), f.line);
        let known = t.changes.as_ref().and_then(|c| {
            let b = c.branches.iter().position(|b| b.id == f.branch_id)?;
            c.branches[b].files.iter().any(|x| x.path == f.path).then_some(b)
        });
        let path = f.path.clone();
        let jump = link_row(("task-finding", i))
            .max_w_full()
            .font_family(code_font())
            .text_size(px(12.))
            .text_color(TEXT)
            .child(div().min_w_0().truncate().child(place));
        let jump = match known {
            Some(b) => jump.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.show_file(b, &path, cx))).into_any_element(),
            None => jump.cursor_default().into_any_element(),
        };
        div()
            .py(px(6.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .when(i > 0, |d| d.border_t_1().border_color(SEPARATOR))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(provider_icon(&f.agent, 14., TEXT))
                    .child(meta(provider_name(&f.agent).to_string()))
                    .child(jump)
                    .when(f.outdated, |d| d.child(chip("Out of date").text_color(WAITING_TEXT))),
            )
            .child(prose(format!("task-finding-{}", f.id), &f.text))
            .children(self.add_finding(t, page, i, cx))
    }

    /// Puts a finding among the notes to send back.
    fn add_finding(&self, t: &WorkCache, page: &WorkTask, i: usize, cx: &mut Context<Self>) -> Option<Div> {
        let f = page.findings.get(i).filter(|f| page.offers("sendback") && t.round == 0 && !f.outdated && f.line > 0)?;
        let at =
            WorkNote { branch_id: f.branch_id.clone(), path: f.path.clone(), side: f.side.clone(), line: f.line, text: f.text.clone(), ..Default::default() };
        let draft = self.task_draft(self.bot_screens.tasks.picked.as_ref()?);
        let added = drafts::is_added(&draft, &at);
        let b = small(("task-finding-add", i), Variant::Secondary, added.then_some("check"), if added { "Added" } else { "Add to send back" });
        let b = if added || drafts::full(&draft) || acts::pending(t).is_some() || self.bot_screens.writes.down() {
            super::page::off(b)
        } else {
            b.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.stage_note(&at, cx)))
        };
        Some(div().flex().child(b))
    }

    /// Opens a file's diff and brings it into view.
    pub(super) fn show_file(&mut self, branch: usize, path: &str, cx: &mut Context<Self>) {
        let Some((_, cache)) = self.picked_task() else { return };
        let Some(file) = super::blocks::file_key(cache, branch, path, false) else { return };
        self.turn_page(|v| v.file = Some(Some(file)), cx);
        let reader = &self.bot_screens.tasks.reader;
        let at = reader.blocks.iter().position(|b| matches!(b, super::Block::Diff(_)));
        if let Some(at) = at {
            reader.list.scroll_to(ListOffset { item_ix: at.saturating_sub(1), offset_in_item: px(0.) });
        }
    }

    /// Opens or keeps a proof file, reading it first when it isn't here yet.
    fn want_proof(&mut self, want: WantedFile, cx: &mut Context<Self>) {
        if self.agents.work.tasks.get(&want.key).is_none_or(|t| !t.files.contains_key(&want.file)) {
            self.agents.work.read(&self.outbox.local, &want.key, Part::File(want.file.clone()));
        }
        self.bot_screens.tasks.wanted = Some(want);
        self.save_read_proof(cx);
    }

    /// Opens the proof file asked for, or asks where to keep it, once its bytes are here.
    pub(super) fn save_read_proof(&mut self, cx: &mut Context<Self>) {
        let tasks = &mut self.bot_screens.tasks;
        let Some(WantedFile { key, file, name, open }) = &tasks.wanted else { return };
        let Some(cache) = self.agents.work.tasks.get(key) else { return };
        let (name, open) = (name.clone(), *open);
        if cache.failed.contains_key(&Part::File(file.clone())) {
            tasks.wanted = None;
            return self.fail(format!("Couldn’t {} {name}.", if open { "open" } else { "save" }), cx);
        }
        let Some(bytes) = cache.files.get(file).cloned() else { return };
        tasks.wanted = None;
        if open {
            return self.save_bot_file(name, bytes.to_vec(), cx);
        }
        let asked = cx.prompt_for_new_path(std::path::Path::new(&crate::modals::form::home()), Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = asked.await else { return };
            let wrote = cx.background_spawn(async move { std::fs::write(path, &*bytes) }).await;
            this.update(cx, |d, cx| match wrote {
                Ok(()) => d.tell(format!("Saved {name}"), cx),
                Err(e) => d.fail(format!("Couldn’t save {name}. {e}"), cx),
            })
            .ok();
        })
        .detach();
    }
}

/// A proof file to open or to keep, until its bytes are here.
#[derive(Clone)]
pub(super) struct WantedFile {
    key: TaskKey,
    file: String,
    name: String,
    open: bool,
}

fn proof_row(glyph: &str, title: String, facts: String, buttons: Vec<Stateful<Div>>) -> Div {
    div()
        .min_h(px(44.))
        .px(px(12.))
        .py(px(8.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(SEPARATOR)
        .child(icon(glyph, 15., TEXT_2))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().text_size(px(13.)).line_height(px(18.)).font_weight(FontWeight::MEDIUM).text_color(TEXT).child(title))
                .child(meta(facts).truncate()),
        )
        .children(buttons)
}

#[cfg(test)]
mod tests {
    use super::{WorkCheck, account, outdated};

    fn check(source: &str) -> WorkCheck {
        WorkCheck { commit: "bd20a4f11".into(), source: source.into(), ..Default::default() }
    }

    #[test]
    fn a_check_names_who_says_it_passed() {
        let seen = WorkCheck { command: "npm test".into(), how: "npm test".into(), ..check("seen") };
        assert_eq!(account(&seen), "bd20a4f · Zoes saw this command finish without an error");
        let word = WorkCheck { how: "Read the page".into(), ..check("word") };
        assert_eq!(account(&word), "Read the page · bd20a4f · Bot’s word");
    }

    #[test]
    fn a_check_nobody_made_claims_nothing() {
        let none = WorkCheck { status: "unchecked".into(), ..Default::default() };
        assert_eq!((account(&none).as_str(), outdated(&none, "bd20a4f")), ("", None));
    }

    #[test]
    fn an_old_check_says_apart_from_its_source_what_moved_on_since() {
        let old = WorkCheck { outdated: true, ..check("word") };
        assert_eq!(account(&old), "Bot’s word");
        assert_eq!(outdated(&old, "c41d9aa22").as_deref(), Some("Out of date · bd20a4f predates c41d9aa"));
        assert_eq!(outdated(&old, "bd20a4f11").as_deref(), Some("Out of date · Files changed since bd20a4f"));
    }
}
