use super::listing::reviewed_by;
use super::{Detail, Fix, Triage, TriageEvent, now};
use crate::git_ui::pull_request::{PrEvent, PrSide, Undo, conflict_prompt, fix_prompt};
use crate::triage::detail::Tab;
use git::github::{self, Check, Comment, Gate, Note, Pr, PrState, Thread};
use git::triage::Item;
use gpui_kit::*;
use std::sync::Arc;
use std::time::Duration;

impl Fix {
    fn of<'a>(&self, pr: &'a Pr) -> (Vec<&'a Check>, Vec<&'a Thread>) {
        (pr.runs.iter().filter(|c| self.checks.contains(&c.name)).collect(), pr.threads.iter().filter(|t| self.threads.contains(&t.id)).collect())
    }
}

impl Triage {
    pub(super) fn act_on(&mut self, ev: &PrEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.list.open.clone() else { return };
        let (url, number) = (item.url.clone(), item.number);
        match ev {
            PrEvent::Refresh => {
                if let Some(d) = self.details.get_mut(&url) {
                    d.failed = false;
                }
                self.read_detail(Duration::ZERO, window, cx);
                cx.notify();
            }
            PrEvent::OpenUrl(url) => cx.emit(TriageEvent::OpenUrl(url.clone())),
            PrEvent::ShowConversation => self.show_tab(Tab::Conversation, window, cx),
            PrEvent::ViewThread(id) => self.show_code(id, window, cx),
            PrEvent::OpenSession => {
                if let Some(s) = self.side.sessions.get(&url) {
                    cx.emit(TriageEvent::OpenSession(s.id.clone()));
                }
            }
            PrEvent::Fix { checks, threads, conflict } => {
                self.hand_over(&item, Fix { checks: checks.clone(), threads: threads.clone(), conflict: *conflict }, cx);
            }
            PrEvent::Conflict => self.hand_over(&item, Fix { conflict: true, ..Fix::default() }, cx),
            PrEvent::Approve => {
                let change = reviewed_by(item.account.clone());
                self.run("Approving…", item, github::approve_argv(&url), format!("Approved PR #{number}"), change, window, cx);
            }
            PrEvent::Ready => {
                self.run("Marking ready…", item, github::ready_argv(&url), format!("PR #{number} is ready for review"), |i| i.draft = false, window, cx);
            }
            PrEvent::Merge if self.shown().is_some_and(|pr| pr.gate() == Gate::Ready) => {
                let argv = github::merge_argv(&url, self.pr.read(cx).track.method);
                let said = format!("Merged PR #{number} into {}", item.base);
                self.run("Merging…", item, argv, said, |i| i.state = PrState::Merged, window, cx);
            }
            PrEvent::Rerun(name) => {
                let run = self.shown().and_then(|pr| github::run_id(&pr.runs.iter().find(|c| c.name == *name)?.url));
                if let Some(id) = run {
                    self.run("Re-running…", item.clone(), github::rerun_in_argv(&item.repo, id), format!("Re-running {name}"), |_| {}, window, cx);
                }
            }
            PrEvent::RequestChanges { tree, body } => self.request_changes(tree.clone(), body.clone(), window, cx),
            PrEvent::Comment { tree, body } => self.comment(tree.clone(), body.clone(), window, cx),
            PrEvent::Reply { thread, body } => self.reply(item, thread, body, window, cx),
            PrEvent::Resolve { thread, resolved } => self.resolve(url, thread.clone(), *resolved, true, window, cx),
            PrEvent::Undo => {
                if let Some(Undo { tree, thread, resolved }) = self.pr.update(cx, PrSide::take_undo) {
                    self.resolve(tree, thread, resolved, false, window, cx);
                }
            }
            // The rest is about a worktree, which this page has none of.
            PrEvent::Merge | PrEvent::OpenComposer | PrEvent::Write | PrEvent::Create | PrEvent::SetDraft(_) | PrEvent::Apply(_) | PrEvent::DeleteMerged(_) => {
            }
        }
    }

    pub(super) fn shown(&self) -> Option<&Pr> {
        Some(&*self.details.get(self.open_url()?)?.pr)
    }

    /// Sends what holds the PR back to an agent.
    fn hand_over(&mut self, item: &Item, fix: Fix, cx: &mut Context<Self>) {
        let Some(pr) = self.shown() else { return };
        let (checks, threads) = fix.of(pr);
        let said = (!checks.is_empty() || !threads.is_empty()).then(|| fix_prompt(pr, &checks, &threads));
        let text: Vec<String> = said.into_iter().chain(fix.conflict.then(|| conflict_prompt(&pr.base))).collect();
        if !text.is_empty() {
            cx.emit(TriageEvent::Send { url: item.url.clone(), text: text.join("\n\n"), fix });
        }
    }

    /// The session `agent` was sent `fix` for the PR at `url`, and works on it now.
    pub(super) fn sent(&mut self, url: &str, agent: &str, name: &str, fix: &Fix, cx: &mut Context<Self>) {
        let Some(pr) = self.details.get(url).map(|d| d.pr.clone()) else { return };
        let (checks, threads) = fix.of(&pr);
        self.pr.update(cx, |p, cx| {
            if *fix != Fix::default() {
                p.track.send(url, agent, &pr, &threads, &checks, fix.conflict);
            }
            p.notify_pr(format!("Sent to {name}"), None, cx);
        });
    }

    /// Once GitHub took it, the PR changes as `change` says and a toast says `told`.
    #[expect(clippy::too_many_arguments, reason = "each is one part of what an action on GitHub is")]
    fn run(
        &mut self,
        busy: &'static str,
        item: Item,
        argv: Vec<String>,
        told: String,
        change: impl Fn(&mut Item) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((gh, dir)) = self.gh(&item) else { return };
        let url = item.url;
        if !self.pr.update(cx, |p, cx| p.begin_gh(&url, busy, cx)) {
            return self.pr.update(cx, |p, cx| p.notify_pr("Another pull request is still being updated".into(), None, cx));
        }
        let task = cx.background_executor().spawn(async move { gh.run(&argv, &dir, "") });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            this.update_in(cx, |t, window, cx| {
                t.pr.update(cx, PrSide::end_gh);
                match res {
                    Ok(_) => {
                        t.pr.update(cx, |p, cx| p.notify_pr(told, None, cx));
                        t.acted(&url, change, window, cx);
                    }
                    Err(e) => cx.emit(TriageEvent::Fail(e)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// GitHub took an action on the PR at `url`: its row and page change at once, then its page is read again.
    fn acted(&mut self, url: &str, change: impl Fn(&mut Item), window: &mut Window, cx: &mut Context<Self>) {
        let before = self.list.open.clone();
        self.list.acted(url, now(), change);
        self.relisted();
        if self.open_url() == Some(url) {
            if let (Some(item), Some(d)) = (&self.list.open, self.details.get_mut(url)) {
                let pr = Arc::make_mut(&mut d.pr);
                (pr.state, pr.draft) = (item.state, item.draft);
            }
            self.read_detail(Duration::ZERO, window, cx);
        } else {
            self.details.remove(url);
            self.opened(before, window, cx);
        }
        if self.loading.is_some() {
            // Its searches may have run before the action did.
            cx.emit(TriageEvent::Reload);
        }
    }

    pub(super) fn gh(&self, item: &Item) -> Option<(crate::git_ui::gh_accounts::Gh, String)> {
        self.account(&item.account).map(|a| (a.gh.clone(), a.dir.clone()))
    }

    /// Changes the PR's page at once, dropping a read of it under way, which can't know of the change.
    fn edit(&mut self, url: &str, change: impl FnOnce(&mut Pr)) {
        if self.open_url() == Some(url) {
            self.detail_task = None;
        }
        if let Some(Detail { pr, .. }) = self.details.get_mut(url) {
            change(Arc::make_mut(pr));
        }
    }

    /// Runs `argv` with `input`, then `done` with what came of it, and reads the PR's page again if it is still open.
    fn post(
        &mut self,
        url: String,
        argv: Vec<String>,
        input: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<String, String>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some((gh, dir)) = self.list.item(&url).and_then(|i| self.gh(i)) else {
            return done(self, Err("Its GitHub account isn't signed in anymore.".into()), window, cx);
        };
        let task = cx.background_executor().spawn(async move { gh.run(&argv, &dir, &input) });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            this.update_in(cx, |t, window, cx| {
                done(t, res, window, cx);
                if t.open_url() == Some(&url) {
                    t.read_detail(Duration::ZERO, window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn request_changes(&mut self, url: String, body: String, window: &mut Window, cx: &mut Context<Self>) {
        let me = self.list.item(&url).map(|i| i.account.clone()).unwrap_or_default();
        self.pr.update(cx, |p, cx| p.cancel_comment(window, cx));
        self.post(url.clone(), github::request_changes_argv(&url), body.clone(), window, cx, move |t, res, window, cx| match res {
            Ok(_) => {
                t.pr.update(cx, |p, cx| p.notify_pr("Requested changes".into(), None, cx));
                t.acted(&url, reviewed_by(me), window, cx);
            }
            Err(e) => t.pr.update(cx, |p, cx| p.comment_failed(url, body, true, &e, window, cx)),
        });
    }

    fn comment(&mut self, url: String, body: String, window: &mut Window, cx: &mut Context<Self>) {
        let me = self.list.item(&url).map(|i| i.account.clone()).unwrap_or_default();
        let note = Note { author: me, body: body.clone(), at: now(), ..Note::default() };
        self.edit(&url, |pr| pr.notes.push(note.clone()));
        self.pr.update(cx, |p, cx| p.cancel_comment(window, cx));
        self.post(url.clone(), github::comment_argv(&url), body.clone(), window, cx, move |t, res, window, cx| {
            if let Err(e) = res {
                t.edit(&url, |pr| pr.notes.retain(|n| *n != note));
                t.pr.update(cx, |p, cx| p.comment_failed(url, body, false, &e, window, cx));
            }
        });
    }

    fn reply(&mut self, item: Item, thread: &str, body: &str, window: &mut Window, cx: &mut Context<Self>) {
        let comment = Comment { author: item.account.clone(), body: body.into(), at: now(), ..Comment::default() };
        self.edit(&item.url, |pr| {
            if let Some(t) = pr.thread_mut(thread) {
                t.comments.push(comment.clone());
            }
        });
        self.pr.update(cx, |p, cx| p.cancel_reply(window, cx));
        let (id, said) = (thread.to_string(), body.to_string());
        self.post(item.url.clone(), github::reply_argv(thread, body), String::new(), window, cx, move |t, res, window, cx| {
            if let Err(e) = res {
                t.edit(&item.url, |pr| {
                    if let Some(thread) = pr.thread_mut(&id) {
                        thread.comments.retain(|c| *c != comment);
                    }
                });
                t.pr.update(cx, |p, cx| {
                    if p.replying.is_some() {
                        return;
                    }
                    p.start_reply(id, window, cx);
                    p.reply.update(cx, |s, cx| s.set_value(said, window, cx));
                });
                cx.emit(TriageEvent::Fail(format!("Couldn't post the reply: {e}")));
            }
        });
    }

    fn resolve(&mut self, url: String, thread: String, resolved: bool, undo: bool, window: &mut Window, cx: &mut Context<Self>) {
        let set = |pr: &mut Pr, thread: &str, to: bool| {
            if let Some(t) = pr.thread_mut(thread) {
                t.resolved = to;
            }
        };
        self.edit(&url, |pr| set(pr, &thread, resolved));
        let notice = undo.then(|| {
            let text = if resolved { "Resolved the conversation" } else { "Reopened the conversation" };
            (text.to_string(), Undo { tree: url.clone(), thread: thread.clone(), resolved: !resolved })
        });
        self.pr.update(cx, |p, cx| p.resolved(&thread, notice, cx));
        self.post(url.clone(), github::resolve_argv(&thread, resolved), String::new(), window, cx, move |t, res, _, cx| {
            if let Err(e) = res {
                t.edit(&url, |pr| set(pr, &thread, !resolved));
                cx.emit(TriageEvent::Fail(format!("Couldn't update the conversation: {e}")));
            }
        });
    }
}
