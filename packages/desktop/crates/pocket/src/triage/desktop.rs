use super::logic::{self, Escape, Key};
use super::scope::Machine;
use super::side::{Asker, Session};
use super::{Fix, Side, Triage, TriageEvent};
use crate::desktop::Desktop;
use crate::desktop::chrome::{HAS_LIGHTS, Layout, Screen, bar_toggle_shown};
use crate::status::{self, Status};
use crate::util::now_ms;
use gpui_kit::*;
use std::collections::HashMap;
use theme::provider_name;

impl Desktop {
    pub(crate) fn open_triage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus(cx);
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        }
        self.screen = Screen::PullRequests;
        window.focus(&self.root, cx);
        if self.github.triage.read(cx).stale() {
            self.load_triage(window, cx);
        }
        cx.notify();
    }

    fn load_triage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut machines = vec![Machine { name: channel::this_machine!().to_string(), dir: "/".into(), here: true }];
        for project in self.projects(cx) {
            let Some(host) = hosts::split(&project).0.filter(|_| self.reachable(&project)) else { continue };
            let name = self.host_name(host);
            if machines.iter().all(|m| hosts::split(&m.dir).0 != Some(host)) {
                machines.push(Machine { name, dir: project.clone(), here: false });
            }
        }
        let gh = self.github.accounts.gh(None);
        self.github.triage.update(cx, |t, cx| t.load(machines, gh, window, cx));
    }

    pub(crate) fn triage_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let side = self.triage_side(window, cx);
        self.github.triage.update(cx, |t, cx| t.set(side, cx));
        div().relative().flex_1().min_w_0().min_h_0().flex().bg(theme::CANVAS).child(self.github.triage.clone())
    }

    fn triage_side(&self, window: &Window, cx: &mut Context<Self>) -> Side {
        let (pad, toggle) = self.bar_start(12., cx);
        let repo = self.github.triage.read(cx).list.open.as_ref().map(|i| i.repo.clone());
        let project = repo.and_then(|r| self.project_from(&format!("https://github.com/{r}"), cx));
        let git = &self.store.git;
        let width = f32::from(window.viewport_size().width);
        let lead = self.lead_width(cx);
        Side {
            sessions: self.triage_sessions(cx),
            project_name: project.as_deref().map(|p| self.repo_name(p)).unwrap_or_default(),
            project,
            asks: git.ai.then(|| Asker { name: provider_name(&git.agent), argv: git.filter_argv(&self.store.agents.command(&git.agent)) }),
            observe_only: self.agents.observe_only(),
            window: width,
            page: width - lead,
            pad,
            sidebar_hidden: toggle.is_some() && self.layout == Layout::Focus && bar_toggle_shown(HAS_LIGHTS, lead),
            minute: (now_ms() / 60_000) as u64,
            home: self.store.home().to_path_buf(),
        }
    }

    /// The project cloned from `origin`, where a session can start now.
    fn project_from(&self, origin: &str, cx: &App) -> Option<String> {
        let cloned = |p: &String| self.store.origins.get(p).is_some_and(|o| project::origin::same_origin(o, origin));
        self.projects(cx).into_iter().find(|p| cloned(p) && self.reachable(p))
    }

    /// The session on each PR, the last one active where a worktree has several.
    fn triage_sessions(&self, cx: &App) -> HashMap<String, Session> {
        let terminals = self.terminals.read(cx);
        let mut last: HashMap<String, (i64, Session)> = HashMap::new();
        for a in status::listed(&self.agents.list) {
            let Some(status) = Status::of(a) else { continue };
            let tree = terminals.sessions.get(&a.terminal_id).and_then(|s| self.worktree_of(&s.info.cwd));
            let Some(pr) = tree.and_then(|w| self.prs.get(&w.path)) else { continue };
            if last.get(&pr.url).is_none_or(|(at, _)| *at < a.updated_at) {
                let session = Session { id: a.id.clone(), title: status::title(a), agent: provider_name(&a.provider).into(), status };
                last.insert(pr.url.clone(), (a.updated_at, session));
            }
        }
        last.into_iter().map(|(url, (_, session))| (url, session)).collect()
    }

    pub(crate) fn escape_triage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.github.triage.update(cx, |t, cx| t.escape(window, cx)) {
            Escape::LeaveField => window.focus(&self.root, cx),
            Escape::ClearSearch | Escape::Overview | Escape::BackToList => {}
            Escape::LeavePage => self.screen = Screen::Sessions,
        }
        cx.notify();
    }

    pub(crate) fn triage_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let free = self.overlay.is_none() && !self.menu_open(cx) && self.root.is_focused(window) && !key.modifiers.modified();
        let Some(key) = logic::key(&key.key).filter(|_| free) else { return false };
        self.github.triage.update(cx, |t, cx| t.press(key, window, cx));
        true
    }

    pub(crate) fn on_triage_event(&mut self, _: &Entity<Triage>, ev: &TriageEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            TriageEvent::OpenMenu(menu) => {
                self.close_menus(cx);
                self.github.triage.update(cx, |t, cx| t.show_menu(*menu, cx));
            }
            TriageEvent::CloseMenus => _ = self.close_menus(cx),
            // Off the page nobody reads it; opening the page reads it again.
            TriageEvent::Reload if self.screen == Screen::PullRequests => self.load_triage(window, cx),
            TriageEvent::Reload => return,
            TriageEvent::ToggleSidebar => self.toggle_focus(&crate::actions::ToggleFocus, window, cx),
            TriageEvent::OpenUrl(url) => cx.open_url(url),
            TriageEvent::OpenSession(id) => {
                self.focus_agent(id, window, cx);
            }
            TriageEvent::Send { url, text, fix } => self.send_from_triage(url, text, fix, window, cx),
            TriageEvent::Fail(e) => self.fail(e.clone(), cx),
        }
        cx.notify();
    }

    /// Sends `text` to the session on the PR at `url`, else opens New session on that PR with it written.
    fn send_from_triage(&mut self, url: &str, text: &str, fix: &Fix, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(session) = self.triage_sessions(cx).remove(url) {
            self.outbox.prompt(&session.id, text);
            window.focus(&self.root, cx);
            self.github.triage.update(cx, |t, cx| t.sent(url, &session.id, &session.agent, fix, cx));
            return;
        }
        let origin = url.split("/pull/").next().unwrap_or_default();
        if let Some(project) = self.project_from(origin, cx) {
            self.new_session_on_pr(project, url, text.to_string(), window, cx);
        }
    }

    /// Lets go of fixes whose agent stopped.
    pub(crate) fn settle_triage(&mut self, cx: &mut Context<Self>) {
        let agents = &self.agents;
        let pr = self.github.triage.read(cx).pr.clone();
        pr.update(cx, |p, cx| p.settle(|id| agents.get(id).and_then(Status::of), cx));
    }
}

impl Triage {
    fn press(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        match key {
            Key::Search => {
                self.reading = false;
                self.search.update(cx, |s, cx| s.focus(window, cx));
            }
            Key::Ask if self.askable() => {
                self.reading = true;
                self.ask.update(cx, |s, cx| s.focus(window, cx));
            }
            Key::Open if self.list.open.is_some() => self.reading = true,
            Key::Step(by) => {
                if let Some(ix) = self.list.step(by) {
                    self.open_row(ix, window, cx);
                }
            }
            Key::Ask | Key::Open => {}
        }
        cx.notify();
    }
}
