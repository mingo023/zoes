//! Sandboxes: sessions on cloud machines this Mac's pocketd makes, which they share, as its `sandbox.*` messages carry
//! them.

use crate::Event;
use serde::Deserialize;

pub(crate) const SANDBOX: &str = "sandbox-";

/// The error code of a start that waits for the agent to be signed in on the sandbox itself.
pub const AGENT_LOGIN: &str = "agent_login";

/// The account machines are made on, and what they are signed in to.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Account {
    pub connected: bool,
    /// Pays nothing and may have one machine.
    pub free: bool,
    pub claude: bool,
    pub github: Option<Github>,
    pub sizes: Vec<Size>,
}

impl Account {
    pub fn size(&self) -> Option<&Size> {
        self.sizes.iter().find(|s| s.chosen).or(self.sizes.first())
    }
}

/// Whose GitHub token machines are sent.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Github {
    pub login: String,
    pub name: Option<String>,
    pub avatar: Option<String>,
    /// In milliseconds; None for never.
    pub expires: Option<i64>,
}

/// `hourly` is dollars while it runs; `chosen` is the size new machines get.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Size {
    pub vcpus: u32,
    #[serde(rename = "memMiB")]
    pub mem_mib: u32,
    pub hourly: f64,
    #[serde(default)]
    pub chosen: bool,
}

/// The logins machines are sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Login {
    Claude,
    Github,
}

impl Login {
    pub(crate) fn wire(self) -> &'static str {
        match self {
            Login::Claude => "claude",
            Login::Github => "github",
        }
    }
}

#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Starting,
    /// Its start stopped at `step`; a retry goes on from there.
    Failed,
    Started,
    /// Zoes deleted it, and keeps saying so until told to forget it.
    Deleted,
}

/// What a start does, in order.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Creating,
    SigningIn,
    Copying,
    Launching,
}

/// What a machine or a session's worktree holds that is on no remote.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub files: u32,
    pub commits: u32,
}

/// One session on a machine; `request` is the start that made it, `host` the linked host its machine is.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Sandbox {
    #[serde(rename = "requestId")]
    pub request: String,
    pub state: State,
    pub step: Option<Step>,
    pub reason: Option<String>,
    pub code: Option<String>,
    #[serde(rename = "hostId")]
    pub host: Option<String>,
    /// The machine's name.
    pub machine: Option<String>,
    /// The session on it, by the id this Mac's pocketd gives it.
    #[serde(rename = "agentId")]
    pub agent: Option<String>,
    pub project: String,
    /// The project's copy on the machine.
    pub folder: Option<String>,
    /// Where the session works on the machine.
    pub worktree: Option<String>,
    pub branch: Option<String>,
    pub provider: String,
    pub prompt: Option<String>,
    pub vcpus: u32,
    #[serde(rename = "memMiB")]
    pub mem_mib: u32,
    pub hourly: f64,
    /// What closing it would lose; None while nobody knows.
    pub work: Option<Work>,
    /// Its machine was idle for long enough to delete, but for this `work`.
    pub kept: bool,
}

/// A machine sessions share; `seats` is how many agents may work on it at once.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Machine {
    /// None while it is made.
    #[serde(rename = "hostId")]
    pub host: Option<String>,
    pub name: String,
    pub vcpus: u32,
    #[serde(rename = "memMiB")]
    pub mem_mib: u32,
    pub hourly: f64,
    pub seats: u32,
    pub working: u32,
    pub paused: bool,
}

/// What starting a session does with the machine `Next` names.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Join,
    Wake,
    #[default]
    Make,
    /// Nothing: it is the only machine the account may have, and has no room.
    Full,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Next {
    pub action: Action,
    pub name: String,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Machines {
    pub machines: Vec<Machine>,
    pub next: Next,
}

impl Machines {
    pub fn named(&self, name: &str) -> Option<&Machine> {
        self.machines.iter().find(|m| m.name == name)
    }
}

/// What pocketd says of sandboxes. A push carries an empty `request`.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Account {
        request: String,
        account: Account,
    },
    /// The page that gives the code Claude's sign-in waits for.
    ClaudePage {
        request: String,
        url: String,
    },
    Machines(Machines),
    List(Vec<Sandbox>),
    Update {
        request: String,
        sandbox: Box<Sandbox>,
    },
    /// Where to sign an agent in on the sandbox `host` itself.
    AgentLogin {
        host: String,
        url: String,
    },
    AgentLoginDone {
        host: String,
        ok: bool,
        message: Option<String>,
    },
    Done(String),
    Failed {
        request: String,
        message: String,
    },
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Frame {
    id: String,
    message: Option<String>,
    url: String,
    #[serde(rename = "hostId")]
    host: String,
    ok: bool,
    sandbox: Option<Sandbox>,
    sandboxes: Vec<Sandbox>,
}

pub(crate) fn decode(kind: &str, raw: &str) -> Option<Event> {
    if !kind.starts_with("sandbox.") && !matches!(kind, "host.agent_login" | "host.agent_login.done" | "error" | "ack") {
        return None;
    }
    let f: Frame = serde_json::from_str(raw).ok()?;
    Some(Event::Sandbox(match kind {
        "sandbox.account" => Reply::Account { request: f.id, account: serde_json::from_str(raw).ok()? },
        "sandbox.claude" => Reply::ClaudePage { request: f.id, url: f.url },
        "sandbox.machines" => Reply::Machines(serde_json::from_str(raw).ok()?),
        "sandbox.list" => Reply::List(f.sandboxes),
        "sandbox.update" => Reply::Update { request: f.id, sandbox: Box::new(f.sandbox?) },
        "host.agent_login" => Reply::AgentLogin { host: f.host, url: f.url },
        "host.agent_login.done" => Reply::AgentLoginDone { host: f.host, ok: f.ok, message: f.message },
        "ack" if f.id.starts_with(SANDBOX) => Reply::Done(f.id),
        "error" if f.id.starts_with(SANDBOX) => Reply::Failed { request: f.id, message: f.message.unwrap_or_default() },
        _ => return None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Outbox;
    use serde_json::{Value, json};

    macro_rules! golden_text {
        ($name:literal) => {
            include_str!(concat!("../../../../pocketd/internal/proto/testdata/golden/", $name))
        };
    }

    fn reply(raw: &str) -> Reply {
        let kind = serde_json::from_str::<Value>(raw).unwrap()["type"].as_str().unwrap().to_string();
        match decode(&kind, raw) {
            Some(Event::Sandbox(r)) => r,
            _ => panic!("not a sandbox reply: {raw}"),
        }
    }

    #[test]
    fn an_account_says_what_machines_are_signed_in_to_and_the_size_new_ones_get() {
        let Reply::Account { request, account } = reply(golden_text!("server/sandbox_account.json")) else { panic!("no account") };
        assert_eq!((request.as_str(), account.connected), ("b1", true));
        assert_eq!((account.connected, account.free, account.claude), (true, false, true));
        let github = account.github.as_ref().unwrap();
        assert_eq!((github.login.as_str(), github.name.as_deref(), github.expires), ("mingo", Some("Mingo"), Some(1_777_000_000_000)));
        assert_eq!(account.size(), Some(&Size { vcpus: 4, mem_mib: 8192, hourly: 0.034, chosen: true }));
        let gone = reply(golden_text!("server/sandbox_account_disconnected.json"));
        assert_eq!(gone, Reply::Account { request: "b2".into(), account: Account::default() });
    }

    #[test]
    fn claudes_sign_in_says_where_its_code_is() {
        let page = reply(golden_text!("server/sandbox_claude.json"));
        assert_eq!(page, Reply::ClaudePage { request: "s1".into(), url: "https://claude.ai/oauth/authorize?Zk3-_example".into() });
    }

    #[test]
    fn machines_say_how_full_they_are_and_where_the_next_session_goes() {
        let Reply::Machines(m) = reply(golden_text!("server/sandbox_machines.json")) else { panic!("no machines") };
        assert_eq!(m.next, Next { action: Action::Join, name: "zoes-1".into() });
        let up = m.named("zoes-1").unwrap();
        assert_eq!((up.host.as_deref(), up.seats, up.working, up.paused), (Some("zoes-1"), 8, 2, false));
        assert!(m.named("zoes-2").unwrap().paused);
        let Reply::Machines(none) = reply(golden_text!("server/sandbox_machines_empty.json")) else { panic!("no machines") };
        assert_eq!((none.machines.len(), none.next.action), (0, Action::Make));
    }

    #[test]
    fn a_sandbox_is_read_in_every_state_it_can_be_in() {
        let Reply::List(list) = reply(golden_text!("server/sandbox_list.json")) else { panic!("no list") };
        assert_eq!((list[0].state, list[0].step, list[0].branch.as_deref()), (State::Starting, Some(Step::Creating), Some("fix-login")));
        assert_eq!(reply(golden_text!("server/sandbox_list_empty.json")), Reply::List(vec![]));
        let update = |raw: &str| match reply(raw) {
            Reply::Update { sandbox, .. } => *sandbox,
            other => panic!("no update: {other:?}"),
        };
        let failed = update(golden_text!("server/sandbox_update_failed.json"));
        assert_eq!((failed.state, failed.step, failed.code.as_deref()), (State::Failed, Some(Step::Copying), Some(AGENT_LOGIN)));
        assert_eq!(failed.reason.as_deref(), Some("Sign in to Codex on this sandbox"));
        let up = update(golden_text!("server/sandbox_update_started.json"));
        assert_eq!((up.host.as_deref(), up.machine.as_deref(), up.agent.as_deref()), (Some("zoes-1"), Some("zoes-1"), Some("zoes-1/a1")));
        assert_eq!((up.folder.as_deref(), up.worktree.as_deref()), (Some("/home/me/code/zoes"), Some("/home/me/.zoes/worktrees/zoes/fix-login")));
        assert_eq!((up.state, up.work, up.kept), (State::Started, Some(Work { files: 2, commits: 1 }), false));
        assert_eq!((up.vcpus, up.mem_mib, up.hourly), (4, 8192, 0.034));
        let kept = update(golden_text!("server/sandbox_update_kept.json"));
        assert!(kept.kept);
        assert_eq!(update(golden_text!("server/sandbox_update_deleted.json")).state, State::Deleted);
    }

    #[test]
    fn an_agents_own_login_says_where_to_go_and_how_it_ended() {
        let Reply::AgentLogin { host, url } = reply(golden_text!("server/host_agent_login.json")) else { panic!("no login") };
        assert_eq!(host, "cloud-1");
        assert!(url.starts_with("https://"));
        assert_eq!(reply(golden_text!("server/host_agent_login_done.json")), Reply::AgentLoginDone { host: "cloud-1".into(), ok: true, message: None });
        let failed = reply(golden_text!("server/host_agent_login_failed.json"));
        assert_eq!(failed, Reply::AgentLoginDone { host: "cloud-1".into(), ok: false, message: Some("codex login ended before it signed in".into()) });
    }

    #[test]
    fn only_an_answer_to_a_sandbox_verb_is_taken() {
        let refused = r#"{"type":"error","id":"sandbox-3","message":"Install Claude Code on this machine first","code":"sandbox_signin"}"#;
        assert_eq!(reply(refused), Reply::Failed { request: "sandbox-3".into(), message: "Install Claude Code on this machine first".into() });
        assert_eq!(reply(r#"{"type":"ack","id":"sandbox-4"}"#), Reply::Done("sandbox-4".into()));
        assert!(decode("ack", r#"{"type":"ack","id":"host-4"}"#).is_none(), "a host verb's answer");
        assert!(decode("error", r#"{"type":"error","id":"host-4","provider":"codex"}"#).is_none());
    }

    #[test]
    fn verbs_read_as_pocketds_goldens() {
        let (tx, rx) = std::sync::mpsc::channel();
        let out = Outbox::from(tx);
        let sent = |id: String| {
            let mut m: Value = rx.try_recv().unwrap();
            assert!(id.starts_with(SANDBOX));
            assert_eq!(m["id"], id.as_str());
            m["id"] = Value::Null;
            m
        };
        let golden = |raw: &str| {
            let mut m: Value = serde_json::from_str(raw).unwrap();
            m["id"] = Value::Null;
            m
        };
        assert_eq!(sent(out.sandbox_status()), golden(golden_text!("client/sandbox_status.json")));
        assert_eq!(sent(out.sandbox_connect("ibk_example")), golden(golden_text!("client/sandbox_connect.json")));
        assert_eq!(sent(out.sandbox_disconnect()), golden(golden_text!("client/sandbox_disconnect.json")));
        assert_eq!(sent(out.sandbox_claude()), golden(golden_text!("client/sandbox_claude.json")));
        assert_eq!(sent(out.sandbox_claude_code("code_example#state")), golden(golden_text!("client/sandbox_claude_code.json")));
        assert_eq!(sent(out.sandbox_claude_cancel()), golden(golden_text!("client/sandbox_claude_cancel.json")));
        assert_eq!(sent(out.sandbox_github("github_pat_example")), golden(golden_text!("client/sandbox_github.json")));
        assert_eq!(sent(out.sandbox_sign_out(Login::Github)), golden(golden_text!("client/sandbox_signout.json")));
        assert_eq!(sent(out.sandbox_size(2, 4096)), golden(golden_text!("client/sandbox_size.json")));
        let start = golden(golden_text!("client/sandbox_start.json"));
        assert_eq!(sent(out.sandbox_start("r1", start["spec"].clone(), None)), start);
        assert_eq!(sent(out.sandbox_retry("r1")), golden(golden_text!("client/sandbox_retry.json")));
        assert_eq!(sent(out.sandbox_check("r1")), golden(golden_text!("client/sandbox_check.json")));
        assert_eq!(sent(out.sandbox_delete("r1")), golden(golden_text!("client/sandbox_delete.json")));
        assert_eq!(sent(out.host_wake("cloud-1")), golden(golden_text!("client/host_wake.json")));
        assert_eq!(sent(out.host_agent_login("cloud-1", "claude")), golden(golden_text!("client/host_agent_login.json")));
        assert_eq!(sent(out.host_agent_login_cancel("cloud-1")), golden(golden_text!("client/host_agent_login_cancel.json")));
    }

    #[test]
    fn a_dev_builds_start_names_where_its_pocketd_is() {
        let (tx, rx) = std::sync::mpsc::channel();
        Outbox::from(tx).sandbox_start("r1", json!({}), Some("/dist"));
        assert_eq!(rx.try_recv().unwrap()["archiveDir"], "/dist");
    }
}
