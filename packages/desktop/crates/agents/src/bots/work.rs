//! Bot tasks (bot.tasks.v2): the list's rows in pocketd's order, each task's page, changes and history cached by bot and
//! task, the owner's changes on their way, and what `bottask.changed` makes worth reading again.

use crate::Outbox;
use crate::bots::{BotError, Proof};
use crate::items::Usage;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub(crate) const CAP: &str = "bot.tasks.v2";
/// pocketd's code for a change against a revision the task has moved past.
pub const STALE: &str = "stale";
const GONE: &str = "not_found";
/// Why a change a reconnect lost has failed; sending it again is safe.
const UNSENT: &str = "Not sent";
/// The most rows one read asks for, and events or comments.
pub const ROWS: u32 = 200;
pub const PAGE: u32 = 50;

#[derive(Default, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TaskKey {
    pub bot: String,
    pub task: String,
}

impl TaskKey {
    pub fn new(bot: impl Into<String>, task: impl Into<String>) -> Self {
        TaskKey { bot: bot.into(), task: task.into() }
    }
}

#[derive(Deserialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct WorkQueue {
    pub position: u32,
    pub of: u32,
}

/// A task in the list. `state`, `reason` and `origin` are pocketd's words; show one this app doesn't know as it is.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkRow {
    pub bot_id: String,
    pub task_id: String,
    pub title: String,
    pub state: String,
    pub reason: String,
    pub reason_text: String,
    /// The branch a `branch_elsewhere` or `branch_gone` reason is about.
    pub reason_branch: String,
    /// Unix ms, as every time here but a commit's.
    pub state_at: i64,
    pub created_at: i64,
    pub origin: String,
    pub origin_name: String,
    pub project: String,
    pub project_name: String,
    pub round: u32,
    pub preview: String,
    pub queue: Option<WorkQueue>,
    pub changed_since: bool,
    pub quiet: bool,
    /// The linked host its bot runs on; empty is this computer.
    pub host: String,
    /// What that host last said, while it is offline.
    pub copy: bool,
}

impl WorkRow {
    pub fn key(&self) -> TaskKey {
        TaskKey::new(&self.bot_id, &self.task_id)
    }
}

/// pocketd's list order: needs and review oldest first, then working, planned, approved and closed newest first. In a
/// list of `one_bot`, planned tasks follow that bot's queue.
pub fn order(a: &WorkRow, b: &WorkRow, one_bot: bool) -> Ordering {
    let rank = |r: &WorkRow| ["needs", "review", "working", "planned", "approved", "closed"].iter().position(|s| *s == r.state).unwrap_or(6);
    rank(a)
        .cmp(&rank(b))
        .then_with(|| match a.state.as_str() {
            "needs" | "review" => a.state_at.cmp(&b.state_at),
            "planned" if one_bot => {
                let place = |r: &WorkRow| r.queue.map_or(u32::MAX, |q| q.position);
                place(a).cmp(&place(b)).then_with(|| b.state_at.cmp(&a.state_at))
            }
            _ => b.state_at.cmp(&a.state_at),
        })
        .then_with(|| a.task_id.cmp(&b.task_id))
}

#[derive(Deserialize, Default, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct WorkCounts {
    pub planned: u32,
    pub working: u32,
    pub needs: u32,
    pub review: u32,
    pub approved: u32,
    pub closed: u32,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkHost {
    pub host: String,
    pub name: String,
    /// online, connecting, offline or outdated.
    pub state: String,
    pub updated_at: i64,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkCriterion {
    pub id: String,
    pub text: String,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkFile {
    pub file_id: String,
    pub name: String,
    pub path: String,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkBrief {
    pub text: String,
    pub criteria: Vec<WorkCriterion>,
    pub files: Vec<WorkFile>,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkRound {
    pub round: u32,
    pub handin_id: String,
    pub at: i64,
    pub by: String,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkCheck {
    pub criterion: String,
    pub text: String,
    /// passed, failed or unchecked.
    pub status: String,
    pub how: String,
    pub command: String,
    pub commit: String,
    pub outdated: bool,
    /// "seen", "word", or empty for an unchecked one.
    pub source: String,
    pub run_id: String,
    pub item_id: String,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkHandin {
    pub id: String,
    pub round: u32,
    pub at: i64,
    pub by: String,
    pub summary: String,
    pub decisions: Vec<String>,
    pub open: Vec<String>,
    pub claimed_pr: bool,
    pub checks: Vec<WorkCheck>,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkProof {
    pub id: String,
    pub round: u32,
    /// image, file, link or output.
    pub kind: String,
    pub caption: String,
    pub name: String,
    pub size: u64,
    pub file_id: String,
    pub url: String,
    pub command: String,
    pub output: String,
    pub by: String,
    pub at: i64,
}

/// A session's open question or permission, drawn from that session's own request.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkAsk {
    pub request_id: String,
    pub agent_id: String,
    pub actor: String,
    pub kind: String,
    pub at: i64,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkRun {
    pub id: String,
    /// own, worker, handoff or review.
    pub kind: String,
    pub actor: String,
    pub name: String,
    pub agent: String,
    pub state: String,
    pub round: u32,
    pub session_id: String,
    pub session_open: bool,
    pub tree: String,
    pub tree_open: bool,
    pub branch: String,
    pub worker_id: String,
    pub started_at: i64,
    /// 0 while it runs.
    pub ended_at: i64,
    pub worked_ms: u64,
    /// None when its agent reported none.
    pub usage: Option<Usage>,
    pub report: String,
    pub error: String,
    pub continued: bool,
    pub log_gone: bool,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkTotals {
    pub worked_ms: u64,
    pub usage: Option<Usage>,
    /// How many of `runs` reported a usage.
    pub reported: u32,
    pub runs: u32,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkFinding {
    pub id: String,
    pub run_id: String,
    pub agent: String,
    pub branch_id: String,
    pub path: String,
    pub line: u32,
    pub side: String,
    pub text: String,
    pub outdated: bool,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkMemory {
    pub id: String,
    pub quote: String,
    pub text: String,
    pub project: String,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkLatest {
    pub text: String,
    pub at: i64,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkDecision {
    pub kind: String,
    pub round: u32,
    pub at: i64,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkUnmerged {
    pub branch: String,
    pub unmerged: u32,
}

/// A task's page, as `bottask.get` answers.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkTask {
    pub row: WorkRow,
    pub request: WorkBrief,
    /// What an approve, send back or merge names, so pocketd can refuse one made against an older task.
    pub revision: String,
    /// What a stop or close names too: it changes with the active runs and the unmerged commits.
    pub runs_revision: String,
    pub rounds: Vec<WorkRound>,
    pub handin: Option<WorkHandin>,
    pub proof: Vec<WorkProof>,
    pub asks: Vec<WorkAsk>,
    pub runs: Vec<WorkRun>,
    pub totals: WorkTotals,
    pub findings: Vec<WorkFinding>,
    pub memory: Vec<WorkMemory>,
    pub latest: Option<WorkLatest>,
    pub last_reply: String,
    pub skipped: u32,
    pub decision: Option<WorkDecision>,
    pub comment_count: u32,
    pub unmerged: u32,
    pub unmerged_branches: Vec<WorkUnmerged>,
    /// What may be offered now; empty for a copy.
    pub actions: Vec<String>,
    pub copy: bool,
    pub updated_at: i64,
}

impl WorkTask {
    pub fn offers(&self, action: &str) -> bool {
        self.actions.iter().any(|a| a == action)
    }
}

/// Whether `page` was read since its task became `row`. Until then its actions, step and runs are an older revision's.
fn shows(page: &WorkTask, row: &WorkRow) -> bool {
    page.row == *row
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkCommit {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: String,
    /// Unix seconds.
    pub at: i64,
    pub subject: String,
}

/// A file a branch changed; an uncommitted one has no line counts.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkFileChange {
    pub path: String,
    pub status: String,
    pub added: u32,
    pub removed: u32,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkCheckRun {
    pub name: String,
    pub outcome: String,
    pub url: String,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkPr {
    pub repo: String,
    pub number: u32,
    pub url: String,
    pub state: String,
    pub draft: bool,
    pub runs: Vec<WorkCheckRun>,
    /// As `bot.proof`'s; empty when fine.
    pub problem: String,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkBranch {
    pub id: String,
    pub branch: String,
    pub base: String,
    pub head: String,
    /// tree, branch, pr, or saved: names and counts only.
    pub source: String,
    pub commits: Vec<WorkCommit>,
    pub files: Vec<WorkFileChange>,
    pub uncommitted: Vec<WorkFileChange>,
    pub pr: Option<WorkPr>,
    /// `files` was cut.
    pub more: bool,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkChanges {
    pub scope: String,
    pub rewritten: bool,
    pub added: u32,
    pub removed: u32,
    pub branches: Vec<WorkBranch>,
    pub no_pr: bool,
    pub copy: bool,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkLine {
    /// "h" hunk, "c" context, "a" added or "d" removed.
    pub k: String,
    pub o: Option<u32>,
    pub n: Option<u32>,
    pub t: String,
    pub w: Vec<(u32, u32)>,
    pub cut: bool,
}

#[derive(Deserialize, Default, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct WorkTruncated {
    pub shown: u32,
    pub total: u32,
}

/// One file's diff, as `bottask.diff` answers.
#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkPatch {
    pub path: String,
    pub old_path: String,
    pub language: String,
    pub added: u32,
    pub removed: u32,
    pub binary: bool,
    pub too_large: bool,
    pub image: bool,
    pub lines: Vec<WorkLine>,
    pub truncated: Option<WorkTruncated>,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkActor {
    /// owner, bot, worker or zoes.
    pub kind: String,
    pub name: String,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkEvent {
    pub id: String,
    pub at: i64,
    pub kind: String,
    pub actor: WorkActor,
    pub run_id: String,
    pub round: u32,
    pub text: String,
    pub file: String,
    pub result: String,
    pub request_id: String,
}

/// A comment on one line of the diff.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkNote {
    pub branch_id: String,
    pub path: String,
    /// "old" or "new".
    pub side: String,
    pub line: u32,
    pub head: String,
    pub snippet: String,
    pub text: String,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkComment {
    pub id: String,
    pub round: u32,
    /// comment, sendback or reply.
    pub kind: String,
    /// "owner" or a bot's id.
    pub author: String,
    pub name: String,
    pub at: i64,
    pub text: String,
    pub notes: Vec<WorkNote>,
}

#[derive(Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WorkStarter {
    pub key: String,
    pub name: String,
    pub purpose: String,
    pub schedule: String,
}

/// What the list is narrowed to; each empty field narrows nothing.
#[derive(Serialize, Default, Clone, Debug, PartialEq)]
pub struct WorkFilter {
    #[serde(rename = "botIds", skip_serializing_if = "Vec::is_empty")]
    pub bots: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub query: String,
}

impl WorkFilter {
    /// Tasks that ended quietly show only in a list of closed ones.
    fn hides(&self, row: &WorkRow) -> bool {
        row.quiet && self.states != ["closed"]
    }
}

/// A task the owner gives a bot.
#[derive(Serialize, Default, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub project: String,
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub criteria: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub file_ids: Vec<String>,
    /// The suggestion this accepts.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub suggestion_id: String,
}

/// Everything since the task's branch started, or since the last send back.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    #[default]
    All,
    Round,
}

impl Scope {
    pub fn wire(self) -> &'static str {
        match self {
            Scope::All => "all",
            Scope::Round => "round",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Start,
    /// Before that planned task of the bot, or last for "".
    Move {
        before: String,
    },
    Approve {
        revision: String,
    },
    SendBack {
        revision: String,
        text: String,
        notes: Vec<WorkNote>,
    },
    Comment {
        text: String,
    },
    /// The page's `revision` and `runs_revision` the owner was looking at, "" to stop whatever it has come to.
    Stop {
        revision: String,
        runs_revision: String,
    },
    /// As Stop's.
    Close {
        revision: String,
        runs_revision: String,
    },
    Reopen,
    Retry,
    Delete,
    Review {
        branch: String,
        agent: String,
    },
    Merge {
        revision: String,
        branch: String,
        number: u32,
        proof_revision: String,
    },
}

/// Why pocketd didn't do something; `message` is ready to show.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Refused {
    pub code: String,
    pub message: String,
}

/// A change on its way, or refused and kept to send again under the same request id.
#[derive(Clone, Debug, PartialEq)]
pub struct Sending {
    pub request: String,
    pub change: Change,
    pub failed: Option<Refused>,
    /// pocketd took it, and the open page is still the one from before.
    pub taken: bool,
}

/// The new task on its way; `made` once pocketd has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Creating {
    pub bot: String,
    pub request: String,
    pub new: NewTask,
    pub failed: Option<Refused>,
    pub made: Option<TaskKey>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PatchKey {
    pub branch: String,
    pub path: String,
    pub scope: Scope,
    pub uncommitted: bool,
}

/// What of a task is read on its own, and fails on its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Page,
    Changes,
    Activity,
    Comments,
    Patch(PatchKey),
    File(String),
    Pr(String),
}

/// One task as far as it was read.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct WorkCache {
    pub row: Option<WorkRow>,
    pub page: Option<WorkTask>,
    /// The earlier round whose hand-in the page shows; 0 is the current one.
    pub round: u32,
    pub changes: Option<WorkChanges>,
    /// The round and scope `changes` is of.
    pub changes_of: (u32, Scope),
    pub patches: HashMap<PatchKey, WorkPatch>,
    /// Newest first.
    pub events: Vec<WorkEvent>,
    pub events_cursor: Option<String>,
    /// Newest first.
    pub comments: Vec<WorkComment>,
    pub comments_cursor: Option<String>,
    pub files: HashMap<String, Arc<[u8]>>,
    pub prs: HashMap<String, Proof>,
    /// Oldest first.
    pub sending: Vec<Sending>,
    /// pocketd no longer has the task.
    pub gone: bool,
    pub failed: HashMap<Part, Refused>,
    /// The read of its row for a chat card was refused.
    pub card_failed: Option<Refused>,
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct WorkList {
    pub filter: WorkFilter,
    /// In pocketd's order.
    pub rows: Vec<WorkRow>,
    pub counts: WorkCounts,
    pub hosts: Vec<WorkHost>,
    /// Some while more rows can be read.
    pub cursor: Option<String>,
    /// The first page for `filter` came.
    pub listed: bool,
    /// The last read failed: what is shown may be old.
    pub failed: Option<Refused>,
}

impl WorkList {
    fn place(&mut self, row: WorkRow) {
        self.remove(&row.key());
        if self.filter.hides(&row) {
            return;
        }
        let one_bot = self.filter.bots.len() == 1;
        let at = self.rows.iter().position(|r| order(&row, r, one_bot) == Ordering::Less).unwrap_or(self.rows.len());
        // Past the last row read, it belongs to a page not read yet.
        if at < self.rows.len() || self.cursor.is_none() {
            self.rows.insert(at, row);
        }
    }

    fn remove(&mut self, key: &TaskKey) {
        self.rows.retain(|r| r.key() != *key);
    }

    fn planned(&self) -> impl Iterator<Item = &WorkRow> {
        self.rows.iter().filter(|r| r.state == "planned")
    }
}

/// A bot.tasks.v2 reply, or pocketd's word that something a client may show changed.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    List {
        request: String,
        rows: Vec<WorkRow>,
        counts: WorkCounts,
        hosts: Vec<WorkHost>,
        cursor: Option<String>,
    },
    Page {
        request: String,
        key: TaskKey,
        page: Box<WorkTask>,
    },
    Changes {
        request: String,
        key: TaskKey,
        changes: Box<WorkChanges>,
    },
    Patch {
        request: String,
        key: TaskKey,
        branch: String,
        patch: Box<WorkPatch>,
    },
    Activity {
        request: String,
        key: TaskKey,
        events: Vec<WorkEvent>,
        cursor: Option<String>,
    },
    Comments {
        request: String,
        key: TaskKey,
        comments: Vec<WorkComment>,
        cursor: Option<String>,
    },
    File {
        request: String,
        key: TaskKey,
        file: String,
        data: Vec<u8>,
    },
    Pr {
        request: String,
        key: TaskKey,
        branch: String,
        proof: Box<Proof>,
    },
    Starters {
        request: String,
        starters: Vec<WorkStarter>,
    },
    /// No row after a delete.
    Done {
        request: String,
        key: TaskKey,
        row: Option<Box<WorkRow>>,
    },
    /// An empty bot or task means everything; no sections means all of them.
    Changed {
        bot: String,
        task: String,
        sections: Vec<String>,
    },
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Frame {
    id: String,
    bot_id: String,
    task_id: String,
    branch_id: String,
    file_id: String,
    cursor: Option<String>,
    rows: Vec<WorkRow>,
    counts: WorkCounts,
    hosts: Vec<WorkHost>,
    events: Vec<WorkEvent>,
    comments: Vec<WorkComment>,
    diff: WorkPatch,
    data: String,
    /// A list of proofs in `bottask.get`, one body in `bottask.pr`.
    proof: serde_json::Value,
    starters: Vec<WorkStarter>,
    row: Option<Box<WorkRow>>,
    sections: Vec<String>,
}

pub(crate) fn decode(kind: &str, raw: &str) -> Option<Reply> {
    if !(kind.starts_with("bottask.") || kind == "bot.starters") {
        return None;
    }
    let f: Frame = serde_json::from_str(raw).ok()?;
    let cursor = f.cursor.filter(|c| !c.is_empty());
    let (request, key) = (f.id, TaskKey { bot: f.bot_id, task: f.task_id });
    Some(match kind {
        "bottask.list" => Reply::List { request, rows: f.rows, counts: f.counts, hosts: f.hosts, cursor },
        "bottask.get" => Reply::Page { request, key, page: Box::new(serde_json::from_str(raw).ok()?) },
        "bottask.changes" => Reply::Changes { request, key, changes: Box::new(serde_json::from_str(raw).ok()?) },
        "bottask.diff" => Reply::Patch { request, key, branch: f.branch_id, patch: Box::new(f.diff) },
        "bottask.activity" => Reply::Activity { request, key, events: f.events, cursor },
        "bottask.comments" => Reply::Comments { request, key, comments: f.comments, cursor },
        "bottask.file" => Reply::File { request, key, file: f.file_id, data: STANDARD.decode(f.data).ok()? },
        "bottask.pr" => Reply::Pr { request, key, branch: f.branch_id, proof: Box::new(serde_json::from_value(f.proof).ok()?) },
        "bot.starters" => Reply::Starters { request, starters: f.starters },
        "bottask.done" => Reply::Done { request, key, row: f.row },
        "bottask.changed" => Reply::Changed { bot: key.bot, task: key.task, sections: f.sections },
        _ => return None,
    })
}

/// What a request in flight asked for.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    List,
    /// The page after the list read by request `base`.
    More {
        base: u64,
    },
    /// Single rows, to re-place in the list.
    Rows(Vec<TaskKey>),
    /// Single rows for chat cards, whatever the list shows.
    Cards(Vec<TaskKey>),
    /// One bot's counts.
    Count(String),
    Part {
        key: TaskKey,
        part: Part,
        older: bool,
        /// The round asked for, of a page or a diff, and the diff's scope.
        of: (u32, Scope),
    },
    Change {
        key: TaskKey,
        request: String,
    },
    Create,
    Starters,
}

/// What a reply fills, to tell an older reply from a newer one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Slot {
    Rows,
    Part(TaskKey, Part),
}

/// Every task read so far, the list on screen and the task open.
#[derive(Default, Debug)]
pub struct Work {
    pub list: WorkList,
    pub tasks: HashMap<TaskKey, WorkCache>,
    /// The task whose page is kept current.
    pub open: Option<TaskKey>,
    pub creating: Option<Creating>,
    pub starters: Vec<WorkStarter>,
    /// Each linked host as last listed, by host: `list.hosts` holds only the filtered bots'.
    pub heard: HashMap<String, WorkHost>,
    /// The bot a new task is being written for: its host is kept heard of even when the list leaves it out.
    pub writing_for: Option<String>,
    /// `bot.starters` has answered.
    pub starters_listed: bool,
    pub starters_failed: Option<Refused>,
    /// Lost with the link, so `refresh` asks again.
    due_starters: bool,
    /// Each bot's tasks by state, whatever the list's filter leaves. None while loading or never asked.
    pub counts: HashMap<String, Result<WorkCounts, Refused>>,
    watching: bool,
    /// Tasks a chat card shows.
    cards: HashSet<TaskKey>,
    /// Each request in flight, by id, with the order it was sent in.
    sent: HashMap<String, (u64, Ask)>,
    last: u64,
    shown: HashMap<Slot, u64>,
    due_list: bool,
    due_rows: Vec<TaskKey>,
    due_cards: Vec<TaskKey>,
    due_parts: Vec<(TaskKey, Part)>,
}

impl Work {
    pub fn row(&self, key: &TaskKey) -> Option<&WorkRow> {
        self.tasks.get(key)?.row.as_ref()
    }

    /// Reads the first page of the list `filter` leaves and keeps it current; a new filter starts it over.
    pub fn show(&mut self, o: &Outbox, filter: WorkFilter) {
        self.watching = true;
        if self.list.filter != filter {
            self.list = WorkList { filter, hosts: std::mem::take(&mut self.list.hosts), counts: self.list.counts, ..Default::default() };
            self.shown.insert(Slot::Rows, self.last);
        }
        self.send(o, Ask::List);
    }

    /// Reads the next page of rows, unless there is none or it is on its way.
    pub fn more(&mut self, o: &Outbox) {
        if self.list.cursor.is_some() {
            let base = self.shown.get(&Slot::Rows).copied().unwrap_or_default();
            self.send_once(o, Ask::More { base });
        }
    }

    /// Stops pocketd telling this client of changes.
    pub fn leave(&mut self, o: &Outbox) {
        if std::mem::take(&mut self.watching) {
            o.work_unwatch();
        }
        self.let_go();
        (self.open, self.due_list) = (None, false);
        self.cards.clear();
        (self.due_rows, self.due_cards, self.due_parts) = Default::default();
    }

    /// Reads task `key`'s row for a chat card, once, and keeps it current.
    pub fn card(&mut self, o: &Outbox, key: &TaskKey) {
        if self.cards.insert(key.clone()) {
            self.send(o, Ask::Cards(vec![key.clone()]));
        }
    }

    /// Reads a card's row again after it was refused.
    pub fn retry_card(&mut self, o: &Outbox, key: &TaskKey) {
        if self.tasks.get_mut(key).is_some_and(|t| t.card_failed.take().is_some()) {
            self.cards.insert(key.clone());
            self.send(o, Ask::Cards(vec![key.clone()]));
        }
    }

    /// Reads task `key`'s page, changes and newest history, and keeps them current.
    pub fn select(&mut self, o: &Outbox, key: &TaskKey) {
        if self.open.as_ref() != Some(key) {
            self.let_go();
        }
        self.open = Some(key.clone());
        for part in [Part::Page, Part::Changes, Part::Activity, Part::Comments] {
            self.read(o, key, part);
        }
    }

    pub fn close(&mut self) {
        self.let_go();
        self.open = None;
        self.due_parts.clear();
    }

    /// Drops the open task's changes that only its page still had to show.
    fn let_go(&mut self) {
        if let Some(t) = self.open.as_ref().and_then(|key| self.tasks.get_mut(key)) {
            t.sending.retain(|s| !s.taken);
        }
    }

    /// Shows round `round`'s hand-in and proof; 0 is the current one.
    pub fn round(&mut self, o: &Outbox, key: &TaskKey, round: u32) {
        self.tasks.entry(key.clone()).or_default().round = round;
        self.read(o, key, Part::Page);
    }

    pub fn changes(&mut self, o: &Outbox, key: &TaskKey, round: u32, scope: Scope) {
        let t = self.tasks.entry(key.clone()).or_default();
        if t.changes_of != (round, scope) {
            (t.changes_of, t.changes) = ((round, scope), None);
        }
        self.read(o, key, Part::Changes);
    }

    /// Reads a file's diff, a proof file or a branch's pull request, unless it is on its way.
    pub fn read(&mut self, o: &Outbox, key: &TaskKey, part: Part) {
        self.send_once(o, self.part(key.clone(), part, false));
    }

    pub fn older(&mut self, o: &Outbox, key: &TaskKey, part: Part) {
        let more = self.tasks.get(key).is_some_and(|t| match part {
            Part::Activity => t.events_cursor.is_some(),
            Part::Comments => t.comments_cursor.is_some(),
            _ => false,
        });
        if more {
            self.send_once(o, self.part(key.clone(), part, true));
        }
    }

    fn part(&self, key: TaskKey, part: Part, older: bool) -> Ask {
        let of = self.tasks.get(&key).map_or_else(Default::default, |t| match part {
            Part::Page => (t.round, Default::default()),
            Part::Changes => t.changes_of,
            _ => Default::default(),
        });
        Ask::Part { key, part, older, of }
    }

    /// Whether `ask` is for a page or a diff of a round or scope the task has moved off since.
    fn moved_off(&self, ask: &Ask) -> bool {
        let Ask::Part { key, part, of, .. } = ask else { return false };
        self.tasks.get(key).is_some_and(|t| match part {
            Part::Page => t.round != of.0,
            Part::Changes => t.changes_of != *of,
            _ => false,
        })
    }

    /// Whether `part` is still to be read or on its way, an older page aside.
    pub fn reading(&self, key: &TaskKey, part: &Part) -> bool {
        self.due_parts.iter().any(|(k, p)| k == key && p == part)
            || self.sent.values().any(|(_, ask)| matches!(ask, Ask::Part { key: k, part: p, older: false, .. } if k == key && p == part))
    }

    pub fn read_starters(&mut self, o: &Outbox) {
        self.starters_failed = None;
        self.send_once(o, Ask::Starters);
    }

    /// Reads how many tasks `bot` has in each state, those that ended quietly too.
    pub fn count(&mut self, o: &Outbox, bot: &str) {
        self.counts.remove(bot);
        self.send_once(o, Ask::Count(bot.into()));
    }

    /// Asks how the host of `bot`, which the owner writes a task for, is doing.
    pub fn write_for(&mut self, o: &Outbox, bot: &str) {
        self.writing_for = Some(bot.into());
        self.send_once(o, Ask::Count(bot.into()));
    }

    pub fn create(&mut self, o: &Outbox, bot: &str, new: NewTask) {
        self.creating = Some(Creating { bot: bot.into(), request: crate::ids::request_id(), new, failed: None, made: None });
        self.send(o, Ask::Create);
    }

    /// Sends the new task that failed again, under the same request id.
    pub fn retry_create(&mut self, o: &Outbox) {
        if self.creating.as_mut().is_some_and(|c| c.failed.take().is_some()) {
            self.send(o, Ask::Create);
        }
    }

    /// Sends `change`, and returns its request id.
    pub fn change(&mut self, o: &Outbox, key: &TaskKey, change: Change) -> String {
        let request = crate::ids::request_id();
        self.tasks.entry(key.clone()).or_default().sending.push(Sending { request: request.clone(), change, failed: None, taken: false });
        self.send_change(o, key, &request);
        request
    }

    /// Sends a change that failed again, under the same request id.
    pub fn retry(&mut self, o: &Outbox, key: &TaskKey, request: &str) {
        let Some(s) = self.sending(key, request) else { return };
        if s.failed.take().is_some() {
            self.send_change(o, key, request);
        }
    }

    /// Drops a change that failed, giving it back so its text can be kept.
    pub fn discard(&mut self, key: &TaskKey, request: &str) -> Option<Change> {
        let sending = &mut self.tasks.get_mut(key)?.sending;
        let i = sending.iter().position(|s| s.request == request && s.failed.is_some())?;
        Some(sending.remove(i).change)
    }

    /// Sends what changes, replies and a reconnect left to read again.
    pub fn refresh(&mut self, o: &Outbox) {
        let mut rows = std::mem::take(&mut self.due_rows);
        // A filtered list leaves rows out, and what they come to is still the owner's to hear.
        if self.list.filter != WorkFilter::default() {
            for key in &rows {
                push_new(&mut self.due_cards, key.clone());
            }
        }
        // A queue's places move together.
        if rows.iter().any(|k| self.list.planned().any(|r| r.key() == *k)) {
            for key in self.list.planned().map(WorkRow::key).collect::<Vec<_>>() {
                push_new(&mut rows, key);
            }
        }
        if std::mem::take(&mut self.due_list) || rows.len() > ROWS as usize {
            self.send(o, Ask::List);
            if let Some(bot) = self.writing_for.clone() {
                self.send_once(o, Ask::Count(bot));
            }
        } else if !rows.is_empty() {
            self.send(o, Ask::Rows(rows));
        }
        for cards in std::mem::take(&mut self.due_cards).chunks(ROWS as usize) {
            self.send(o, Ask::Cards(cards.to_vec()));
        }
        for (key, part) in std::mem::take(&mut self.due_parts) {
            self.send(o, self.part(key, part, false));
        }
        if std::mem::take(&mut self.due_starters) {
            self.read_starters(o);
        }
    }

    /// The link came back: pocketd forgot what this client watched and what it was sent.
    pub fn reconnected(&mut self) {
        let lost = Refused { code: String::new(), message: UNSENT.into() };
        for (_, ask) in self.sent.drain().map(|(_, sent)| sent) {
            match ask {
                Ask::Count(bot) => {
                    self.counts.insert(bot, Err(lost.clone()));
                }
                Ask::Starters => self.due_starters = true,
                _ => {}
            }
        }
        for s in self.tasks.values_mut().flat_map(|t| t.sending.iter_mut()).filter(|s| !s.taken) {
            s.failed.get_or_insert_with(|| lost.clone());
        }
        if let Some(c) = self.creating.as_mut().filter(|c| c.made.is_none()) {
            c.failed.get_or_insert(lost);
        }
        self.changed("", "", &[]);
    }

    /// Takes a refusal of one of its requests; false when the request was none of them.
    pub fn refused(&mut self, e: &BotError) -> bool {
        let Some((seq, ask)) = self.sent.remove(&e.request) else { return false };
        if self.moved_off(&ask) {
            return true;
        }
        let why = Refused { code: e.code.clone(), message: if e.message.is_empty() { UNSENT.into() } else { e.message.clone() } };
        match ask {
            Ask::List | Ask::More { .. } | Ask::Rows(_) => {
                if seq > self.shown.get(&Slot::Rows).copied().unwrap_or_default() {
                    self.list.failed = Some(why);
                }
            }
            Ask::Part { key, part, .. } => {
                if part == Part::Page && self.open.as_ref() == Some(&key) && !self.reading(&key, &part) {
                    self.let_go();
                }
                if seq > self.shown.get(&Slot::Part(key.clone(), part.clone())).copied().unwrap_or_default() {
                    let t = self.tasks.entry(key).or_default();
                    t.gone |= why.code == GONE && part == Part::Page;
                    t.failed.insert(part, why);
                }
            }
            Ask::Change { key, request } => {
                let stale = why.code == STALE;
                self.tasks.entry(key.clone()).or_default().gone |= why.code == GONE;
                if let Some(s) = self.sending(&key, &request) {
                    s.failed = Some(why);
                }
                if stale {
                    for part in [Part::Page, Part::Changes] {
                        push_new(&mut self.due_parts, (key.clone(), part));
                    }
                }
            }
            Ask::Create => {
                if let Some(c) = &mut self.creating {
                    c.failed = Some(why);
                }
            }
            Ask::Count(bot) => {
                self.counts.insert(bot, Err(why));
            }
            Ask::Cards(keys) => {
                for key in keys {
                    self.tasks.entry(key).or_default().card_failed = Some(why.clone());
                }
            }
            Ask::Starters => self.starters_failed = Some(why),
        }
        true
    }

    pub fn apply(&mut self, r: Reply) {
        match r {
            Reply::Changed { bot, task, sections } => self.changed(&bot, &task, &sections),
            Reply::List { request, rows, counts, hosts, cursor } => {
                let Some((seq, ask)) = self.sent.remove(&request) else { return };
                self.listed(seq, ask, rows, counts, hosts, cursor);
            }
            Reply::Page { request, key, page } => {
                if self.sent.get(&request).is_some_and(|(_, ask)| self.moved_off(ask)) {
                    self.sent.remove(&request);
                    return;
                }
                if self.answered(&request, &key, Part::Page).is_none() {
                    return;
                }
                let current = !self.reading(&key, &Part::Page) || self.row(&key).is_some_and(|row| shows(&page, row));
                if current && self.open.as_ref() == Some(&key) {
                    self.let_go();
                }
                let t = self.tasks.entry(key).or_default();
                (t.row, t.page, t.gone) = (Some(page.row.clone()), Some(*page), false);
                t.failed.remove(&Part::Page);
            }
            Reply::Changes { request, key, changes } => {
                if self.sent.get(&request).is_some_and(|(_, ask)| self.moved_off(ask)) {
                    self.sent.remove(&request);
                    return;
                }
                if self.answered(&request, &key, Part::Changes).is_none() {
                    return;
                }
                let t = self.tasks.entry(key.clone()).or_default();
                let heads = |c: &WorkChanges| c.branches.iter().map(|b| (b.id.clone(), b.head.clone())).collect::<Vec<_>>();
                let moved = t.changes.as_ref().is_some_and(|old| heads(old) != heads(&changes));
                for patch in t.patches.keys().filter(|p| moved || p.uncommitted) {
                    push_new(&mut self.due_parts, (key.clone(), Part::Patch(patch.clone())));
                }
                t.changes = Some(*changes);
                t.failed.remove(&Part::Changes);
            }
            Reply::Patch { request, key, branch, patch } => {
                let Some((_, sent)) = self.sent.get(&request) else { return };
                let Ask::Part { part: Part::Patch(of), .. } = sent else { return };
                let of = of.clone();
                if of.branch != branch || of.path != patch.path || self.answered(&request, &key, Part::Patch(of.clone())).is_none() {
                    return;
                }
                let t = self.tasks.entry(key).or_default();
                t.failed.remove(&Part::Patch(of.clone()));
                t.patches.insert(of, *patch);
            }
            Reply::Activity { request, key, events, cursor } => {
                let Some(older) = self.answered(&request, &key, Part::Activity) else { return };
                let t = self.tasks.entry(key).or_default();
                merge(&mut t.events, &mut t.events_cursor, events, cursor, older, |e| &e.id);
                t.failed.remove(&Part::Activity);
            }
            Reply::Comments { request, key, comments, cursor } => {
                let Some(older) = self.answered(&request, &key, Part::Comments) else { return };
                let t = self.tasks.entry(key).or_default();
                // A comment's id is the request id it was sent under.
                t.sending.retain(|s| !comments.iter().any(|c| c.id == s.request));
                merge(&mut t.comments, &mut t.comments_cursor, comments, cursor, older, |c| &c.id);
                t.failed.remove(&Part::Comments);
            }
            Reply::File { request, key, file, data } => {
                if self.answered(&request, &key, Part::File(file.clone())).is_none() {
                    return;
                }
                let t = self.tasks.entry(key).or_default();
                t.failed.remove(&Part::File(file.clone()));
                t.files.insert(file, data.into());
            }
            Reply::Pr { request, key, branch, proof } => {
                if self.answered(&request, &key, Part::Pr(branch.clone())).is_none() {
                    return;
                }
                let t = self.tasks.entry(key).or_default();
                t.failed.remove(&Part::Pr(branch.clone()));
                t.prs.insert(branch, *proof);
            }
            Reply::Starters { request, starters } => {
                if self.sent.remove(&request).is_some() {
                    (self.starters, self.starters_listed, self.starters_failed) = (starters, true, None);
                }
            }
            Reply::Done { request, key, row } => self.done(&request, key, row.map(|r| *r)),
        }
    }

    fn listed(&mut self, seq: u64, ask: Ask, rows: Vec<WorkRow>, counts: WorkCounts, hosts: Vec<WorkHost>, cursor: Option<String>) {
        let shown = self.shown.get(&Slot::Rows).copied().unwrap_or_default();
        self.heard.extend(hosts.iter().map(|h| (h.host.clone(), h.clone())));
        if let Ask::Count(bot) = ask {
            self.counts.insert(bot, Ok(counts));
            return;
        }
        if let Ask::Cards(keys) = ask {
            for key in keys {
                let row = rows.iter().find(|r| r.key() == key).cloned();
                let t = self.tasks.entry(key).or_default();
                t.gone = row.is_none();
                t.row = row.or(t.row.take());
                t.card_failed = None;
            }
            return;
        }
        for row in &rows {
            let t = self.tasks.entry(row.key()).or_default();
            (t.row, t.card_failed) = (Some(row.clone()), None);
        }
        match ask {
            Ask::List if seq > shown => {
                self.shown.insert(Slot::Rows, seq);
                (self.list.rows, self.list.cursor, self.list.listed) = (rows, cursor, true);
            }
            Ask::More { base } if base == shown => {
                let new: Vec<_> = rows.into_iter().filter(|r| !self.list.rows.iter().any(|x| x.key() == r.key())).collect();
                self.list.rows.extend(new);
                self.list.cursor = cursor;
            }
            Ask::Rows(keys) if seq > shown => {
                for key in keys {
                    self.list.remove(&key);
                }
                for row in &rows {
                    self.list.place(row.clone());
                }
                // Another task joined a queue: the places of the ones not asked for are out of date.
                for new in rows.iter().filter(|r| r.state == "planned") {
                    let behind = |r: &&WorkRow| r.bot_id == new.bot_id && r.queue.map(|q| q.of) != new.queue.map(|q| q.of);
                    for key in self.list.planned().filter(behind).map(WorkRow::key).collect::<Vec<_>>() {
                        push_new(&mut self.due_rows, key);
                    }
                }
            }
            _ => return,
        }
        (self.list.counts, self.list.hosts, self.list.failed) = (counts, hosts, None);
    }

    fn done(&mut self, request: &str, key: TaskKey, row: Option<WorkRow>) {
        let Some((_, ask)) = self.sent.remove(request) else { return };
        match ask {
            Ask::Create => {
                if let Some(c) = &mut self.creating {
                    c.made = Some(key.clone());
                }
            }
            Ask::Change { request, .. } => {
                let t = self.tasks.entry(key.clone()).or_default();
                let behind = self.open.as_ref() == Some(&key) && t.page.as_ref().zip(row.as_ref()).is_some_and(|(page, row)| !shows(page, row));
                if behind {
                    t.sending.iter_mut().filter(|s| s.request == request).for_each(|s| s.taken = true);
                    push_new(&mut self.due_parts, (key.clone(), Part::Page));
                } else {
                    t.sending.retain(|s| s.request != request);
                }
            }
            _ => return,
        }
        let t = self.tasks.entry(key.clone()).or_default();
        let Some(row) = row else {
            t.gone = true;
            self.list.remove(&key);
            return;
        };
        t.row = Some(row);
        if self.watching {
            push_new(&mut self.due_rows, key);
        }
    }

    /// Notes what a change makes worth reading again: rows of the list and cards, and the open task's named sections.
    fn changed(&mut self, bot: &str, task: &str, sections: &[String]) {
        let has = |s: &str| sections.is_empty() || sections.iter().any(|x| x == s);
        let everything = bot.is_empty() || task.is_empty();
        let touches = |k: &TaskKey| (bot.is_empty() || k.bot == bot) && (task.is_empty() || k.task == task);
        if everything {
            self.due_list |= self.watching;
            for key in self.cards.iter().filter(|k| touches(k)) {
                push_new(&mut self.due_cards, key.clone());
            }
        } else if has("list") {
            let key = TaskKey::new(bot, task);
            if self.watching {
                push_new(&mut self.due_rows, key.clone());
            }
            if self.cards.contains(&key) {
                push_new(&mut self.due_cards, key);
            }
        }
        if let Some(key) = self.open.clone().filter(touches) {
            for (name, part) in [("get", Part::Page), ("changes", Part::Changes), ("activity", Part::Activity), ("comments", Part::Comments)] {
                if everything || has(name) {
                    push_new(&mut self.due_parts, (key.clone(), part));
                }
            }
        }
    }

    /// Whether the reply to `request` is the one in flight for this part and newer than what it shows; it then says
    /// whether it was an older page.
    fn answered(&mut self, request: &str, key: &TaskKey, part: Part) -> Option<bool> {
        let (seq, Ask::Part { key: k, part: p, older, .. }) = self.sent.get(request)? else { return None };
        let (seq, older, fits) = (*seq, *older, k == key && *p == part);
        if !fits {
            return None;
        }
        self.sent.remove(request);
        let shown = self.shown.entry(Slot::Part(key.clone(), part)).or_default();
        if older {
            return Some(true);
        }
        (seq > *shown).then(|| {
            *shown = seq;
            false
        })
    }

    fn sending(&mut self, key: &TaskKey, request: &str) -> Option<&mut Sending> {
        self.tasks.get_mut(key)?.sending.iter_mut().find(|s| s.request == request)
    }

    fn send_change(&mut self, o: &Outbox, key: &TaskKey, request: &str) {
        let Some(s) = self.sending(key, request) else { return };
        let id = o.work_change(key, request, &s.change);
        self.track(id, Ask::Change { key: key.clone(), request: request.to_string() });
    }

    fn send_once(&mut self, o: &Outbox, ask: Ask) {
        if !self.sent.values().any(|(_, a)| *a == ask) {
            self.send(o, ask);
        }
    }

    fn send(&mut self, o: &Outbox, ask: Ask) {
        let cached = |key: &TaskKey| self.tasks.get(key);
        let id = match &ask {
            Ask::List => o.work_list(&self.list.filter, None),
            Ask::More { .. } => o.work_list(&self.list.filter, self.list.cursor.as_deref()),
            Ask::Rows(keys) => o.work_rows(&self.list.filter, keys),
            Ask::Cards(keys) => o.work_rows(&WorkFilter::default(), keys),
            Ask::Part { key, part, older, of } => {
                let t = cached(key);
                match part {
                    Part::Page => o.work_get(key, of.0),
                    Part::Changes => o.work_changes(key, of.0, of.1),
                    Part::Activity => o.work_activity(key, t.and_then(|t| t.events_cursor.as_deref()).filter(|_| *older)),
                    Part::Comments => o.work_comments(key, t.and_then(|t| t.comments_cursor.as_deref()).filter(|_| *older)),
                    Part::Patch(p) => o.work_diff(key, p),
                    Part::File(file) => o.work_file(key, file),
                    Part::Pr(branch) => o.work_pr(key, branch),
                }
            }
            Ask::Create => {
                let Some(c) = &self.creating else { return };
                o.work_create(&c.bot, &c.request, &c.new)
            }
            Ask::Starters => o.bot_starters(),
            Ask::Count(bot) => o.work_count(bot),
            Ask::Change { .. } => return,
        };
        self.track(id, ask);
    }

    fn track(&mut self, id: String, ask: Ask) {
        self.last += 1;
        self.sent.insert(id, (self.last, ask));
    }
}

fn push_new<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if !list.contains(&item) {
        list.push(item);
    }
}

/// Takes a page into a newest-first list, keeping pocketd's order. A newest page that shares nothing with what was held
/// starts the list over; one that overlaps it keeps the older pages and their cursor.
fn merge<T>(have: &mut Vec<T>, cursor: &mut Option<String>, mut page: Vec<T>, next: Option<String>, older: bool, id: impl Fn(&T) -> &String) {
    if older {
        page.retain(|p| !have.iter().any(|x| id(x) == id(p)));
        have.append(&mut page);
        *cursor = next;
        return;
    }
    let overlap = next.is_some().then(|| page.last().and_then(|last| have.iter().position(|x| id(x) == id(last)))).flatten();
    let rest: Vec<T> = overlap.map_or_else(Vec::new, |at| have.split_off(at + 1));
    if rest.is_empty() {
        *cursor = next;
    }
    *have = page;
    have.extend(rest);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::sync::mpsc::{Receiver, channel};

    macro_rules! golden {
        ($name:literal) => {
            include_str!(concat!("../../../../../pocketd/internal/proto/testdata/golden/server/", $name, ".json"))
        };
    }

    fn reply(raw: &str) -> Reply {
        let kind = serde_json::from_str::<Value>(raw).unwrap()["type"].as_str().unwrap().to_string();
        decode(&kind, raw).unwrap_or_else(|| panic!("{kind} did not decode"))
    }

    fn outbox() -> (Outbox, Receiver<Value>) {
        let (tx, rx) = channel();
        (Outbox::from(tx), rx)
    }

    /// The frames sent since the last call, as type and id.
    fn sent(rx: &Receiver<Value>) -> Vec<Value> {
        rx.try_iter().collect()
    }

    fn kinds(frames: &[Value]) -> Vec<&str> {
        frames.iter().map(|f| f["type"].as_str().unwrap()).collect()
    }

    fn id(frame: &Value) -> String {
        frame["id"].as_str().unwrap().to_string()
    }

    fn row(task: &str, state: &str, at: i64) -> WorkRow {
        WorkRow { bot_id: "b".into(), task_id: task.into(), state: state.into(), state_at: at, ..Default::default() }
    }

    fn list(request: String, rows: Vec<WorkRow>, cursor: Option<&str>) -> Reply {
        Reply::List { request, rows, counts: Default::default(), hosts: Vec::new(), cursor: cursor.map(Into::into) }
    }

    fn tasks(w: &Work) -> Vec<&str> {
        w.list.rows.iter().map(|r| r.task_id.as_str()).collect()
    }

    /// A list on screen holding `rows`.
    fn shown(rows: Vec<WorkRow>, cursor: Option<&str>) -> (Work, Outbox, Receiver<Value>) {
        let (o, rx) = outbox();
        let mut w = Work::default();
        w.show(&o, WorkFilter::default());
        let request = id(&sent(&rx)[0]);
        w.apply(list(request, rows, cursor));
        (w, o, rx)
    }

    fn changed(task: &str, sections: &[&str]) -> Reply {
        Reply::Changed { bot: "b".into(), task: task.into(), sections: sections.iter().map(|s| s.to_string()).collect() }
    }

    fn refusal(request: &str, code: &str) -> BotError {
        BotError { request: request.into(), code: code.into(), message: "No.".into(), detail: Value::Null }
    }

    #[test]
    fn every_reply_of_pocketds_decodes_to_its_own_kind() {
        assert!(matches!(reply(golden!("bottask_list")), Reply::List { .. }));
        assert!(matches!(reply(golden!("bottask_list_count")), Reply::List { cursor: None, .. }));
        assert!(matches!(reply(golden!("bottask_get")), Reply::Page { .. }));
        assert!(matches!(reply(golden!("bottask_get_sparse")), Reply::Page { .. }));
        assert!(matches!(reply(golden!("bottask_changes")), Reply::Changes { .. }));
        assert!(matches!(reply(golden!("bottask_diff")), Reply::Patch { .. }));
        assert!(matches!(reply(golden!("bottask_activity")), Reply::Activity { cursor: None, .. }));
        assert!(matches!(reply(golden!("bottask_comments")), Reply::Comments { cursor: Some(_), .. }));
        assert!(matches!(reply(golden!("bottask_file")), Reply::File { .. }));
        assert!(matches!(reply(golden!("bottask_pr")), Reply::Pr { .. }));
        assert!(matches!(reply(golden!("bot_starters")), Reply::Starters { .. }));
        assert!(matches!(reply(golden!("bottask_done")), Reply::Done { row: Some(_), .. }));
        assert!(matches!(reply(golden!("bottask_done_deleted")), Reply::Done { row: None, .. }));
        assert!(matches!(reply(golden!("bottask_changed")), Reply::Changed { .. }));
        assert!(matches!(reply(golden!("bottask_changed_all")), Reply::Changed { .. }));
    }

    #[test]
    fn a_filtered_list_hears_of_a_hidden_bots_hand_in_and_still_leaves_it_out() {
        let (o, rx) = outbox();
        let mut w = Work::default();
        w.show(&o, WorkFilter { bots: vec!["a".into()], ..Default::default() });
        w.apply(list(id(&sent(&rx)[0]), Vec::new(), None));
        w.apply(changed("t1", &["list"]));
        w.refresh(&o);
        for f in sent(&rx) {
            // pocketd answers each read with what its filter leaves.
            let rows = if f.get("botIds").is_some() { Vec::new() } else { vec![row("t1", "review", 1)] };
            w.apply(list(id(&f), rows, None));
        }
        assert_eq!(w.row(&TaskKey::new("b", "t1")).map(|r| r.state.as_str()), Some("review"));
        assert!(tasks(&w).is_empty());
    }

    #[test]
    fn one_bots_counts_are_read_apart_from_the_lists() {
        let (mut w, o, rx) = shown(vec![row("t1", "review", 1)], None);
        w.count(&o, "b");
        w.count(&o, "b");
        let frames = sent(&rx);
        assert_eq!((frames.len(), &frames[0]["botIds"], &frames[0]["states"], &frames[0]["countOnly"]), (1, &json!(["b"]), &json!(["closed"]), &json!(true)));
        let counts = WorkCounts { working: 2, closed: 3, ..Default::default() };
        w.apply(Reply::List { request: id(&frames[0]), rows: Vec::new(), counts, hosts: Vec::new(), cursor: None });
        assert_eq!(w.counts["b"].as_ref().unwrap(), &counts);
        assert_eq!((tasks(&w), w.list.counts), (vec!["t1"], WorkCounts::default()));
    }

    #[test]
    fn a_count_that_fails_or_loses_the_link_is_told_apart_from_one_loading() {
        let (o, rx) = outbox();
        let mut w = Work::default();
        w.count(&o, "a");
        w.count(&o, "b");
        assert!(w.counts.is_empty());
        w.refused(&refusal(&id(&sent(&rx)[0]), "unavailable"));
        w.reconnected();
        assert_eq!((w.counts["a"].as_ref().unwrap_err().code.as_str(), w.counts["b"].is_err()), ("unavailable", true));
    }

    /// The link reads every frame as the shared one first and drops what fails there.
    #[test]
    fn every_task_reply_gets_past_the_shared_frame() {
        let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../pocketd/internal/proto/testdata/golden/server"));
        let failed: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|f| f.unwrap().path())
            .filter(|p| p.file_name().unwrap().to_str().unwrap().starts_with("bot"))
            .filter_map(|p| {
                serde_json::from_str::<crate::Frame>(&std::fs::read_to_string(&p).unwrap()).err().map(|e| format!("{}: {e}", p.file_name().unwrap().display()))
            })
            .collect();
        assert!(failed.is_empty(), "{failed:#?}");
    }

    #[test]
    fn a_list_carries_its_rows_counts_and_hosts() {
        let Reply::List { rows, counts, hosts, cursor, .. } = reply(golden!("bottask_list")) else { panic!() };
        let cart = &rows[1];
        assert_eq!((cart.key(), cart.state.as_str(), cart.origin.as_str()), (TaskKey::new("bot-1", "bt_1"), "review", "owner"));
        assert_eq!((cart.state_at, cart.created_at, cart.project_name.as_str()), (1766444400000, 1766440800000, "store"));
        assert_eq!((rows[0].origin_name.as_str(), rows[0].reason_text.as_str()), ("Mira", "Which card should the test use?"));
        assert_eq!(rows[2].queue, Some(WorkQueue { position: 1, of: 3 }));
        assert!(rows[3].quiet && rows[3].copy && rows[3].changed_since);
        assert_eq!((counts.approved, counts.closed), (4, 9));
        assert_eq!((hosts[0].state.as_str(), hosts[0].updated_at), ("offline", 1766444000000));
        assert_eq!(cursor.as_deref(), Some("c2"));
    }

    #[test]
    fn a_task_page_carries_what_its_golden_says() {
        let Reply::Page { key, page, .. } = reply(golden!("bottask_get")) else { panic!() };
        assert_eq!(key, TaskKey::new("bot-1", "bt_1"));
        assert_eq!((page.revision.as_str(), page.comment_count, page.unmerged, page.skipped, page.updated_at), ("9f2c", 3, 2, 1, 1766444400000));
        assert_eq!((page.runs_revision.as_str(), page.unmerged_branches[0].branch.as_str(), page.unmerged_branches[0].unmerged), ("41d0", "fix/cart", 2));
        assert_eq!((page.request.criteria.len(), page.request.files[0].file_id.as_str()), (2, "f1"));
        assert_eq!(page.rounds[1].handin_id, "bh_2");
        let handin = page.handin.as_ref().unwrap();
        assert!(handin.claimed_pr);
        let check = &handin.checks[0];
        assert_eq!(
            (check.status.as_str(), check.source.as_str(), check.run_id.as_str(), check.item_id.as_str(), check.outdated),
            ("passed", "seen", "br_2", "t9", true)
        );
        assert_eq!((handin.checks[1].status.as_str(), handin.checks[1].source.as_str()), ("unchecked", ""));
        assert_eq!((page.proof[0].file_id.as_str(), page.proof[0].size, page.proof[1].output.as_str()), ("f7", 48211, "4 pass"));
        assert_eq!((page.asks[0].request_id.as_str(), page.asks[0].agent_id.as_str()), ("r1", "a7"));
        let run = &page.runs[0];
        assert_eq!((run.session_id.as_str(), run.session_open, run.tree_open, run.worker_id.as_str()), ("a7", true, true, "task9"));
        assert_eq!((run.started_at, run.ended_at, run.worked_ms), (1766442100000, 1766444200000, 310000));
        assert_eq!(run.usage.as_ref().map(|u| (u.input_tokens, u.output_tokens)), Some((1200, 800)));
        assert!(page.runs[1].usage.is_none() && page.runs[1].log_gone && page.runs[1].continued);
        assert_eq!((page.totals.worked_ms, page.totals.reported, page.totals.runs), (620000, 2, 3));
        assert_eq!((page.findings[0].run_id.as_str(), page.findings[0].branch_id.as_str(), page.findings[0].line), ("br_3", "bb_1", 42));
        assert_eq!(page.memory[0].quote, "Always keep guest carts");
        assert_eq!(page.decision.as_ref().map(|d| d.kind.as_str()), Some("sendback"));
        assert!(page.offers("merge") && !page.offers("delete"));
        let Reply::Page { page: sparse, .. } = reply(golden!("bottask_get_sparse")) else { panic!() };
        assert!(sparse.handin.is_none() && sparse.copy && sparse.actions.is_empty());
        assert!(!sparse.last_reply.is_empty());
    }

    #[test]
    fn changes_history_and_files_carry_what_their_goldens_say() {
        let Reply::Changes { changes, .. } = reply(golden!("bottask_changes")) else { panic!() };
        let branch = &changes.branches[0];
        assert_eq!((changes.added, changes.removed, changes.no_pr, branch.source.as_str()), (7, 2, false, "tree"));
        assert_eq!((branch.commits[0].at, branch.files[0].added, branch.uncommitted[0].status.as_str()), (1766444100, 7, "?"));
        assert_eq!(branch.pr.as_ref().map(|p| (p.number, p.runs[0].outcome.as_str())), Some((184, "passed")));
        assert!(changes.branches[1].more && changes.branches[1].pr.is_none());
        let Reply::Patch { branch, patch, .. } = reply(golden!("bottask_diff")) else { panic!() };
        assert_eq!((branch.as_str(), patch.path.as_str(), patch.lines[1].o, patch.lines[2].n), ("bb_1", "src/cart.ts", Some(42), Some(42)));
        let Reply::Activity { events, .. } = reply(golden!("bottask_activity")) else { panic!() };
        assert_eq!((events[0].run_id.as_str(), events[0].actor.name.as_str(), events[1].request_id.as_str()), ("br_1", "Mira", "r1"));
        let Reply::Comments { comments, .. } = reply(golden!("bottask_comments")) else { panic!() };
        assert_eq!((comments[1].notes[0].branch_id.as_str(), comments[1].notes[0].line), ("bb_1", 42));
        let Reply::File { file, data, .. } = reply(golden!("bottask_file")) else { panic!() };
        assert_eq!((file.as_str(), data.as_slice()), ("f7", b"png".as_slice()));
        let Reply::Pr { branch, proof, .. } = reply(golden!("bottask_pr")) else { panic!() };
        assert_eq!((branch.as_str(), proof.revision.as_str(), proof.pr.map(|p| p.number)), ("bb_1", "77ab", Some(184)));
    }

    #[test]
    fn rows_sort_as_pocketd_sorts_them() {
        let queued = |task: &str, position: u32, at: i64| WorkRow { queue: Some(WorkQueue { position, of: 2 }), ..row(task, "planned", at) };
        let mut rows = vec![
            row("closed", "closed", 9),
            row("approved", "approved", 9),
            queued("first", 1, 1),
            queued("second", 2, 2),
            row("working", "working", 9),
            row("review", "review", 9),
            row("newer", "needs", 2),
            row("older", "needs", 1),
            row("tied", "needs", 2),
        ];
        let sorted = |rows: &mut Vec<WorkRow>, one_bot| {
            rows.sort_by(|a, b| order(a, b, one_bot));
            rows.iter().map(|r| r.task_id.clone()).collect::<Vec<_>>()
        };
        assert_eq!(sorted(&mut rows, false), ["older", "newer", "tied", "review", "working", "second", "first", "approved", "closed"]);
        assert_eq!(sorted(&mut rows, true)[5..7], ["first", "second"]);
    }

    #[test]
    fn a_changed_task_is_read_alone_and_moves_where_pocketd_would_put_it() {
        let (mut w, o, rx) = shown(vec![row("a", "needs", 1), row("b", "working", 2)], None);
        w.apply(changed("b", &["list"]));
        w.refresh(&o);
        let frames = sent(&rx);
        assert_eq!(frames[0]["taskIds"], json!(["b"]));
        w.apply(list(id(&frames[0]), vec![row("b", "needs", 0)], None));
        assert_eq!(tasks(&w), ["b", "a"]);
        assert_eq!(w.row(&TaskKey::new("b", "b")).map(|r| r.state.as_str()), Some("needs"));
    }

    #[test]
    fn a_change_re_reads_only_the_sections_it_names_of_the_open_task() {
        let (o, rx) = outbox();
        let mut w = Work::default();
        w.select(&o, &TaskKey::new("b", "a"));
        assert_eq!(kinds(&sent(&rx)), ["bottask.get", "bottask.changes", "bottask.activity", "bottask.comments"]);
        w.apply(changed("a", &["activity"]));
        w.apply(changed("other", &["get"]));
        w.refresh(&o);
        assert_eq!(kinds(&sent(&rx)), ["bottask.activity"]);
    }

    #[test]
    fn a_change_to_everything_reads_the_list_the_cards_and_the_open_task_again() {
        let (mut w, o, rx) = shown(vec![row("a", "needs", 1)], None);
        w.card(&o, &TaskKey::new("b", "c"));
        w.select(&o, &TaskKey::new("b", "a"));
        sent(&rx);
        w.apply(Reply::Changed { bot: String::new(), task: String::new(), sections: Vec::new() });
        w.refresh(&o);
        assert_eq!(kinds(&sent(&rx)), ["bottask.list", "bottask.list", "bottask.get", "bottask.changes", "bottask.activity", "bottask.comments"]);
    }

    #[test]
    fn an_older_reply_does_not_replace_a_newer_list() {
        let (mut w, o, rx) = shown(Vec::new(), None);
        w.show(&o, WorkFilter::default());
        w.show(&o, WorkFilter::default());
        let frames = sent(&rx);
        w.apply(list(id(&frames[1]), vec![row("new", "needs", 1)], None));
        w.apply(list(id(&frames[0]), vec![row("old", "needs", 1)], None));
        assert_eq!(tasks(&w), ["new"]);
    }

    #[test]
    fn a_quiet_task_is_listed_only_among_the_closed() {
        let quiet = WorkRow { quiet: true, ..row("q", "closed", 1) };
        let mut all = WorkList::default();
        all.place(quiet.clone());
        assert!(all.rows.is_empty());
        let mut closed = WorkList { filter: WorkFilter { states: vec!["closed".into()], ..Default::default() }, ..Default::default() };
        closed.place(quiet);
        assert_eq!(closed.rows.len(), 1);
    }

    #[test]
    fn a_row_past_the_last_one_read_waits_for_its_page() {
        let (mut w, o, rx) = shown(vec![row("a", "needs", 1)], Some("200"));
        w.apply(changed("z", &["list"]));
        w.refresh(&o);
        w.apply(list(id(&sent(&rx)[0]), vec![row("z", "closed", 1)], None));
        assert_eq!(tasks(&w), ["a"]);
        w.more(&o);
        w.more(&o);
        let frames = sent(&rx);
        assert_eq!((frames.len(), &frames[0]["cursor"]), (1, &json!("200")));
        w.apply(list(id(&frames[0]), vec![row("a", "needs", 1), row("z", "closed", 1)], None));
        assert_eq!(tasks(&w), ["a", "z"]);
        assert_eq!(w.list.cursor, None);
    }

    #[test]
    fn a_refused_change_is_kept_and_sent_again_under_the_same_request_id() {
        let (o, rx) = outbox();
        let (mut w, key) = (Work::default(), TaskKey::new("b", "a"));
        let request = w.change(&o, &key, Change::Comment { text: "Safari?".into() });
        let first = sent(&rx).remove(0);
        assert!(w.refused(&refusal(&id(&first), "unavailable")));
        assert_eq!(w.tasks[&key].sending[0].failed.as_ref().map(|f| f.code.as_str()), Some("unavailable"));
        w.retry(&o, &key, &request);
        let again = sent(&rx).remove(0);
        assert_eq!((&again["requestId"], &again["text"]), (&first["requestId"], &first["text"]));
        assert_ne!(again["id"], first["id"]);
        w.apply(Reply::Done { request: id(&again), key: key.clone(), row: Some(Box::new(row("a", "review", 1))) });
        assert!(w.tasks[&key].sending.is_empty());
        assert!(!w.refused(&refusal("someone-elses", "conflict")));
    }

    /// Task `a` open in `state`, offering `approve`, with `change` sent and taken by pocketd, which made it `next`.
    fn taken(state: &str, change: Change, next: &str) -> (Work, Outbox, Receiver<Value>, TaskKey) {
        let (o, rx) = outbox();
        let (mut w, key) = (Work::default(), TaskKey::new("b", "a"));
        w.select(&o, &key);
        let request = id(&sent(&rx)[0]);
        w.apply(Reply::Page { request, key: key.clone(), page: page(row("a", state, 1), "approve") });
        w.change(&o, &key, change);
        let request = id(&sent(&rx)[0]);
        w.apply(Reply::Done { request, key: key.clone(), row: Some(Box::new(row("a", next, 2))) });
        (w, o, rx, key)
    }

    fn page(row: WorkRow, action: &str) -> Box<WorkTask> {
        Box::new(WorkTask { row, actions: vec![action.into()], ..Default::default() })
    }

    fn on_page<'a>(w: &'a Work, key: &TaskKey) -> (&'a str, bool, usize) {
        let t = &w.tasks[key];
        let page = t.page.as_ref().unwrap();
        (&page.row.state, page.offers("approve"), t.sending.len())
    }

    #[test]
    fn a_page_stays_whole_and_its_change_on_its_way_until_the_new_page_replaces_both() {
        let back = Change::SendBack { revision: "1".into(), text: "Again".into(), notes: Vec::new() };
        let cases = [
            ("review", back, "working"),
            ("review", Change::Approve { revision: "1".into() }, "approved"),
            ("review", Change::Close { revision: "1".into(), runs_revision: String::new() }, "closed"),
            ("closed", Change::Reopen, "needs"),
            ("needs", Change::Retry, "working"),
        ];
        for (state, change, next) in cases {
            let (mut w, o, rx, key) = taken(state, change, next);
            assert_eq!((on_page(&w, &key), w.row(&key).map(|r| r.state.as_str())), ((state, true, 1), Some(next)));
            w.refresh(&o);
            let frames = sent(&rx);
            assert_eq!(kinds(&frames), ["bottask.get"]);
            w.apply(Reply::Page { request: id(&frames[0]), key: key.clone(), page: page(row("a", next, 2), "stop") });
            assert_eq!(on_page(&w, &key), (next, false, 0));
        }
    }

    #[test]
    fn a_page_read_before_the_change_does_not_end_it() {
        let (o, rx) = outbox();
        let (mut w, key) = (Work::default(), TaskKey::new("b", "a"));
        w.select(&o, &key);
        let first = id(&sent(&rx)[0]);
        w.apply(Reply::Page { request: first, key: key.clone(), page: page(row("a", "review", 1), "approve") });
        w.read(&o, &key, Part::Page);
        w.change(&o, &key, Change::Approve { revision: "1".into() });
        let frames = sent(&rx);
        w.apply(Reply::Done { request: id(&frames[1]), key: key.clone(), row: Some(Box::new(row("a", "approved", 2))) });
        w.apply(Reply::Page { request: id(&frames[0]), key: key.clone(), page: page(row("a", "review", 1), "approve") });
        assert_eq!(on_page(&w, &key), ("review", true, 1));
    }

    #[test]
    fn a_row_an_answer_moved_leaves_the_page_as_it_was_read() {
        let (mut w, o, rx, key) = taken("needs", Change::Comment { text: "Safari?".into() }, "needs");
        w.apply(changed("a", &["get"]));
        w.refresh(&o);
        let get = id(&sent(&rx)[0]);
        w.apply(Reply::Page { request: get, key: key.clone(), page: page(row("a", "needs", 2), "approve") });
        w.show(&o, WorkFilter::default());
        let request = id(&sent(&rx)[0]);
        w.apply(list(request, vec![row("a", "working", 3)], None));
        assert_eq!((on_page(&w, &key), w.row(&key).map(|r| r.state.as_str())), (("needs", true, 0), Some("working")));
    }

    #[test]
    fn a_taken_change_ends_when_its_page_cannot_be_read_or_is_left() {
        let retry = || taken("needs", Change::Retry, "working");
        let (mut w, o, rx, key) = retry();
        w.refresh(&o);
        w.refused(&refusal(&id(&sent(&rx)[0]), "unavailable"));
        assert!(w.tasks[&key].sending.is_empty());
        let (mut w, _, _, key) = retry();
        w.close();
        assert!(w.tasks[&key].sending.is_empty());
        let (mut w, _, _, key) = retry();
        w.reconnected();
        assert!(w.tasks[&key].sending[0].failed.is_none(), "pocketd has it");
    }

    #[test]
    fn a_stale_refusal_reads_the_task_and_its_changes_again() {
        let (o, rx) = outbox();
        let (mut w, key) = (Work::default(), TaskKey::new("b", "a"));
        w.change(&o, &key, Change::Approve { revision: "9f2c".into() });
        let request = id(&sent(&rx)[0]);
        w.refused(&refusal(&request, STALE));
        w.refresh(&o);
        assert_eq!(kinds(&sent(&rx)), ["bottask.get", "bottask.changes"]);
    }

    /// The scopes asked for in `frames`, each with its request's id.
    fn diffs(frames: &[Value]) -> Vec<(String, String)> {
        let asked = frames.iter().filter(|f| f["type"] == "bottask.changes");
        asked.map(|f| (f["scope"].as_str().unwrap().to_string(), id(f))).collect()
    }

    fn diff(request: &str, key: &TaskKey, added: u32) -> Reply {
        Reply::Changes { request: request.into(), key: key.clone(), changes: Box::new(WorkChanges { added, ..Default::default() }) }
    }

    fn added(w: &Work, key: &TaskKey) -> Option<u32> {
        w.tasks[key].changes.as_ref().map(|c| c.added)
    }

    /// A task opened before its round was known, then found to be on a later one: both diffs on their way.
    fn asked_twice() -> (Work, Outbox, Receiver<Value>, TaskKey, String, String) {
        let (o, rx) = outbox();
        let (mut w, key) = (Work::default(), TaskKey::new("b", "a"));
        w.select(&o, &key);
        let everything = diffs(&sent(&rx)).remove(0).1;
        w.changes(&o, &key, 0, Scope::Round);
        let (scope, round) = diffs(&sent(&rx)).pop().expect("the round's diff is asked for");
        assert_eq!(scope, "round");
        (w, o, rx, key, everything, round)
    }

    #[test]
    fn a_diff_asked_before_the_round_was_known_is_dropped_for_the_round_asked_after() {
        let (mut w, _, _, key, everything, round) = asked_twice();
        w.apply(diff(&everything, &key, 612));
        assert_eq!(added(&w, &key), None, "the loading slot stays");
        assert!(w.reading(&key, &Part::Changes));
        w.apply(diff(&round, &key, 9));
        assert_eq!(added(&w, &key), Some(9));
    }

    #[test]
    fn replies_in_the_wrong_order_leave_the_diff_of_the_scope_on_screen() {
        let (mut w, _, _, key, everything, round) = asked_twice();
        w.apply(diff(&round, &key, 9));
        w.apply(diff(&everything, &key, 612));
        assert_eq!(added(&w, &key), Some(9));
    }

    #[test]
    fn going_back_to_a_scope_still_on_its_way_takes_its_reply() {
        let (mut w, o, rx, key, everything, round) = asked_twice();
        w.changes(&o, &key, 0, Scope::All);
        w.changes(&o, &key, 0, Scope::Round);
        assert!(diffs(&sent(&rx)).is_empty(), "both are asked for already");
        w.apply(diff(&everything, &key, 612));
        w.apply(diff(&round, &key, 9));
        assert_eq!(added(&w, &key), Some(9));
    }

    #[test]
    fn a_refused_diff_of_a_scope_no_longer_shown_says_nothing() {
        let (mut w, _, _, key, everything, _) = asked_twice();
        assert!(w.refused(&refusal(&everything, "failed")));
        assert!(!w.tasks[&key].failed.contains_key(&Part::Changes));
    }

    #[test]
    fn a_task_left_and_opened_again_does_not_take_the_diff_it_asked_for_before() {
        let (o, rx) = outbox();
        let (mut w, a) = (Work::default(), TaskKey::new("b", "a"));
        w.select(&o, &a);
        let everything = diffs(&sent(&rx)).remove(0).1;
        w.select(&o, &TaskKey::new("b", "other"));
        sent(&rx);
        // The page opens it on the round this time.
        w.tasks.entry(a.clone()).or_default().changes_of = (0, Scope::Round);
        w.select(&o, &a);
        let (scope, round) = diffs(&sent(&rx)).pop().expect("the round's diff is asked for");
        assert_eq!(scope, "round");
        w.apply(diff(&everything, &a, 612));
        assert_eq!(added(&w, &a), None);
        w.apply(diff(&round, &a, 9));
        assert_eq!(added(&w, &a), Some(9));
    }

    #[test]
    fn a_page_of_the_round_the_owner_left_is_not_taken_for_the_one_picked() {
        let (o, rx) = outbox();
        let (mut w, key) = (Work::default(), TaskKey::new("b", "a"));
        let page = |request: &str| {
            let row = row("a", "review", 1);
            Reply::Page { request: request.into(), key: TaskKey::new("b", "a"), page: Box::new(WorkTask { row, ..Default::default() }) }
        };
        w.read(&o, &key, Part::Page);
        let current = id(&sent(&rx)[0]);
        w.round(&o, &key, 1);
        let asked = sent(&rx);
        assert_eq!(asked.iter().map(|f| f["round"].as_u64()).collect::<Vec<_>>(), [Some(1)]);
        w.apply(page(&current));
        assert!(w.tasks[&key].page.is_none());
        w.apply(page(&id(&asked[0])));
        assert!(w.tasks[&key].page.is_some());
    }

    #[test]
    fn a_task_pocketd_no_longer_has_is_marked_gone() {
        let (o, rx) = outbox();
        let (mut w, key) = (Work::default(), TaskKey::new("b", "a"));
        w.read(&o, &key, Part::Page);
        w.refused(&refusal(&id(&sent(&rx)[0]), "not_found"));
        assert!(w.tasks[&key].gone);
    }

    #[test]
    fn a_reconnect_fails_what_was_on_its_way_and_reads_again() {
        let (mut w, o, rx) = shown(vec![row("a", "needs", 1)], None);
        let key = TaskKey::new("b", "a");
        w.change(&o, &key, Change::Stop { revision: String::new(), runs_revision: String::new() });
        w.create(&o, "b", NewTask { text: "Fix it".into(), ..Default::default() });
        sent(&rx);
        w.reconnected();
        assert_eq!(w.tasks[&key].sending[0].failed.as_ref().map(|f| f.message.as_str()), Some(UNSENT));
        assert!(w.creating.as_ref().is_some_and(|c| c.failed.is_some()));
        w.refresh(&o);
        assert_eq!(kinds(&sent(&rx)), ["bottask.list"]);
    }

    #[test]
    fn a_deleted_task_leaves_the_list() {
        let (mut w, o, rx) = shown(vec![row("a", "closed", 1)], None);
        let key = TaskKey::new("b", "a");
        w.change(&o, &key, Change::Delete);
        w.apply(Reply::Done { request: id(&sent(&rx)[0]), key: key.clone(), row: None });
        assert!(w.list.rows.is_empty() && w.tasks[&key].gone);
    }

    #[test]
    fn a_new_task_that_failed_is_sent_again_as_the_same_request() {
        let (o, rx) = outbox();
        let mut w = Work::default();
        w.create(&o, "b", NewTask { text: "Fix it".into(), ..Default::default() });
        let first = sent(&rx).remove(0);
        w.refused(&refusal(&id(&first), "unavailable"));
        w.retry_create(&o);
        let again = sent(&rx).remove(0);
        assert_eq!(again["requestId"], first["requestId"]);
        let key = TaskKey::new("b", "made");
        w.apply(Reply::Done { request: id(&again), key: key.clone(), row: Some(Box::new(row("made", "planned", 1))) });
        assert_eq!(w.creating.and_then(|c| c.made), Some(key));
    }

    #[test]
    fn a_part_is_being_read_from_the_push_until_its_newest_page_answers() {
        let (o, rx) = outbox();
        let (mut w, key) = (Work::default(), TaskKey::new("b", "a"));
        assert!(!w.reading(&key, &Part::Activity));
        w.select(&o, &key);
        assert!(w.reading(&key, &Part::Activity));
        let asked = sent(&rx).into_iter().find(|f| f["type"] == "bottask.activity").unwrap();
        w.apply(Reply::Activity { request: id(&asked), key: key.clone(), events: Vec::new(), cursor: Some("more".into()) });
        assert!(!w.reading(&key, &Part::Activity));
        w.older(&o, &key, Part::Activity);
        assert!(!w.reading(&key, &Part::Activity));
        w.apply(changed("a", &["activity"]));
        assert!(w.reading(&key, &Part::Activity));
        w.refresh(&o);
        assert!(w.reading(&key, &Part::Activity));
    }

    #[test]
    fn starters_that_were_refused_or_lost_are_asked_for_again() {
        let (o, rx) = outbox();
        let mut w = Work::default();
        w.read_starters(&o);
        assert!(w.refused(&refusal(&id(&sent(&rx)[0]), "unavailable")));
        assert!(w.starters_failed.is_some() && !w.starters_listed);
        w.read_starters(&o);
        assert!(w.starters_failed.is_none());
        sent(&rx);
        w.reconnected();
        w.refresh(&o);
        let again = sent(&rx).into_iter().find(|f| f["type"] == "bot.starters").unwrap();
        w.apply(Reply::Starters { request: id(&again), starters: Vec::new() });
        assert!(w.starters_listed && w.starters_failed.is_none());
    }

    #[test]
    fn a_card_whose_read_was_refused_is_read_again_on_retry() {
        let (o, rx) = outbox();
        let (mut w, key) = (Work::default(), TaskKey::new("b", "a"));
        w.card(&o, &key);
        assert!(w.refused(&refusal(&id(&sent(&rx)[0]), "unavailable")));
        assert!(w.tasks[&key].card_failed.is_some());
        w.card(&o, &key);
        assert!(sent(&rx).is_empty());
        w.retry_card(&o, &key);
        assert!(w.tasks[&key].card_failed.is_none());
        w.apply(list(id(&sent(&rx)[0]), vec![row("a", "review", 1)], None));
        assert_eq!(w.tasks[&key].row, Some(row("a", "review", 1)));
    }

    #[test]
    fn a_host_a_card_read_heard_of_outlasts_a_list_without_it() {
        let (o, rx) = outbox();
        let (mut w, key) = (Work::default(), TaskKey::new("b", "a"));
        w.card(&o, &key);
        let hosts = vec![
            WorkHost { host: "studio".into(), updated_at: 7, ..Default::default() },
            WorkHost { host: "attic".into(), state: "outdated".into(), ..Default::default() },
        ];
        w.apply(Reply::List { request: id(&sent(&rx)[0]), rows: vec![row("a", "review", 1)], counts: Default::default(), hosts, cursor: None });
        w.show(&o, WorkFilter::default());
        w.apply(list(id(&sent(&rx)[0]), Vec::new(), None));
        assert!(w.list.hosts.is_empty());
        assert_eq!((w.heard["studio"].updated_at, w.heard["attic"].state.as_str()), (7, "outdated"));
    }

    #[test]
    fn the_host_of_a_bot_a_task_is_written_for_is_heard_of_while_the_list_leaves_it_out() {
        let (o, rx) = outbox();
        let mut w = Work::default();
        w.show(&o, WorkFilter { bots: vec!["atlas".into()], ..Default::default() });
        w.apply(list(id(&sent(&rx)[0]), Vec::new(), None));
        w.write_for(&o, "nova");
        let answer = |w: &mut Work, request: String, state: &str| {
            let hosts = vec![WorkHost { host: "studio".into(), state: state.into(), ..Default::default() }];
            w.apply(Reply::List { request, rows: Vec::new(), counts: Default::default(), hosts, cursor: None });
        };
        let asked = sent(&rx);
        assert_eq!((asked.len(), &asked[0]["botIds"]), (1, &serde_json::json!(["nova"])));
        answer(&mut w, id(&asked[0]), "offline");
        assert_eq!((w.heard["studio"].state.as_str(), w.list.filter.bots[0].as_str()), ("offline", "atlas"));
        w.apply(Reply::Changed { bot: String::new(), task: String::new(), sections: Vec::new() });
        w.refresh(&o);
        let asked = sent(&rx);
        answer(&mut w, id(asked.iter().find(|f| f["botIds"] == serde_json::json!(["nova"])).unwrap()), "online");
        assert_eq!(w.heard["studio"].state, "online");
    }

    #[test]
    fn older_history_goes_after_what_is_held_and_survives_a_newer_page() {
        let (o, rx) = outbox();
        let (mut w, key) = (Work::default(), TaskKey::new("b", "a"));
        let events = |ids: &[&str]| ids.iter().map(|i| WorkEvent { id: i.to_string(), ..Default::default() }).collect::<Vec<_>>();
        let page = |w: &mut Work, older: bool, ids: &[&str], cursor: Option<&str>| {
            if older {
                w.older(&o, &key, Part::Activity);
            } else {
                w.read(&o, &key, Part::Activity);
            }
            let request = id(&sent(&rx)[0]);
            w.apply(Reply::Activity { request, key: key.clone(), events: events(ids), cursor: cursor.map(Into::into) });
        };
        page(&mut w, false, &["e4", "e3"], Some("e3"));
        page(&mut w, true, &["e2", "e1"], Some("e1"));
        page(&mut w, false, &["e5", "e4"], Some("e4"));
        let held: Vec<_> = w.tasks[&key].events.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(held, ["e5", "e4", "e3", "e2", "e1"]);
        assert_eq!(w.tasks[&key].events_cursor.as_deref(), Some("e1"));
    }

    #[test]
    fn leaving_the_list_stops_the_watch_and_later_changes_read_nothing() {
        let (mut w, o, rx) = shown(vec![row("a", "needs", 1)], None);
        w.leave(&o);
        assert_eq!(sent(&rx)[0]["unwatch"], json!(true));
        w.apply(changed("a", &["list"]));
        w.refresh(&o);
        assert!(sent(&rx).is_empty());
    }
}
