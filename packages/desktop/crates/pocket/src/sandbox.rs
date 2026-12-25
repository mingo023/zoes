//! Sandboxes on this Mac's pocketd: the account they are made on, and the cloud machine each session started in one gets.
//! A sandbox is somewhere to run one session, never a Space.

mod page;
pub(crate) mod tray;

use crate::desktop::Desktop;
use crate::desktop::chrome::Confirm;
use crate::settings::Section;
use agents::hosts::Link;
use agents::sandbox::{Account, Login, Reply, Sandbox, State as Stage, Work};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use serde_json::Value;
use std::collections::HashMap;

/// The account verb waiting on its answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ask {
    Status,
    Connect,
    Disconnect,
    /// Under way until the browser's sign-in ends.
    SignIn(Login),
    Size,
}

/// Where a sign-in went on in the browser, and the code to type there when it has one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Page {
    pub url: String,
    pub code: Option<String>,
}

/// What a reply asks of the app beyond the state.
#[derive(Debug, PartialEq)]
pub(crate) enum Then {
    Nothing,
    Connected,
    Open(String),
    Fail(String),
    /// The start waited for this sign-in.
    Retry(String),
    /// This sandbox is kept past its time for the work on it.
    Kept(String),
}

/// What pocketd last said of the account and the sandboxes, and what is asked of it; plain data, so it can be tested.
#[derive(Default)]
pub(crate) struct State {
    /// None until pocketd answers.
    pub account: Option<Account>,
    pub asked: Option<(String, Ask)>,
    pub error: Option<String>,
    pub page: Option<Page>,
    pub list: Vec<Sandbox>,
    /// The specs of starts pocketd hasn't taken, by sandbox, with the message that asked.
    starts: HashMap<String, (String, Value)>,
    /// The sandbox each agent sign-in under way is for, by its host, with the message that asked.
    logins: HashMap<String, (String, String)>,
    /// The deletes pocketd hasn't done yet, by sandbox, with the message that asked.
    deletes: HashMap<String, String>,
}

impl State {
    pub fn ask(&mut self, message: String, ask: Ask) {
        self.asked = Some((message, ask));
        (self.error, self.page) = (None, None);
    }

    pub fn busy(&self) -> Option<Ask> {
        self.asked.as_ref().map(|(_, a)| *a)
    }

    pub fn cancel_sign_in(&mut self) {
        if matches!(self.busy(), Some(Ask::SignIn(_))) {
            (self.asked, self.page) = (None, None);
        }
    }

    pub fn get(&self, request: &str) -> Option<&Sandbox> {
        self.list.iter().find(|s| s.request == request)
    }

    pub fn on_host(&self, host: &str) -> Option<&Sandbox> {
        self.list.iter().find(|s| s.host.as_deref() == Some(host))
    }

    /// Shows `sandbox` as starting before pocketd says so; `message` asked for it with `spec`.
    pub fn started(&mut self, sandbox: Sandbox, message: String, spec: Value) {
        self.starts.insert(sandbox.request.clone(), (message, spec));
        self.put(sandbox);
    }

    /// The spec to ask with again, for a start pocketd refused and so has no record of.
    pub fn refused(&self, request: &str) -> Option<&Value> {
        self.starts.get(request).map(|(_, spec)| spec)
    }

    /// Drops a start pocketd refused; true when it was one.
    pub fn drop_refused(&mut self, request: &str) -> bool {
        let refused = self.starts.remove(request).is_some();
        if refused {
            self.list.retain(|s| s.request != request);
        }
        refused
    }

    /// Forgets what was seen on `request` that isn't pushed, for a look now under way to say.
    pub fn looking(&mut self, request: &str) {
        if let Some(s) = self.list.iter_mut().find(|s| s.request == request) {
            s.work = None;
        }
    }

    /// Lets go of what a pocketd that restarted may never answer.
    pub fn reconnected(&mut self) {
        self.logins.clear();
        self.deletes.clear();
    }

    pub fn deleting(&mut self, request: String, message: String) {
        self.deletes.insert(request, message);
    }

    pub fn is_deleting(&self, request: &str) -> bool {
        self.deletes.contains_key(request)
    }

    pub fn signing_in(&mut self, host: String, request: String, message: String) {
        self.logins.insert(host, (request, message));
    }

    /// Whether `sandbox` waits for a sign-in in the browser.
    pub fn waits(&self, sandbox: &Sandbox) -> bool {
        sandbox.host.as_ref().is_some_and(|h| self.logins.contains_key(h))
    }

    fn put(&mut self, sandbox: Sandbox) {
        match self.list.iter_mut().find(|s| s.request == sandbox.request) {
            Some(s) => *s = sandbox,
            None => self.list.push(sandbox),
        }
    }

    /// Whether `next` says a sandbox known before was just kept past its time.
    fn just_kept(&self, next: &Sandbox) -> bool {
        next.kept && self.get(&next.request).is_some_and(|s| !s.kept)
    }

    fn answered(&mut self, message: &str) -> Option<Ask> {
        let (_, ask) = self.asked.take_if(|(m, _)| m == message)?;
        self.page = None;
        Some(ask)
    }

    pub fn apply(&mut self, reply: Reply) -> Then {
        match reply {
            Reply::Account { request, account } => {
                self.account = Some(account);
                if self.answered(&request) == Some(Ask::Connect) { Then::Connected } else { Then::Nothing }
            }
            Reply::SignIn { request, url, code, .. } => {
                if !self.asked.as_ref().is_some_and(|(m, _)| *m == request) {
                    return Then::Nothing;
                }
                self.page = Some(Page { url: url.clone(), code });
                Then::Open(url)
            }
            Reply::List(mut list) => {
                let kept = list.iter().find(|s| self.just_kept(s)).map(|s| s.request.clone());
                self.starts.retain(|request, _| !list.iter().any(|s| s.request == *request));
                list.extend(self.list.drain(..).filter(|s| self.starts.contains_key(&s.request)));
                self.list = list;
                self.deletes.retain(|request, _| self.list.iter().any(|s| s.request == *request));
                kept.map_or(Then::Nothing, Then::Kept)
            }
            Reply::Update { sandbox, .. } => {
                self.starts.remove(&sandbox.request);
                let kept = self.just_kept(&sandbox).then(|| sandbox.request.clone());
                self.put(*sandbox);
                kept.map_or(Then::Nothing, Then::Kept)
            }
            Reply::AgentLogin { host, url } if self.logins.contains_key(&host) => Then::Open(url),
            Reply::AgentLogin { .. } => Then::Nothing,
            Reply::AgentLoginDone { host, ok, message } => match self.logins.remove(&host) {
                Some((request, _)) if ok => Then::Retry(request),
                Some(_) => message.map_or(Then::Nothing, Then::Fail),
                None => Then::Nothing,
            },
            Reply::Done(_) => Then::Nothing,
            Reply::Failed { request: failed, message } => {
                if self.answered(&failed).is_some() {
                    self.error = Some(message);
                    return Then::Nothing;
                }
                self.deletes.retain(|_, asked| *asked != failed);
                self.logins.retain(|_, (_, asked)| *asked != failed);
                let start = self.starts.iter().find(|(_, (asked, _))| *asked == failed).map(|(request, _)| request.clone());
                match start.and_then(|request| self.list.iter_mut().find(|s| s.request == request)) {
                    Some(s) => {
                        (s.state, s.reason) = (Stage::Failed, Some(message));
                        Then::Nothing
                    }
                    None => Then::Fail(message),
                }
            }
        }
    }
}

/// Why a sandbox can't take the session the page is about to start.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Blocker {
    /// pocketd hasn't said how the account stands yet.
    Checking,
    Connect,
    SignIn(Vec<Login>),
    /// It has no login of this agent's to use.
    Agent,
    Project,
    Attachments,
}

pub(crate) fn blocker(account: Option<&Account>, provider: &str, project_here: bool, attachments: bool) -> Option<Blocker> {
    let Some(a) = account else { return Some(Blocker::Checking) };
    let missing: Vec<Login> = [(Login::Claude, a.claude || provider != "claude"), (Login::Github, a.github)]
        .into_iter()
        .filter_map(|(login, signed_in)| (!signed_in).then_some(login))
        .collect();
    match () {
        _ if !a.connected => Some(Blocker::Connect),
        _ if !["claude", "codex"].contains(&provider) => Some(Blocker::Agent),
        _ if !missing.is_empty() => Some(Blocker::SignIn(missing)),
        _ if !project_here => Some(Blocker::Project),
        _ => attachments.then_some(Blocker::Attachments),
    }
}

pub(crate) fn login_name(login: Login) -> &'static str {
    match login {
        Login::Claude => "Claude Code",
        Login::Github => "GitHub",
    }
}

pub(crate) fn size_label(vcpus: u32, mem_mib: u32) -> String {
    format!("{vcpus} vCPU, {} GB", mem_mib / 1024)
}

/// Dollars an hour, to the tenth of a cent the prices are given in.
pub(crate) fn price(hourly: f64) -> String {
    format!("${hourly:.3}/hour")
}

/// "2 commits and 1 changed file"; none when nothing would be lost.
pub(crate) fn work_line(work: Work) -> Option<String> {
    let count = |n: u32, one: &str, many: &str| (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }));
    let parts: Vec<String> = [count(work.commits, "commit", "commits"), count(work.files, "changed file", "changed files")].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" and "))
}

const TREE: &str = "sandbox:";

/// The sidebar row a sandbox stands at while its session isn't listed.
pub(crate) fn tree(request: &str) -> String {
    format!("{TREE}{request}")
}

pub(crate) fn is_tree(tree: &str) -> bool {
    tree.starts_with(TREE)
}

/// What a sandbox's row is called: its branch, else what it was asked.
fn row_name(s: &Sandbox) -> String {
    let asked = || s.prompt.as_deref().and_then(|p| p.lines().find(|l| !l.trim().is_empty())).map(|l| l.trim().to_string());
    s.branch.clone().or_else(asked).unwrap_or_else(|| "New sandbox".into())
}

/// What a press on a sandbox's tray, chip or page asks for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    Wake(String),
    Sleep(String),
    Retry(String),
    SignIn(String),
    Delete(String),
    /// Forgets a sandbox that is gone.
    Dismiss(String),
    /// Starts New session on the deleted sandbox's branch.
    Again(String),
    Push(String),
}

const PUSH: &str = "Commit your work and push the branch, so nothing here is only on this machine.";

pub(crate) struct Sandboxes {
    pub key: Entity<InputState>,
    pub state: State,
    /// The starting sandbox's steps are unfolded.
    pub steps_open: bool,
}

impl Sandboxes {
    pub fn new(window: &mut Window, cx: &mut Context<Desktop>) -> (Self, Vec<Subscription>) {
        let key = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder("ibk_\u{2026}"));
        let subs = vec![cx.subscribe_in(&key, window, |this, _, ev: &InputEvent, _, cx| match ev {
            InputEvent::PressEnter { .. } => this.connect_sandboxes(cx),
            InputEvent::Change if this.fleet.sandboxes.state.error.take().is_some() => cx.notify(),
            _ => {}
        })];
        (Self { key, state: State::default(), steps_open: false }, subs)
    }
}

impl Desktop {
    pub(crate) fn sandbox_status(&mut self) {
        if self.agents.sandboxes_offered() {
            let message = self.outbox.local.sandbox_status();
            self.fleet.sandboxes.state.ask(message, Ask::Status);
        }
    }

    pub(crate) fn connect_sandboxes(&mut self, cx: &mut Context<Self>) {
        let key = self.fleet.sandboxes.key.read(cx).value().trim().to_string();
        if !key.is_empty() && self.fleet.sandboxes.state.busy().is_none() {
            let message = self.outbox.local.sandbox_connect(&key);
            self.fleet.sandboxes.state.ask(message, Ask::Connect);
        }
        cx.notify();
    }

    pub(crate) fn on_sandbox_settings(&mut self, act: &crate::settings::SandboxAct, window: &mut Window, cx: &mut Context<Self>) {
        use crate::settings::SandboxAct;
        let out = &self.outbox.local;
        let asked = match act {
            SandboxAct::Connect => return self.connect_sandboxes(cx),
            SandboxAct::ClearKey => {
                self.fleet.sandboxes.state.error = None;
                self.fleet.sandboxes.key.update(cx, |k, cx| k.set_value("", window, cx));
                return cx.notify();
            }
            SandboxAct::CancelSignIn => {
                out.sandbox_signin_cancel();
                self.fleet.sandboxes.state.cancel_sign_in();
                return cx.notify();
            }
            SandboxAct::OpenAgain => {
                if let Some(page) = self.fleet.sandboxes.state.page.clone() {
                    self.open_link(&page.url, cx);
                }
                return;
            }
            SandboxAct::Disconnect => (out.sandbox_disconnect(), Ask::Disconnect),
            SandboxAct::SignIn(login) => (out.sandbox_signin(*login), Ask::SignIn(*login)),
            SandboxAct::Size { vcpus, mem_mib } => (out.sandbox_size(*vcpus, *mem_mib), Ask::Size),
        };
        self.fleet.sandboxes.state.ask(asked.0, asked.1);
        cx.notify();
    }

    pub(crate) fn on_sandbox(&mut self, reply: Reply, window: &mut Window, cx: &mut Context<Self>) {
        match self.fleet.sandboxes.state.apply(reply) {
            Then::Connected => self.fleet.sandboxes.key.update(cx, |k, cx| k.set_value("", window, cx)),
            Then::Open(url) => self.open_link(&url, cx),
            Then::Fail(message) => self.fail(message, cx),
            Then::Retry(request) => self.retry_sandbox(&request),
            Then::Kept(request) => self.tell_kept(&request, cx),
            Then::Nothing => {}
        }
        if self.worktree.as_deref().and_then(|t| t.strip_prefix(TREE)).is_some_and(|r| self.fleet.sandboxes.state.get(r).is_none()) {
            self.worktree = None;
        }
        cx.notify();
    }

    fn tell_kept(&mut self, request: &str, cx: &mut Context<Self>) {
        let Some(s) = self.fleet.sandboxes.state.get(request).filter(|_| self.store.notifications.banners && !self.capturing) else { return };
        let work = s.work.and_then(work_line).unwrap_or_else(|| "Work".into());
        cx.show_system_notification(SystemNotification {
            tag: format!("{TREE}{request}").into(),
            title: format!("{} \u{b7} sandbox kept", self.repo_name(&s.project)).into(),
            body: i18n::tf("{} not pushed after 12 hours idle", &[&work]).into(),
            actions: Vec::new(),
        });
    }

    /// Starts `spec` in a new sandbox and shows its progress.
    pub(crate) fn start_sandbox(&mut self, spec: Value, cx: &mut Context<Self>) {
        let text = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let size = self.fleet.sandboxes.state.account.as_ref().and_then(Account::size).copied().unwrap_or_default();
        let project = text(&spec["project"]).unwrap_or_default();
        let sandbox = Sandbox {
            request: agents::request_id(),
            project: project.clone(),
            provider: text(&spec["provider"]).unwrap_or_default(),
            prompt: text(&spec["prompt"]),
            branch: text(&spec["checkout"]["new"]["branch"]),
            vcpus: size.vcpus,
            mem_mib: size.mem_mib,
            hourly: size.hourly,
            ..Sandbox::default()
        };
        let tree = tree(&sandbox.request);
        self.track_session(crate::privacy::agent_of(&spec), cx);
        self.send_sandbox(sandbox, spec);
        self.select_tree(project, Some(tree), cx);
    }

    fn send_sandbox(&mut self, sandbox: Sandbox, spec: Value) {
        let archives = hosts::dist_dir().map(|d| d.display().to_string());
        let message = self.outbox.local.sandbox_start(&sandbox.request, spec.clone(), archives.as_deref());
        self.fleet.sandboxes.state.started(sandbox, message, spec);
    }

    fn retry_sandbox(&mut self, request: &str) {
        let state = &self.fleet.sandboxes.state;
        match (state.get(request).cloned(), state.refused(request).cloned()) {
            (Some(s), Some(spec)) => self.send_sandbox(Sandbox { state: Stage::Starting, reason: None, ..s }, spec),
            _ => _ = self.outbox.local.sandbox_retry(request),
        }
    }

    pub(crate) fn on_sandbox_act(&mut self, act: &Act, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            Act::Wake(host) => self.wake_host(host),
            Act::Sleep(host) => _ = self.outbox.local.host_sleep(host),
            Act::Retry(request) => self.retry_sandbox(request),
            Act::SignIn(request) => {
                let Some((host, provider)) = self.fleet.sandboxes.state.get(request).and_then(|s| Some((s.host.clone()?, s.provider.clone()))) else { return };
                let message = self.outbox.local.host_agent_login(&host, &provider);
                self.fleet.sandboxes.state.signing_in(host, request.clone(), message);
            }
            Act::Delete(request) => self.ask_delete_sandbox(request, cx),
            Act::Dismiss(request) => self.delete_sandbox(request),
            Act::Again(request) => self.start_again(request, window, cx),
            Act::Push(agent) => {
                self.wake_for(agent);
                self.chat_command(agent, chat::Command::Send(PUSH.into()), cx);
            }
        }
        cx.notify();
    }

    /// Asks before deleting, and has pocketd look at what the sandbox holds that is on no remote meanwhile.
    pub(crate) fn ask_delete_sandbox(&mut self, request: &str, cx: &mut Context<Self>) {
        if self.fleet.sandboxes.state.get(request).is_some_and(|s| s.state == Stage::Started) {
            self.outbox.local.sandbox_check(request);
            self.fleet.sandboxes.state.looking(request);
        }
        self.ask(Confirm::DeleteSandbox(request.to_string()), cx);
        cx.notify();
    }

    pub(crate) fn delete_sandbox(&mut self, request: &str) {
        if self.fleet.sandboxes.state.drop_refused(request) {
            self.worktree.take_if(|t| *t == tree(request));
            return;
        }
        let message = self.outbox.local.sandbox_delete(request);
        self.fleet.sandboxes.state.deleting(request.to_string(), message);
    }

    fn start_again(&mut self, request: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.fleet.sandboxes.state.get(request).cloned() else { return };
        self.new_session(None, true, window, cx);
        self.pick_repo_in(s.project, true, window, cx);
        self.new_form.update(cx, |f, cx| f.in_sandbox_on(s.branch, cx));
    }

    pub(crate) fn show_sandbox_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(&crate::actions::OpenSettings, window, cx);
        self.show_section(Section::Sandboxes, cx);
    }

    /// The request of the sandbox session `agent` runs in.
    pub(crate) fn sandbox_of(&self, agent: &str) -> Option<&Sandbox> {
        self.fleet.sandboxes.state.on_host(hosts::session::untag(agent).0?)
    }

    pub(crate) fn is_sandbox(&self, host: &str) -> bool {
        self.fleet.hosts.list.iter().any(|h| h.id == host && h.sandbox.is_some())
    }

    pub(crate) fn wake_host(&mut self, id: &str) {
        self.outbox.local.host_wake(id);
    }

    /// Wakes `host` if it is a paused sandbox, as opening it or sending to it is using it.
    pub(crate) fn wake_if_asleep(&mut self, host: &str) {
        if self.fleet.hosts.links.get(host) == Some(&Link::Asleep) {
            self.wake_host(host);
        }
    }

    pub(crate) fn wake_for(&mut self, agent: &str) {
        if let Some(host) = hosts::session::untag(agent).0 {
            self.wake_if_asleep(host);
        }
    }

    /// The line a session's card says of the sandbox it runs in, with a moon while that is paused.
    pub(crate) fn sandbox_notice(&self, agent: &str) -> Option<ui::Notice> {
        let host = hosts::session::untag(agent).0.filter(|h| self.is_sandbox(h))?;
        let asleep = self.fleet.hosts.links.get(host) == Some(&Link::Asleep);
        let (icon, text) = if asleep { ("moon", "Sandbox paused") } else { ("package", "Sandbox") };
        Some(ui::Notice { icon: Some(icon), text: i18n::t(text).into(), warn: false })
    }

    /// Whether the session of `s` is on screen's lists, so its own row stands for it.
    fn sandbox_listed(&self, s: &Sandbox, cx: &App) -> bool {
        let terminal = s.agent.as_deref().and_then(|a| self.agents.get(a)).map(|a| &a.terminal_id);
        s.state == Stage::Started && terminal.is_some_and(|t| self.terminals.read(cx).sessions.get(t).is_some())
    }

    /// Whether the sidebar has the worktree its session runs in. Until then the session stands in the main checkout, and
    /// would leave that empty once the worktree is listed.
    fn sandbox_placed(&self, s: &Sandbox, cx: &App) -> bool {
        let cwd = s.agent.as_deref().and_then(|a| self.cwd_of(a, cx));
        self.sandbox_listed(s, cx) && cwd.and_then(|c| self.worktree_of(&c)).is_some_and(|w| !w.main)
    }

    /// Each sandbox's checkout with the project it was copied from.
    pub(crate) fn sandbox_copies(&self) -> Vec<(String, String)> {
        let of = |key: &String| Some((key.clone(), self.fleet.sandboxes.state.on_host(hosts::split(key).0?)?.project.clone()));
        self.store.projects.iter().filter_map(of).collect()
    }

    /// The rows of `project`'s sandboxes whose sessions aren't listed: starting, failed or deleted ones.
    pub(crate) fn sandbox_trees(&self, project: &str, cx: &App) -> Vec<git::Worktree> {
        let rows = self.fleet.sandboxes.state.list.iter().filter(|s| s.project == project && !self.sandbox_listed(s, cx));
        rows.map(|s| git::Worktree { path: tree(&s.request), branch: row_name(s), main: false, made: true, created: None }).collect()
    }

    pub(crate) fn sandbox_at(&self, tree: &str) -> Option<&Sandbox> {
        self.fleet.sandboxes.state.get(tree.strip_prefix(TREE)?)
    }

    /// The sandbox whose worktree or whose start `tree` is.
    pub(crate) fn sandbox_on(&self, tree: &str) -> Option<&Sandbox> {
        self.sandbox_at(tree).or_else(|| self.fleet.sandboxes.state.on_host(hosts::split(tree).0?))
    }

    /// `terminals`' setups and the creates and sandboxes under way, each by the worktree whose row shows it.
    pub(crate) fn setups_shown(&self, cx: &App) -> HashMap<String, String> {
        let starting = self.fleet.sandboxes.state.list.iter().filter(|s| s.state == Stage::Starting).map(|s| (s.request.clone(), tree(&s.request)));
        self.creates.read(cx).setups(&self.terminals.read(cx).setups).into_iter().chain(starting).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Ask, Blocker, Stage, State, Then, blocker, row_name, work_line};
    use agents::sandbox::{Account, Login, Reply, Sandbox, Work};
    use serde_json::json;

    fn connected() -> Account {
        Account { connected: true, claude: true, github: true, ..Account::default() }
    }

    fn sandbox(request: &str) -> Sandbox {
        Sandbox { request: request.into(), ..Sandbox::default() }
    }

    fn update(sandbox: Sandbox) -> Reply {
        Reply::Update { request: String::new(), sandbox: Box::new(sandbox) }
    }

    #[test]
    fn a_connect_ends_with_the_account_it_was_asked_for() {
        let mut s = State::default();
        s.ask("sandbox-1".into(), Ask::Connect);
        assert_eq!(s.apply(Reply::Account { request: String::new(), account: Account::default() }), Then::Nothing);
        assert_eq!(s.busy(), Some(Ask::Connect));
        assert_eq!(s.apply(Reply::Account { request: "sandbox-1".into(), account: connected() }), Then::Connected);
        assert_eq!((s.busy(), s.account), (None, Some(connected())));
    }

    #[test]
    fn a_refused_key_says_why_until_the_next_ask() {
        let mut s = State::default();
        s.ask("sandbox-1".into(), Ask::Connect);
        assert_eq!(s.apply(Reply::Failed { request: "sandbox-1".into(), message: "Instabox refused the key".into() }), Then::Nothing);
        assert_eq!((s.busy(), s.error.as_deref()), (None, Some("Instabox refused the key")));
        s.ask("sandbox-2".into(), Ask::Connect);
        assert_eq!(s.error, None);
    }

    #[test]
    fn a_sign_in_opens_its_page_and_one_cancelled_meanwhile_opens_nothing() {
        let page = |request: &str| Reply::SignIn {
            request: request.into(),
            login: Login::Github,
            url: "https://github.com/login/device".into(),
            code: Some("AB-12".into()),
        };
        let mut s = State::default();
        s.ask("sandbox-1".into(), Ask::SignIn(Login::Github));
        assert_eq!(s.apply(page("sandbox-1")), Then::Open("https://github.com/login/device".into()));
        assert_eq!(s.page.as_ref().and_then(|p| p.code.as_deref()), Some("AB-12"));
        s.cancel_sign_in();
        assert_eq!((s.busy(), s.page.clone()), (None, None));
        assert_eq!(s.apply(page("sandbox-1")), Then::Nothing);
    }

    #[test]
    fn a_start_pocketd_refuses_stays_on_show_with_its_spec_to_try_again() {
        let mut s = State::default();
        s.started(sandbox("r1"), "sandbox-1".into(), json!({"project": "/p"}));
        s.apply(Reply::Failed { request: "sandbox-1".into(), message: "Instabox is down".into() });
        let shown = s.get("r1").unwrap();
        assert_eq!((shown.state, shown.reason.as_deref()), (Stage::Failed, Some("Instabox is down")));
        assert_eq!(s.refused("r1"), Some(&json!({"project": "/p"})));
        s.apply(Reply::List(Vec::new()));
        assert!(s.get("r1").is_some(), "pocketd never had it, so its list says nothing of it");
    }

    #[test]
    fn a_start_pocketd_took_is_retried_there() {
        let mut s = State::default();
        s.started(sandbox("r1"), "sandbox-1".into(), json!({}));
        s.apply(update(Sandbox { host: Some("h".into()), ..sandbox("r1") }));
        assert_eq!((s.refused("r1"), s.list.len()), (None, 1));
        s.apply(Reply::List(Vec::new()));
        assert!(s.list.is_empty());
    }

    #[test]
    fn a_start_pocketd_took_unheard_is_listed_once() {
        let mut s = State::default();
        s.started(sandbox("r1"), "sandbox-1".into(), json!({}));
        s.apply(Reply::List(vec![sandbox("r1")]));
        assert_eq!((s.list.len(), s.refused("r1")), (1, None));
    }

    #[test]
    fn a_new_look_at_a_sandbox_forgets_the_last_one() {
        let mut s = State::default();
        s.apply(Reply::List(vec![Sandbox { work: Some(Work { files: 0, commits: 0 }), ..sandbox("r1") }]));
        s.looking("r1");
        assert_eq!(s.get("r1").unwrap().work, None);
    }

    #[test]
    fn a_restarted_pocketd_leaves_no_sign_in_or_delete_waiting() {
        let mut s = State::default();
        s.apply(Reply::List(vec![Sandbox { host: Some("h".into()), ..sandbox("r1") }]));
        s.signing_in("h".into(), "r1".into(), "sandbox-1".into());
        s.deleting("r1".into(), "sandbox-2".into());
        s.reconnected();
        assert_eq!((s.waits(s.get("r1").unwrap()), s.is_deleting("r1")), (false, false));
    }

    #[test]
    fn a_delete_shows_until_the_sandbox_is_gone_or_the_delete_fails() {
        let mut s = State::default();
        s.apply(Reply::List(vec![sandbox("r1"), sandbox("r2")]));
        s.deleting("r1".into(), "sandbox-1".into());
        s.deleting("r2".into(), "sandbox-2".into());
        assert_eq!(s.apply(Reply::Failed { request: "sandbox-2".into(), message: "Instabox is down".into() }), Then::Fail("Instabox is down".into()));
        assert_eq!((s.is_deleting("r1"), s.is_deleting("r2")), (true, false));
        s.apply(Reply::List(vec![sandbox("r2")]));
        assert!(!s.is_deleting("r1"));
    }

    #[test]
    fn a_sandbox_is_told_of_once_when_it_becomes_kept() {
        let kept = || Sandbox { kept: true, ..sandbox("r1") };
        let mut s = State::default();
        assert_eq!(s.apply(Reply::List(vec![kept()])), Then::Nothing, "it was kept before this app looked");
        s.apply(update(sandbox("r1")));
        assert_eq!(s.apply(update(kept())), Then::Kept("r1".into()));
        assert_eq!(s.apply(update(kept())), Then::Nothing);
    }

    #[test]
    fn signing_in_on_the_sandbox_goes_on_with_its_start() {
        let mut s = State::default();
        let done = |ok| Reply::AgentLoginDone { host: "h".into(), ok, message: Some("It timed out".into()) };
        assert_eq!(s.apply(done(true)), Then::Nothing, "another window's");
        s.signing_in("h".into(), "r1".into(), "sandbox-1".into());
        assert_eq!(s.apply(Reply::AgentLogin { host: "h".into(), url: "https://auth".into() }), Then::Open("https://auth".into()));
        assert_eq!(s.apply(done(true)), Then::Retry("r1".into()));
        s.signing_in("h".into(), "r1".into(), "sandbox-1".into());
        assert_eq!(s.apply(done(false)), Then::Fail("It timed out".into()));
        s.apply(update(Sandbox { host: Some("h".into()), ..sandbox("r1") }));
        s.signing_in("h".into(), "r1".into(), "sandbox-2".into());
        assert!(s.waits(s.get("r1").unwrap()));
        assert_eq!(
            s.apply(Reply::Failed { request: "sandbox-2".into(), message: "Codex isn\u{2019}t there".into() }),
            Then::Fail("Codex isn\u{2019}t there".into())
        );
        assert!(!s.waits(s.get("r1").unwrap()), "one that never began is over");
    }

    #[test]
    fn a_session_needs_the_account_then_its_own_agents_login_and_githubs() {
        let on = |a: &Account, provider: &str| blocker(Some(a), provider, true, false);
        assert_eq!(blocker(None, "claude", true, false), Some(Blocker::Checking));
        assert_eq!(on(&Account::default(), "claude"), Some(Blocker::Connect));
        let bare = Account { connected: true, ..Account::default() };
        assert_eq!(on(&bare, "claude"), Some(Blocker::SignIn(vec![Login::Claude, Login::Github])));
        assert_eq!(on(&bare, "codex"), Some(Blocker::SignIn(vec![Login::Github])));
        assert_eq!(on(&connected(), "cursor"), Some(Blocker::Agent));
        assert_eq!(on(&connected(), "claude"), None);
    }

    #[test]
    fn a_session_with_no_project_here_or_with_files_attached_cannot_go_to_a_sandbox() {
        assert_eq!(blocker(Some(&connected()), "claude", false, false), Some(Blocker::Project));
        assert_eq!(blocker(Some(&connected()), "claude", true, true), Some(Blocker::Attachments));
    }

    #[test]
    fn unpushed_work_is_counted_in_words() {
        let line = |commits, files| work_line(Work { files, commits });
        assert_eq!(line(2, 1).as_deref(), Some("2 commits and 1 changed file"));
        assert_eq!(line(0, 3).as_deref(), Some("3 changed files"));
        assert_eq!(line(0, 0), None);
    }

    #[test]
    fn a_row_is_named_by_its_branch_else_by_what_was_asked() {
        let asked = Sandbox { prompt: Some("\n  Fix the login\nplease".into()), ..sandbox("r1") };
        assert_eq!(row_name(&asked), "Fix the login");
        assert_eq!(row_name(&Sandbox { branch: Some("fix".into()), ..asked }), "fix");
        assert_eq!(row_name(&sandbox("r1")), "New sandbox");
    }
}
