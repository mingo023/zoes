//! Sandboxes: a cloud machine this Mac's pocketd makes for one session and deletes with it, as its `sandbox.*` messages
//! carry it.

use crate::Event;
use serde::Deserialize;

pub(crate) const SANDBOX: &str = "sandbox-";

/// The error code of a start that waits for the agent to be signed in on the sandbox itself.
pub const AGENT_LOGIN: &str = "agent_login";

/// The account sandboxes are made on, and whether new ones sign in to Claude and GitHub.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Account {
    pub connected: bool,
    pub name: Option<String>,
    /// Pays nothing and has room for one sandbox.
    pub free: bool,
    pub claude: bool,
    pub github: bool,
    pub sizes: Vec<Size>,
}

impl Account {
    pub fn size(&self) -> Option<&Size> {
        self.sizes.iter().find(|s| s.chosen).or(self.sizes.first())
    }
}

/// `hourly` is dollars while it runs; `chosen` is the size new sandboxes get.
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

/// The logins new sandboxes share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Login {
    Claude,
    Github,
}

impl Login {
    fn from_wire(s: &str) -> Option<Self> {
        [Login::Claude, Login::Github].into_iter().find(|l| l.wire() == s)
    }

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

/// What a sandbox holds that is on no remote.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub files: u32,
    pub commits: u32,
}

/// One session's machine; `request` is the start that made it, `host` the linked host it is.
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
    /// The session on it, by the id this Mac's pocketd gives it.
    #[serde(rename = "agentId")]
    pub agent: Option<String>,
    pub project: String,
    pub branch: Option<String>,
    pub provider: String,
    pub prompt: Option<String>,
    pub vcpus: u32,
    #[serde(rename = "memMiB")]
    pub mem_mib: u32,
    pub hourly: f64,
    /// When it began to run, in milliseconds; None while it is paused.
    pub since: Option<i64>,
    /// None while nobody knows.
    pub work: Option<Work>,
    /// Idle for long enough to delete, but for its `work`.
    pub kept: bool,
}

/// What pocketd says of sandboxes. A push carries an empty `request`.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Account {
        request: String,
        account: Account,
    },
    /// Where to sign new sandboxes in, and for GitHub the code to type there.
    SignIn {
        request: String,
        login: Login,
        url: String,
        code: Option<String>,
    },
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
    code: Option<String>,
    provider: String,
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
        "sandbox.signin" => Reply::SignIn { request: f.id, login: Login::from_wire(&f.provider)?, url: f.url, code: f.code },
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
    fn an_account_says_what_new_sandboxes_sign_in_to_and_the_size_they_get() {
        let Reply::Account { request, account } = reply(golden_text!("server/sandbox_account.json")) else { panic!("no account") };
        assert_eq!((request.as_str(), account.name.as_deref()), ("b1", Some("mingo")));
        assert_eq!((account.connected, account.free, account.claude, account.github), (true, false, true, false));
        assert_eq!(account.size(), Some(&Size { vcpus: 4, mem_mib: 8192, hourly: 0.034, chosen: true }));
        let gone = reply(golden_text!("server/sandbox_account_disconnected.json"));
        assert_eq!(gone, Reply::Account { request: "b2".into(), account: Account::default() });
    }

    #[test]
    fn a_sign_in_carries_its_address_and_githubs_code() {
        let Reply::SignIn { login, url, code, .. } = reply(golden_text!("server/sandbox_signin_claude.json")) else { panic!("no sign-in") };
        assert_eq!((login, code), (Login::Claude, None));
        assert!(url.starts_with("https://claude.com/cai/oauth/authorize?"));
        let github = reply(golden_text!("server/sandbox_signin_github.json"));
        let url = "https://github.com/login/device".to_string();
        assert_eq!(github, Reply::SignIn { request: "s2".into(), login: Login::Github, url, code: Some("AB12-CD34".into()) });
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
        assert_eq!((up.host.as_deref(), up.agent.as_deref()), (Some("fix-the-login"), Some("fix-the-login/a1")));
        assert_eq!((up.state, up.since, up.work, up.kept), (State::Started, Some(1_766_000_000_000), Some(Work { files: 2, commits: 1 }), false));
        assert_eq!((up.vcpus, up.mem_mib, up.hourly), (4, 8192, 0.034));
        let kept = update(golden_text!("server/sandbox_update_kept.json"));
        assert_eq!((kept.kept, kept.since), (true, None));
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
        assert_eq!(sent(out.sandbox_signin(Login::Github)), golden(golden_text!("client/sandbox_signin.json")));
        assert_eq!(sent(out.sandbox_signin_cancel()), golden(golden_text!("client/sandbox_signin_cancel.json")));
        assert_eq!(sent(out.sandbox_size(2, 4096)), golden(golden_text!("client/sandbox_size.json")));
        let start = golden(golden_text!("client/sandbox_start.json"));
        assert_eq!(sent(out.sandbox_start("r1", start["spec"].clone(), None)), start);
        assert_eq!(sent(out.sandbox_retry("r1")), golden(golden_text!("client/sandbox_retry.json")));
        assert_eq!(sent(out.sandbox_check("r1")), golden(golden_text!("client/sandbox_check.json")));
        assert_eq!(sent(out.sandbox_delete("r1")), golden(golden_text!("client/sandbox_delete.json")));
        assert_eq!(sent(out.host_wake("cloud-1")), golden(golden_text!("client/host_wake.json")));
        assert_eq!(sent(out.host_sleep("cloud-1")), golden(golden_text!("client/host_sleep.json")));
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
