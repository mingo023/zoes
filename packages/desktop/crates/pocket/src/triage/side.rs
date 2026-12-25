use crate::status::Status;
use std::collections::HashMap;
use std::path::PathBuf;

/// The session working on a PR, in the worktree that has its branch.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Session {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) agent: String,
    pub(crate) status: Status,
}

/// The agent a question about the list goes to, run once.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asker {
    pub(crate) name: &'static str,
    pub(crate) argv: Vec<String>,
}

/// What `Desktop` hands the page before drawing it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Side {
    /// By the PR's URL.
    pub(crate) sessions: HashMap<String, Session>,
    /// The project whose origin is the open PR's repository, where a session on it can start.
    pub(crate) project: Option<String>,
    pub(crate) project_name: String,
    /// `None` when Settings turned the agent's writing off.
    pub(crate) asks: Option<Asker>,
    pub(crate) observe_only: bool,
    /// The window's width and the page's, in points.
    pub(crate) window: f32,
    pub(crate) page: f32,
    /// Where the page's first bar starts, past the traffic lights.
    pub(crate) pad: f32,
    pub(crate) sidebar_hidden: bool,
    pub(crate) minute: u64,
    /// Where avatars and the PRs' pictures are kept.
    pub(crate) home: PathBuf,
}
