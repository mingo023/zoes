mod accounts;
mod acts;
mod conditions;
mod desktop;
mod detail;
mod dock;
mod files;
mod listing;
mod logic;
mod options;
mod page;
mod row;
mod scope;
mod side;

use crate::git_ui::gh_accounts::Gh;
use crate::git_ui::pull_request::{Branch, Page, PrEvent, PrFrame, PrSide, PrView};
use crate::util::{now_ms, run_login};
use files::Files;
use git::github::{self, Pr};
use git::triage::{Item, View, parse_terms};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use listing::Listing;
use logic::Escape;
pub(crate) use options::Kind;
use scope::{Absent, Account, Loaded, Machine};
use side::Side;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(5 * 60);
/// A list read longer ago than this is read again when the page opens.
const STALE: Duration = Duration::from_secs(60);
/// How long the open PR stays put before its page is read, so stepping through the list reads only where it stops.
const SETTLE: Duration = Duration::from_millis(180);
const OVERDRAW: f32 = 400.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Menu {
    Views,
    Accounts,
    Filter(Option<Kind>),
    /// The filter at this place among the list's.
    Chip(usize),
}

/// What a prompt hands over, to show it as being fixed.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Fix {
    pub(crate) checks: Vec<String>,
    pub(crate) threads: Vec<String>,
    pub(crate) conflict: bool,
}

pub(crate) enum TriageEvent {
    OpenMenu(Menu),
    CloseMenus,
    Reload,
    ToggleSidebar,
    OpenUrl(String),
    OpenSession(String),
    /// Sends `text` to the session on the PR, or starts one with it.
    Send {
        url: String,
        text: String,
        fix: Fix,
    },
    Fail(String),
}

impl EventEmitter<TriageEvent> for Triage {}

struct Detail {
    pr: Arc<Pr>,
    /// Read from its own page, not only from the list.
    read: bool,
    failed: bool,
}

pub(crate) struct Triage {
    list: Listing,
    rows: ListState,
    accounts: Vec<Account>,
    absent: Vec<Absent>,
    /// The accounts the last reload couldn't read, and why.
    failures: HashMap<String, String>,
    loading: Option<Task<()>>,
    loaded: Option<Instant>,
    next: Option<Task<()>>,
    details: HashMap<String, Detail>,
    detail_task: Option<Task<()>>,
    pub(crate) pr: Entity<PrSide>,
    /// The Files tab is the one shown, over the two the PR's side draws.
    on_files: bool,
    files: Files,
    /// The PR covers the list, where there is room for one of them.
    reading: bool,
    menu: Option<Menu>,
    search: Entity<InputState>,
    /// The agent is turning what the search holds into filters.
    asking: Option<Task<()>>,
    ask: Entity<TextareaState>,
    /// What the ask box held for the PRs left since.
    drafts: HashMap<String, String>,
    side: Side,
    _subs: [Subscription; 3],
}

impl Triage {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search pull requests"));
        let ask = cx.new(|cx| TextareaState::new(window, cx).placeholder("Ask about this pull request").auto_grow(1, 6).submit_on_enter(true));
        let pr = cx.new(|cx| PrSide::new(window, cx));
        let subs = [
            cx.subscribe_in(&search, window, |this, s, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    let query = s.read(cx).value().to_string();
                    if this.list.query != query {
                        this.list.query = query;
                        this.narrowed(window, cx);
                    }
                }
                InputEvent::PressEnter { .. } => this.ask_filters(window, cx),
                _ => cx.notify(),
            }),
            cx.subscribe_in(&ask, window, |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { shift: false, .. } => this.send_ask(window, cx),
                _ => cx.notify(),
            }),
            cx.subscribe_in(&pr, window, Self::on_pr_event),
        ];
        Self {
            list: Listing::new(),
            rows: ListState::new(0, ListAlignment::Top, px(OVERDRAW)),
            accounts: Vec::new(),
            absent: Vec::new(),
            failures: HashMap::new(),
            loading: None,
            loaded: None,
            next: None,
            details: HashMap::new(),
            detail_task: None,
            pr,
            on_files: false,
            files: Files::default(),
            reading: false,
            menu: None,
            search,
            asking: None,
            ask,
            drafts: HashMap::new(),
            side: Side::default(),
            _subs: subs,
        }
    }

    pub(crate) fn menu_open(&self, cx: &App) -> bool {
        self.menu.is_some() || self.pr.read(cx).menu_open()
    }

    pub(crate) fn shut_menus(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
        self.pr.update(cx, |p, cx| p.shut_menus(cx));
    }

    fn show_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.menu = Some(menu);
        cx.notify();
    }

    fn stale(&self) -> bool {
        self.loading.is_none() && self.loaded.is_none_or(|at| at.elapsed() > STALE)
    }

    fn set(&mut self, side: Side, cx: &mut Context<Self>) {
        let sessions = side.sessions.keys().cloned().collect();
        self.side = side;
        if self.list.set_sessions(sessions, now()) {
            self.relisted();
        }
        let frame = self.frame();
        self.pr.update(cx, |p, cx| p.set(frame, cx));
    }

    fn open_url(&self) -> Option<&str> {
        self.list.open.as_ref().map(|i| i.url.as_str())
    }

    fn frame(&self) -> PrFrame {
        let Some((item, detail)) = self.list.open.as_ref().and_then(|i| Some((i, self.details.get(&i.url)?))) else { return PrFrame::default() };
        let session = self.side.sessions.get(&item.url);
        PrFrame {
            tree: Some(item.url.clone()),
            branch: Some(Branch { name: item.branch.clone(), base: Some(item.base.clone()), ahead: 0 }),
            pr: Some(detail.pr.clone()),
            observe_only: self.side.observe_only || (session.is_none() && self.side.project.is_none()),
            me: item.account.clone(),
            minute: self.side.minute,
            page: Some(Page {
                repo: item.repo.clone(),
                account: item.account.clone(),
                machines: self.account(&item.account).map(|a| a.machines.join(", ")).unwrap_or_default(),
                asked: item.asked,
                mine: item.mine(),
                loading: !detail.read && !detail.failed,
                failed: detail.failed,
                standing: logic::standing(item),
                session: session.map(|s| s.title.clone()),
            }),
            ..PrFrame::default()
        }
    }

    fn account(&self, login: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.login == login)
    }

    fn load(&mut self, machines: Vec<Machine>, gh: Gh, window: &mut Window, cx: &mut Context<Self>) {
        let task = cx.background_executor().spawn(async move { scope::load(machines, &gh) });
        self.loading = Some(cx.spawn_in(window, async move |this, cx| {
            let loaded = task.await;
            this.update_in(cx, |t, window, cx| t.take(loaded, window, cx)).ok();
        }));
        cx.notify();
    }

    fn take(&mut self, loaded: Loaded, window: &mut Window, cx: &mut Context<Self>) {
        let Loaded { accounts, absent, found } = loaded;
        (self.accounts, self.absent, self.loading, self.loaded) = (accounts, absent, None, Some(Instant::now()));
        self.failures = found.iter().filter_map(|(login, f)| Some((login.clone(), f.as_ref().err()?.clone()))).collect();
        let before = self.list.open.clone();
        self.list.take(found.into_iter().map(|(login, f)| (login, f.ok())).collect(), now());
        self.relisted();
        self.opened(before, window, cx);
        // A check re-run with the same result changes nothing in the list, only the PR's page.
        self.read_detail(Duration::ZERO, window, cx);
        self.next = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(EVERY).await;
            this.update(cx, |_, cx| cx.emit(TriageEvent::Reload)).ok();
        }));
        cx.notify();
    }

    /// Lays the rows out again where they were scrolled to.
    fn relisted(&mut self) {
        let offset = self.rows.logical_scroll_top();
        self.rows.reset(self.list.rows.len());
        self.rows.scroll_to(offset);
    }

    /// The user changed what narrows the list, which starts from its top again.
    fn narrowed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = None;
        let before = self.list.open.clone();
        self.list.narrow(now());
        self.rows.reset(self.list.rows.len());
        self.opened(before, window, cx);
        cx.notify();
    }

    fn show_view(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = None;
        let before = self.list.open.clone();
        self.list.show(view, now());
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.rows.reset(self.list.rows.len());
        self.menu = None;
        self.opened(before, window, cx);
        cx.notify();
    }

    fn open_row(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.list.rows.get(ix).cloned() else { return };
        let before = self.list.open.replace(item);
        self.rows.scroll_to_reveal_item(ix);
        self.opened(before, window, cx);
        cx.notify();
    }

    /// Shows the PR now open, unless it is still the one that was.
    fn opened(&mut self, before: Option<Item>, window: &mut Window, cx: &mut Context<Self>) {
        let before = before.map(|i| i.url);
        let open = self.list.open.clone();
        if before.as_deref() == open.as_ref().map(|i| i.url.as_str()) {
            return;
        }
        let draft = open.as_ref().and_then(|i| self.drafts.remove(&i.url)).unwrap_or_default();
        let held = self.ask.read(cx).value().to_string();
        if let Some(left) = before.filter(|_| !held.trim().is_empty()) {
            self.drafts.insert(left, held);
        }
        self.ask.update(cx, |s, cx| s.set_value(draft, window, cx));
        (self.on_files, self.files) = (false, Files::default());
        self.pr.update(cx, |p, cx| {
            p.show_view(PrView::Main, cx);
            p.track.checks_open = false;
            p.main_scroll.set_offset(point(px(0.), px(0.)));
        });
        let Some(item) = open else {
            self.reading = false;
            return;
        };
        self.details.entry(item.url.clone()).or_insert_with(|| Detail { pr: Arc::new(logic::provisional(&item)), read: false, failed: false });
        self.read_detail(SETTLE, window, cx);
    }

    /// Reads the open PR's page `after` a moment. The one before, still being read, is let go.
    fn read_detail(&mut self, after: Duration, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.list.open.clone() else { return };
        let Some(Account { gh, dir, .. }) = self.account(&item.account).cloned() else { return };
        self.detail_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(after).await;
            let (url, repo, number) = (item.url, item.repo, item.number);
            let read = cx.background_executor().spawn({
                let url = url.clone();
                async move {
                    let mut pr = github::view_result(gh.run(&github::view_argv(&url), &dir, "")).ok().flatten()?;
                    pr.threads = github::threads_result(&gh.run(&github::threads_in_argv(&repo, number), &dir, "").ok()?)?;
                    Some(pr)
                }
            });
            let pr = read.await;
            this.update_in(cx, |t, window, cx| t.land_detail(&url, pr, window, cx)).ok();
        }));
    }

    fn land_detail(&mut self, url: &str, pr: Option<Pr>, window: &mut Window, cx: &mut Context<Self>) {
        self.detail_task = None;
        let Some(detail) = self.details.get_mut(url) else { return };
        detail.failed = pr.is_none() && !detail.read;
        if let Some(pr) = pr {
            let pushed = detail.read && detail.pr.head != pr.head;
            self.list.edit(url, now(), |i| i.refresh(&pr));
            self.relisted();
            let (pr, me) = (Arc::new(pr), self.list.open.as_ref().map(|i| i.account.clone()).unwrap_or_default());
            let home = self.side.home.clone();
            self.pr.update(cx, |p, cx| {
                p.fetch_avatars(&pr, &me, home.join("avatars"), cx);
                p.fetch_images(&pr, home.join("pr-images"), cx);
            });
            self.details.insert(url.to_string(), Detail { pr, read: true, failed: false });
            if pushed {
                self.files = Files::default();
                if self.on_files {
                    self.read_files(window, cx);
                }
            }
        }
        cx.notify();
    }

    fn ask_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let question = self.list.query.trim().to_string();
        let Some(asker) = self.side.asks.clone().filter(|_| !question.is_empty() && self.asking.is_none()) else { return };
        let known = |name: &str, values: Vec<String>| format!("{name}: {}", values.join(", "));
        let input = [
            question,
            known("Repositories", self.list.values(|i| vec![i.repo.clone()])),
            known("Labels", self.list.values(|i| i.labels.clone())),
            known("People", self.list.values(|i| vec![i.author.clone()])),
        ]
        .join("\n");
        let task = cx.background_executor().spawn(async move { run_login(&asker.argv.iter().map(String::as_str).collect::<Vec<_>>(), "/", &input) });
        self.asking = Some(cx.spawn_in(window, async move |this, cx| {
            let answer = task.await;
            this.update_in(cx, |t, window, cx| {
                t.asking = None;
                match answer.map(|a| parse_terms(&a)) {
                    Ok(Some(terms)) => {
                        t.list.terms = terms;
                        t.list.query.clear();
                        t.search.update(cx, |s, cx| s.set_value("", window, cx));
                        t.narrowed(window, cx);
                    }
                    Ok(None) => cx.emit(TriageEvent::Fail("No filter fits that question. Try naming a repository, a person or a state.".into())),
                    Err(e) => cx.emit(TriageEvent::Fail(format!("Couldn't turn that into filters: {e}"))),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.list.query.clear();
        self.narrowed(window, cx);
    }

    fn show_tab(&mut self, tab: detail::Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.on_files = tab == detail::Tab::Files;
        match tab {
            detail::Tab::Overview => self.pr.update(cx, |p, cx| p.show_view(PrView::Main, cx)),
            detail::Tab::Conversation => self.pr.update(cx, |p, cx| p.show_view(PrView::Conversation, cx)),
            detail::Tab::Files => self.read_files(window, cx),
        }
        cx.notify();
    }

    fn tab(&self, cx: &App) -> detail::Tab {
        match self.pr.read(cx).track.view {
            _ if self.on_files => detail::Tab::Files,
            PrView::Main => detail::Tab::Overview,
            PrView::Conversation => detail::Tab::Conversation,
        }
    }

    /// The PR has the page to itself, so the list is one step back.
    fn covers_list(&self) -> bool {
        self.reading && logic::list_width(self.side.window, self.side.page).is_none()
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Escape {
        let p = self.pr.read(cx);
        let typing = [&self.search].into_iter().any(|s| s.focus_handle(cx).is_focused(window))
            || [&self.ask, &p.comment, &p.reply].into_iter().any(|s| s.focus_handle(cx).is_focused(window));
        let searching = self.search.focus_handle(cx).is_focused(window) && !self.list.query.is_empty();
        let esc = logic::escape(searching, typing, self.tab(cx) == detail::Tab::Overview, self.covers_list());
        match esc {
            Escape::ClearSearch => self.clear_search(window, cx),
            Escape::Overview => self.show_tab(detail::Tab::Overview, window, cx),
            Escape::BackToList => self.reading = false,
            Escape::LeaveField | Escape::LeavePage => {}
        }
        cx.notify();
        esc
    }

    fn on_pr_event(&mut self, _: &Entity<PrSide>, ev: &PrEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.act_on(ev, window, cx);
    }
}

fn now() -> u64 {
    now_ms() as u64
}
