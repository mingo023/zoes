//! The task page as one list of blocks: what shows, in which order, from what was read of the task and what the owner
//! opened on the page.

use agents::bots::work::{Part, PatchKey, Scope, WorkCache, WorkChanges, WorkMemory, WorkRow, WorkTask};
use std::collections::HashSet;

pub(super) const DIFF_GONE: &str = "The diff is no longer available.";
pub(super) const LOADING: &str = "Loading changes…";
pub(super) const REWRITTEN: &str = "Branch history changed. Showing all changes.";

/// Something on the page that opens in place.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Fold {
    Commits(String),
    PrRuns(String),
    Run(String),
    Event(String),
    Output(String),
    /// The checks that passed.
    Passes,
}

/// What the owner opened on one task's page.
#[derive(Clone, Default, Debug)]
pub(crate) struct View {
    /// Whether the request shows in full, once the owner said so.
    pub request: Option<bool>,
    pub open: HashSet<Fold>,
    /// The file whose diff shows, once the owner picked; `Some(None)` is none.
    pub file: Option<Option<PatchKey>>,
    /// The suggested memories the owner said to keep.
    pub remembered: Vec<WorkMemory>,
    /// Feedback was written and never sent, and how many notes are in it.
    pub unsent: bool,
    pub unsent_notes: usize,
    /// The page is being read again.
    pub reading: bool,
}

/// A titled part of the page, and what stands beside its title.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Section {
    Changes,
    Checks,
    Proof,
    Decisions,
    Findings,
    Runs,
    Activity,
    Comments,
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Section::Changes => "Changes",
            Section::Checks => "Checks",
            Section::Proof => "Proof",
            Section::Decisions => "Decisions",
            Section::Findings => "Second opinion",
            Section::Runs => "Runs",
            Section::Activity => "Activity",
            Section::Comments => "Comments",
        }
    }
}

/// One row of the page. Numbers index what they name in the task as read.
#[derive(Clone, Debug)]
pub(crate) enum Block {
    /// The page is what its offline computer last said.
    Copy,
    Title,
    Byline,
    Request,
    PastRound(u32),
    /// The earlier round picked isn't here: it is on its way, or else gone.
    NoRound(bool),
    Queue,
    Ask(usize),
    Trouble,
    Live,
    /// What the owner last sent back, by its comment, each of its notes, and what Retry does with it.
    Feedback(usize, String),
    FeedbackNote(usize, usize),
    FeedbackResent,
    /// It is still being looked for, or its read failed.
    FeedbackWait,
    FeedbackFailed,
    /// What the owner wrote and never sent, where it can't go now; then each of its notes.
    Unsent,
    UnsentNote(usize),
    Decided,
    LastHandin,
    /// The hand-in's summary and open points beside its first image.
    Outcome,
    Section(Section),
    /// Why the changes read as they do: no new commits, or rewritten history.
    ChangesNote(&'static str),
    Failed(Part),
    Branch(usize),
    Commit(usize, usize),
    PrRun(usize, usize),
    File(usize, usize),
    Uncommitted(usize),
    Loose(usize, usize),
    Diff(PatchKey),
    More,
    /// A check, and whether it is the first drawn.
    Check(usize, bool),
    /// Shows or hides the checks that passed.
    Passes(usize),
    Proof(usize),
    Decision(usize),
    /// The second opinion last asked for, by its run, while no finding speaks for it.
    Opinion(usize),
    Finding(usize),
    Run(usize),
    Older(Part),
    Event(usize, String),
    Comment(usize, String),
    Memory(usize),
    /// A memory now kept, by its place in the view.
    Remembered(usize),
    End,
}

impl PartialEq for Block {
    /// Events and comments are the same block wherever a new page moved them.
    fn eq(&self, other: &Self) -> bool {
        use Block::*;
        match (self, other) {
            (Event(_, a), Event(_, b)) | (Comment(_, a), Comment(_, b)) | (Feedback(_, a), Feedback(_, b)) => a == b,
            (Failed(a), Failed(b)) | (Older(a), Older(b)) => a == b,
            (Diff(a), Diff(b)) => a == b,
            (Section(a), Section(b)) => a == b,
            (PastRound(a), PastRound(b)) => a == b,
            (NoRound(a), NoRound(b)) => a == b,
            (ChangesNote(a), ChangesNote(b)) => a == b,
            (Ask(a), Ask(b))
            | (Branch(a), Branch(b))
            | (Uncommitted(a), Uncommitted(b))
            | (Passes(a), Passes(b))
            | (Proof(a), Proof(b))
            | (Decision(a), Decision(b))
            | (Opinion(a), Opinion(b))
            | (Finding(a), Finding(b))
            | (Run(a), Run(b))
            | (Memory(a), Memory(b))
            | (UnsentNote(a), UnsentNote(b))
            | (Remembered(a), Remembered(b)) => a == b,
            (Check(a, b), Check(c, d)) => (a, b) == (c, d),
            (Commit(a, b), Commit(c, d))
            | (PrRun(a, b), PrRun(c, d))
            | (File(a, b), File(c, d))
            | (Loose(a, b), Loose(c, d))
            | (FeedbackNote(a, b), FeedbackNote(c, d)) => (a, b) == (c, d),
            _ => std::mem::discriminant(self) == std::mem::discriminant(other) && self.is_plain(),
        }
    }
}

impl Block {
    fn is_plain(&self) -> bool {
        use Block::*;
        matches!(
            self,
            Copy | Title
                | Byline
                | Request
                | Queue
                | Trouble
                | Live
                | FeedbackResent
                | FeedbackWait
                | FeedbackFailed
                | Unsent
                | Decided
                | LastHandin
                | Outcome
                | More
                | End
        )
    }
}

/// Whether the task is submitted: its hand-in is the round's own, up for or past review.
pub(crate) fn submitted(row: &WorkRow) -> bool {
    matches!(row.state.as_str(), "review" | "approved" | "closed")
}

pub(crate) fn request_open(page: &WorkTask, v: &View) -> bool {
    says_more(page) && v.request.unwrap_or(page.handin.is_none())
}

/// Whether the request holds anything the title doesn't say already.
pub(crate) fn says_more(page: &WorkTask) -> bool {
    let r = &page.request;
    r.text.trim() != page.row.title.trim() || !r.criteria.is_empty() || !r.files.is_empty()
}

/// The image that stands beside the summary.
pub(crate) fn lead_image(page: &WorkTask) -> Option<usize> {
    page.handin.as_ref()?;
    page.proof.iter().position(|p| p.kind == "image")
}

/// Whether the outcome says who approved it, under its summary.
pub(crate) fn approved_beside(page: &WorkTask) -> bool {
    page.row.state == "approved" && page.handin.is_some()
}

/// Past this many checks the ones that passed fold away.
const CHECKS: usize = 3;

/// The checks to look at first, then the ones that passed.
fn checks(page: &WorkTask, v: &View, out: &mut Vec<Block>) {
    let Some(h) = page.handin.as_ref().filter(|h| !h.checks.is_empty()) else { return };
    out.push(Block::Section(Section::Checks));
    let (passed, open): (Vec<usize>, Vec<usize>) = (0..h.checks.len()).partition(|i| h.checks[*i].status == "passed" && !h.checks[*i].outdated);
    let fold = h.checks.len() > CHECKS && !passed.is_empty();
    out.extend(open.iter().enumerate().map(|(n, i)| Block::Check(*i, n == 0)));
    if fold {
        out.push(Block::Passes(passed.len()));
    }
    if !fold || v.open.contains(&Fold::Passes) {
        out.extend(passed.iter().enumerate().map(|(n, i)| Block::Check(*i, n == 0 && open.is_empty() && !fold)));
    }
}

/// The comment a suggested memory was drawn from: the newest that holds its quote.
fn source(t: &WorkCache, quote: &str) -> Option<usize> {
    let quote = quote.trim();
    (!quote.is_empty()).then(|| t.comments.iter().position(|c| c.text.contains(quote) || c.notes.iter().any(|n| n.text.contains(quote)))).flatten()
}

fn key(changes: &WorkChanges, scope: Scope, branch: usize, path: &str, uncommitted: bool) -> PatchKey {
    PatchKey { branch: changes.branches[branch].id.clone(), path: path.into(), scope, uncommitted }
}

pub(crate) fn file_key(t: &WorkCache, branch: usize, path: &str, uncommitted: bool) -> Option<PatchKey> {
    Some(key(t.changes.as_ref()?, t.changes_of.1, branch, path, uncommitted))
}

/// The file whose diff shows: the one picked while it is still there, else the first while the task is up for review.
pub(crate) fn shown_file(t: &WorkCache, v: &View) -> Option<PatchKey> {
    let (page, changes) = (t.page.as_ref()?, t.changes.as_ref()?);
    let scope = t.changes_of.1;
    if let Some(picked) = &v.file {
        let picked = picked.as_ref()?;
        let branch = changes.branches.iter().find(|b| b.id == picked.branch)?;
        let files = if picked.uncommitted { &branch.uncommitted } else { &branch.files };
        return files.iter().any(|f| f.path == picked.path).then(|| PatchKey { scope, ..picked.clone() });
    }
    if page.row.state != "review" {
        return None;
    }
    let (b, branch) = changes.branches.iter().enumerate().find(|(_, b)| !b.files.is_empty())?;
    (branch.source != "saved").then(|| key(changes, scope, b, &branch.files[0].path, false))
}

/// Whether there is work whose changes the page waits for.
fn worked(page: &WorkTask) -> bool {
    page.handin.is_some() || page.runs.iter().any(|r| !r.branch.is_empty())
}

fn changes(page: &WorkTask, t: &WorkCache, v: &View, out: &mut Vec<Block>) {
    let Some(c) = &t.changes else {
        if t.failed.contains_key(&Part::Changes) {
            out.extend([Block::Section(Section::Changes), Block::Failed(Part::Changes)]);
        } else if worked(page) {
            out.extend([Block::Section(Section::Changes), Block::ChangesNote(LOADING)]);
        }
        return;
    };
    if c.branches.is_empty() && !c.no_pr {
        return;
    }
    out.push(Block::Section(Section::Changes));
    let since = t.changes_of.1 == Scope::Round;
    if c.rewritten {
        out.push(Block::ChangesNote(REWRITTEN));
    } else if since && c.branches.iter().all(|b| b.files.is_empty()) {
        out.push(Block::ChangesNote("No new commits since you sent it back."));
    }
    if c.no_pr {
        out.push(Block::ChangesNote("No pull request found"));
    }
    if t.failed.contains_key(&Part::Changes) {
        out.push(Block::Failed(Part::Changes));
    }
    let shown = shown_file(t, v);
    let diff = |out: &mut Vec<Block>, b: usize, path: &str, uncommitted: bool| {
        out.extend(shown.iter().filter(|k| k.branch == c.branches[b].id && k.path == path && k.uncommitted == uncommitted).cloned().map(Block::Diff));
    };
    for (b, branch) in c.branches.iter().enumerate() {
        out.push(Block::Branch(b));
        if v.open.contains(&Fold::Commits(branch.id.clone())) {
            out.extend((0..branch.commits.len()).map(|i| Block::Commit(b, i)));
        }
        if v.open.contains(&Fold::PrRuns(branch.id.clone())) {
            out.extend((0..branch.pr.as_ref().map_or(0, |p| p.runs.len())).map(|i| Block::PrRun(b, i)));
        }
        if branch.source == "saved" {
            out.push(Block::ChangesNote(DIFF_GONE));
        }
        for (i, f) in branch.files.iter().enumerate() {
            out.push(Block::File(b, i));
            diff(out, b, &f.path, false);
        }
        if branch.more {
            out.push(Block::More);
        }
        if !branch.uncommitted.is_empty() {
            out.push(Block::Uncommitted(b));
        }
        for (i, f) in branch.uncommitted.iter().enumerate() {
            out.push(Block::Loose(b, i));
            diff(out, b, &f.path, true);
        }
    }
}

fn listed(out: &mut Vec<Block>, title: Section, count: usize, block: impl Fn(usize) -> Block) {
    if count > 0 {
        out.push(Block::Section(title));
        out.extend((0..count).map(block));
    }
}

/// The latest second opinion, while it is under way, failed or found nothing.
fn quiet_opinion(page: &WorkTask) -> Option<usize> {
    let (i, run) = page.runs.iter().enumerate().filter(|(_, r)| r.kind == "review").max_by_key(|(_, r)| r.started_at)?;
    let found = page.findings.iter().any(|f| f.run_id == run.id);
    (run.state != "stopped" && !(run.state == "done" && found)).then_some(i)
}

/// Whether the task waits for a Retry that sends what the owner sent back once more.
fn resends(row: &WorkRow) -> bool {
    row.state == "needs" && matches!(row.reason.as_str(), "failed" | "start_failed" | "branch_gone" | "branch_elsewhere")
}

/// What was sent back to begin this round, right after what became of it.
fn feedback(t: &WorkCache, row: &WorkRow, out: &mut Vec<Block>) {
    if row.round < 2 || !(resends(row) || row.state == "working") {
        return;
    }
    if let Some((i, c)) = t.comments.iter().enumerate().find(|(_, c)| c.kind == "sendback" && c.round + 1 == row.round) {
        out.push(Block::Feedback(i, c.id.clone()));
        out.extend((0..c.notes.len()).map(|n| Block::FeedbackNote(i, n)));
        out.extend(resends(row).then_some(Block::FeedbackResent));
    } else if resends(row) && t.failed.contains_key(&Part::Comments) {
        out.push(Block::FeedbackFailed);
    } else if resends(row) && (t.comments_cursor.is_some() || (t.comments.is_empty() && t.page.as_ref().is_some_and(|p| p.comment_count > 0))) {
        out.push(Block::FeedbackWait);
    }
}

/// The insets over and under the outcome, which leave 16 to the byline above it and to a section's heading below.
pub(crate) fn outcome_insets(blocks: &[Block]) -> (f32, f32) {
    let at = blocks.iter().position(|b| *b == Block::Outcome).unwrap_or_default();
    let under_byline = at > 0 && blocks[at - 1] == Block::Byline;
    let over_section = matches!(blocks.get(at + 1), Some(Block::Section(_)));
    (if under_byline { 4. } else { 16. }, if over_section { 0. } else { 8. })
}

/// The page of `t`; empty until pocketd sent it.
pub(crate) fn blocks(t: &WorkCache, v: &View) -> Vec<Block> {
    let Some(page) = &t.page else { return Vec::new() };
    let mut out = Vec::new();
    if page.copy {
        out.push(Block::Copy);
    }
    out.extend([Block::Title, Block::Byline]);
    if request_open(page, v) {
        out.push(Block::Request);
    }
    if !page.copy && t.round == 0 && t.failed.contains_key(&Part::Page) {
        out.push(Block::Failed(Part::Page));
    }
    if t.round > 0 && t.round != page.row.round {
        out.push(Block::PastRound(t.round));
        if page.handin.as_ref().is_none_or(|h| h.round != t.round) {
            out.push(if t.failed.contains_key(&Part::Page) { Block::Failed(Part::Page) } else { Block::NoRound(v.reading) });
            out.push(Block::End);
            return out;
        }
    }
    match page.row.state.as_str() {
        "planned" => out.push(Block::Queue),
        "working" => out.push(Block::Live),
        "needs" if !page.asks.is_empty() => out.extend((0..page.asks.len()).map(Block::Ask)),
        "needs" => out.push(Block::Trouble),
        "review" => {}
        _ if approved_beside(page) => {}
        _ => out.push(Block::Decided),
    }
    feedback(t, &page.row, &mut out);
    if v.unsent && !page.offers("sendback") {
        out.push(Block::Unsent);
        out.extend((0..v.unsent_notes).map(Block::UnsentNote));
    }
    if let Some(handin) = &page.handin {
        if !submitted(&page.row) || (t.round == 0 && handin.round < page.row.round) {
            out.push(Block::LastHandin);
        }
        out.push(Block::Outcome);
    }
    checks(page, v, &mut out);
    changes(page, t, v, &mut out);
    let lead = lead_image(page);
    let proof: Vec<usize> = (0..page.proof.len()).filter(|i| Some(*i) != lead).collect();
    listed(&mut out, Section::Proof, proof.len(), |i| Block::Proof(proof[i]));
    if let Some(handin) = &page.handin {
        listed(&mut out, Section::Decisions, handin.decisions.len(), Block::Decision);
    }
    let quiet = quiet_opinion(page);
    if quiet.is_some() || !page.findings.is_empty() {
        out.push(Block::Section(Section::Findings));
        out.extend(quiet.map(Block::Opinion));
        out.extend((0..page.findings.len()).map(Block::Finding));
    }
    listed(&mut out, Section::Runs, page.runs.len(), Block::Run);
    let mut history = |title: Section, part: Part, older: bool, count: usize, block: &dyn Fn(usize) -> Block| {
        let failed = t.failed.contains_key(&part);
        if count == 0 && !failed {
            return;
        }
        out.push(Block::Section(title));
        if failed {
            out.push(Block::Failed(part));
        } else if older {
            out.push(Block::Older(part));
        }
        // Held newest first, read oldest first.
        out.extend((0..count).rev().map(block));
    };
    history(Section::Activity, Part::Activity, t.events_cursor.is_some(), t.events.len(), &|i| Block::Event(i, t.events[i].id.clone()));
    history(Section::Comments, Part::Comments, t.comments_cursor.is_some(), t.comments.len(), &|i| Block::Comment(i, t.comments[i].id.clone()));
    let suggested = page.memory.iter().enumerate().map(|(i, m)| (m, Block::Memory(i)));
    let kept = v.remembered.iter().enumerate().filter(|(_, m)| !page.memory.iter().any(|p| p.id == m.id)).map(|(i, m)| (m, Block::Remembered(i)));
    for (m, block) in suggested.chain(kept) {
        let under = source(t, &m.quote).and_then(|c| out.iter().rposition(|b| matches!(b, Block::Comment(n, _) if *n == c)));
        out.insert(under.map_or(out.len(), |at| at + 1), block);
    }
    out.push(Block::End);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use agents::bots::work::{WorkAsk, WorkBranch, WorkBrief, WorkCheck, WorkComment, WorkEvent, WorkFileChange, WorkFinding, WorkHandin, WorkProof, WorkRun};

    #[test]
    fn a_request_that_only_repeats_the_title_is_left_out() {
        let mut t = task("planned");
        let page = t.page.as_mut().unwrap();
        (page.row.title, page.request.text) = ("Fix the cart".into(), "Fix the cart\n".into());
        assert!(!blocks(&t, &View { request: Some(true), ..Default::default() }).contains(&Block::Request));
        t.page.as_mut().unwrap().request.criteria.push(Default::default());
        assert!(blocks(&t, &View::default()).contains(&Block::Request));
    }

    fn task(state: &str) -> WorkCache {
        let row = WorkRow { state: state.into(), round: 1, ..Default::default() };
        let request = WorkBrief { text: "Keep guest items after sign-in".into(), ..Default::default() };
        WorkCache { page: Some(WorkTask { row, request, ..Default::default() }), ..Default::default() }
    }

    fn with_files(mut t: WorkCache, source: &str) -> WorkCache {
        let files = ["a.rs", "b.rs"].map(|p| WorkFileChange { path: p.into(), ..Default::default() }).to_vec();
        t.changes =
            Some(WorkChanges { branches: vec![WorkBranch { id: "x".into(), source: source.into(), files, ..Default::default() }], ..Default::default() });
        t
    }

    #[test]
    fn work_whose_changes_are_not_read_yet_keeps_their_place() {
        let place = |t: &WorkCache| {
            let shown = blocks(t, &View::default());
            let at = shown.iter().position(|b| *b == Block::Section(Section::Changes))?;
            Some((shown[at + 1].clone(), shown.get(at + 2).cloned()))
        };
        let mut t = task("review");
        assert_eq!(place(&t), None, "no work, nothing to wait for");
        let page = t.page.as_mut().unwrap();
        page.handin = Some(WorkHandin { round: 1, ..Default::default() });
        page.proof = vec![WorkProof::default()];
        let proof = Some(Block::Section(Section::Proof));
        assert_eq!(place(&t), Some((Block::ChangesNote(LOADING), proof.clone())));
        t.failed.insert(Part::Changes, Default::default());
        assert_eq!(place(&t), Some((Block::Failed(Part::Changes), proof)));
        t.failed.clear();
        t.changes = Some(WorkChanges::default());
        assert_eq!(place(&t), None, "read, and there are none");
    }

    #[test]
    fn a_second_opinion_shows_from_its_start_until_its_findings_do() {
        let shown = |state: &str, found: bool| {
            let mut t = task("review");
            let page = t.page.as_mut().unwrap();
            page.runs = vec![WorkRun { id: "br_3".into(), kind: "review".into(), state: state.into(), ..Default::default() }];
            page.findings = found.then(|| WorkFinding { run_id: "br_3".into(), ..Default::default() }).into_iter().collect();
            blocks(&t, &View::default()).contains(&Block::Opinion(0))
        };
        assert_eq!([("working", false), ("failed", false), ("done", false)].map(|(s, f)| shown(s, f)), [true; 3]);
        assert_eq!([("done", true), ("stopped", false)].map(|(s, f)| shown(s, f)), [false; 2]);
    }

    #[test]
    fn each_state_leads_with_what_it_asks_of_the_owner() {
        let third = |state| blocks(&task(state), &View::default())[3].clone();
        assert_eq!(["planned", "working", "needs", "approved"].map(third), [Block::Queue, Block::Live, Block::Trouble, Block::Decided]);
        let mut asking = task("needs");
        asking.page.as_mut().unwrap().asks = vec![WorkAsk::default(); 2];
        assert_eq!(blocks(&asking, &View::default())[3..5], [Block::Ask(0), Block::Ask(1)]);
    }

    fn checked(said: &[(&str, bool)]) -> WorkCache {
        let mut t = task("review");
        let checks = said.iter().map(|(status, outdated)| WorkCheck { status: status.to_string(), outdated: *outdated, ..Default::default() }).collect();
        t.page.as_mut().unwrap().handin = Some(WorkHandin { round: 1, checks, ..Default::default() });
        t
    }

    fn drawn(t: &WorkCache, v: &View) -> Vec<Block> {
        blocks(t, v).into_iter().filter(|b| matches!(b, Block::Check(..) | Block::Passes(_))).collect()
    }

    #[test]
    fn what_is_wrong_comes_before_what_passed_and_never_folds() {
        let few = checked(&[("passed", false), ("failed", false), ("passed", true)]);
        assert_eq!(drawn(&few, &View::default()), [Block::Check(1, true), Block::Check(2, false), Block::Check(0, false)]);
        let many = checked(&[("passed", false), ("unchecked", false), ("passed", false), ("passed", false)]);
        assert_eq!(drawn(&many, &View::default()), [Block::Check(1, true), Block::Passes(3)]);
        let open = View { open: [Fold::Passes].into(), ..Default::default() };
        assert_eq!(drawn(&many, &open).len(), 5);
    }

    #[test]
    fn the_first_image_stands_with_the_outcome_and_not_again_under_proof() {
        let mut t = checked(&[]);
        let proof = |kind: &str| WorkProof { kind: kind.into(), ..Default::default() };
        t.page.as_mut().unwrap().proof = vec![proof("output"), proof("image"), proof("image")];
        let shown = blocks(&t, &View::default());
        assert_eq!(shown.iter().filter(|b| matches!(b, Block::Proof(_))).collect::<Vec<_>>(), [&Block::Proof(0), &Block::Proof(2)]);
        assert_eq!(shown[..3], [Block::Title, Block::Byline, Block::Outcome]);
    }

    #[test]
    fn the_outcome_moves_closer_to_the_byline_but_not_to_an_open_request() {
        let mut t = checked(&[("failed", false)]);
        let insets = |t: &WorkCache, request| outcome_insets(&blocks(t, &View { request: Some(request), ..Default::default() }));
        assert_eq!([insets(&t, false), insets(&t, true)], [(4., 0.), (16., 0.)]);
        t.page.as_mut().unwrap().handin.as_mut().unwrap().checks.clear();
        t.changes = Some(WorkChanges::default());
        assert_eq!(insets(&t, false), (4., 8.));
    }

    #[test]
    fn a_suggested_memory_sits_under_the_comment_it_came_from() {
        let mut t = task("working");
        t.comments = ["Always keep guests", "Older"].map(|text| WorkComment { id: text.into(), text: text.into(), ..Default::default() }).to_vec();
        let memory = |quote: &str| WorkMemory { id: quote.into(), quote: quote.into(), ..Default::default() };
        t.page.as_mut().unwrap().memory = vec![memory("Older"), memory("gone")];
        let shown = blocks(&t, &View::default());
        let at = shown.iter().position(|b| matches!(b, Block::Comment(1, _))).unwrap();
        assert_eq!((&shown[at + 1], &shown[at + 3]), (&Block::Memory(0), &Block::Memory(1)));
        let taken = View { remembered: vec![t.page.as_mut().unwrap().memory.remove(0)], ..Default::default() };
        assert_eq!(blocks(&t, &taken)[at + 1], Block::Remembered(0));
    }

    #[test]
    fn a_section_with_nothing_in_it_is_left_out() {
        assert!(!blocks(&task("review"), &View::default()).iter().any(|b| matches!(b, Block::Section(_))));
    }

    #[test]
    fn a_hand_in_from_before_the_work_went_on_says_it_is_the_last() {
        let mut t = task("working");
        t.page.as_mut().unwrap().handin = Some(WorkHandin { round: 1, ..Default::default() });
        assert!(blocks(&t, &View::default()).contains(&Block::LastHandin));
        t.page.as_mut().unwrap().row.state = "review".into();
        assert!(!blocks(&t, &View::default()).contains(&Block::LastHandin));
    }

    #[test]
    fn a_review_opens_its_first_file_and_one_file_at_a_time() {
        let mut t = with_files(task("review"), "tree");
        t.page.as_mut().unwrap().handin = Some(WorkHandin::default());
        let diffs = |v: &View| blocks(&t, v).into_iter().filter_map(|b| if let Block::Diff(k) = b { Some(k.path) } else { None }).collect::<Vec<_>>();
        assert_eq!(diffs(&View::default()), ["a.rs"]);
        assert_eq!(diffs(&View { file: Some(file_key(&t, 0, "b.rs", false)), ..Default::default() }), ["b.rs"]);
        assert_eq!(diffs(&View { file: Some(None), ..Default::default() }), Vec::<String>::new());
    }

    #[test]
    fn a_diff_that_is_gone_keeps_its_file_names() {
        let shown = blocks(&with_files(task("review"), "saved"), &View::default());
        assert!(shown.contains(&Block::ChangesNote(DIFF_GONE)));
        assert!(shown.contains(&Block::File(0, 1)) && !shown.iter().any(|b| matches!(b, Block::Diff(_))));
    }

    #[test]
    fn activity_reads_oldest_first_under_its_older_page() {
        let mut t = task("working");
        t.events = ["new", "old"].map(|id| WorkEvent { id: id.into(), ..Default::default() }).to_vec();
        t.events_cursor = Some("c".into());
        let shown = blocks(&t, &View::default());
        let at = shown.iter().position(|b| *b == Block::Section(Section::Activity)).unwrap();
        assert_eq!(shown[at + 1..at + 4], [Block::Older(Part::Activity), Block::Event(1, "old".into()), Block::Event(0, "new".into())]);
    }

    fn sent_back(id: &str, round: u32, notes: usize) -> WorkComment {
        WorkComment { id: id.into(), kind: "sendback".into(), round, notes: vec![Default::default(); notes], ..Default::default() }
    }

    #[test]
    fn feedback_that_hit_trouble_stands_right_after_the_reason_and_stays_once_retried() {
        let mut t = task("needs");
        let page = t.page.as_mut().unwrap();
        (page.row.round, page.row.reason) = (3, "branch_gone".into());
        page.handin = Some(WorkHandin { round: 2, ..Default::default() });
        // Only notes went with it: nothing was written over them.
        t.comments = vec![WorkComment { id: "later".into(), kind: "comment".into(), ..Default::default() }, sent_back("c2", 2, 2), sent_back("c1", 1, 0)];
        let shown = blocks(&t, &View::default());
        let at = shown.iter().position(|b| *b == Block::Trouble).unwrap();
        let mine = [Block::Feedback(1, "c2".into()), Block::FeedbackNote(1, 0), Block::FeedbackNote(1, 1)];
        assert_eq!(shown[at + 1..at + 4], mine);
        assert_eq!(shown[at + 4..at + 6], [Block::FeedbackResent, Block::LastHandin]);
        t.page.as_mut().unwrap().row.state = "working".into();
        let shown = blocks(&t, &View::default());
        let at = shown.iter().position(|b| *b == Block::Live).unwrap();
        assert_eq!(shown[at + 1..at + 4], mine);
        assert!(!shown.contains(&Block::FeedbackResent));
    }

    #[test]
    fn feedback_not_read_yet_is_looked_for_and_a_first_start_has_none() {
        let mut t = task("needs");
        t.page.as_mut().unwrap().row.reason = "start_failed".into();
        t.comments_cursor = Some("c".into());
        let waits = |t: &WorkCache| blocks(t, &View::default()).contains(&Block::FeedbackWait);
        assert!(!waits(&t));
        t.page.as_mut().unwrap().row.round = 2;
        assert!(waits(&t));
        t.failed.insert(Part::Comments, Default::default());
        assert!(!waits(&t) && blocks(&t, &View::default()).contains(&Block::FeedbackFailed));
    }

    #[test]
    fn unsent_feedback_shows_only_where_it_can_not_be_sent() {
        let mut t = task("review");
        let v = View { unsent: true, unsent_notes: 1, ..Default::default() };
        assert!(blocks(&t, &v).contains(&Block::UnsentNote(0)));
        t.page.as_mut().unwrap().actions = vec!["sendback".into()];
        assert!(!blocks(&t, &v).contains(&Block::Unsent));
    }

    #[test]
    fn an_earlier_round_never_shows_another_rounds_hand_in() {
        let mut t = task("review");
        let page = t.page.as_mut().unwrap();
        (page.row.round, page.handin) = (3, Some(WorkHandin { round: 3, ..Default::default() }));
        t.round = 1;
        let last = |t: &WorkCache, reading| blocks(t, &View { reading, ..Default::default() }).into_iter().rev().nth(1).unwrap();
        assert_eq!([true, false].map(|r| last(&t, r)), [Block::NoRound(true), Block::NoRound(false)]);
        t.page.as_mut().unwrap().handin.as_mut().unwrap().round = 1;
        assert!(blocks(&t, &View::default()).contains(&Block::Outcome));
    }
}
