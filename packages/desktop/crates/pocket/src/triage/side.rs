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

/// The session on each PR's URL, the last one active where a PR has several.
pub(super) fn last_active(sessions: impl Iterator<Item = (String, i64, Session)>) -> HashMap<String, Session> {
    let mut sessions: Vec<_> = sessions.collect();
    sessions.sort_by_key(|(_, at, _)| *at);
    sessions.into_iter().map(|(url, _, session)| (url, session)).collect()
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

#[cfg(test)]
mod tests {
    use super::{Session, last_active};
    use crate::status::Status;

    #[test]
    fn a_pr_with_several_sessions_goes_to_the_last_one_active() {
        let on =
            |url: &str, at, id: &str| (url.to_string(), at, Session { id: id.into(), title: String::new(), agent: String::new(), status: Status::Working });
        let got = last_active([on("a", 5, "new"), on("a", 1, "old"), on("b", 2, "only")].into_iter());
        assert_eq!((got["a"].id.as_str(), got["b"].id.as_str()), ("new", "only"));
    }
}
