//! The pull requests an account opened, was asked to review or took part in, across every repository: what each asks of
//! them, and the filters that narrow the list.

mod filter;
mod search;

pub use filter::{Age, Context, Filter, Only, Size, Term, View, Who, matches, parse_terms, ticked, toggle};
pub use search::{Found, SEARCHES, read, search_argv};

use crate::github::{self, Checks, Gate, Mergeable, Pr, PrState, Review};

/// A PR as `account` sees it, without what only its own page shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub url: String,
    /// `owner/name`.
    pub repo: String,
    pub number: u32,
    pub title: String,
    pub author: String,
    pub bot: bool,
    /// The login whose search found it.
    pub account: String,
    /// `account`'s review is asked for, by name or through a team.
    pub asked: bool,
    pub state: PrState,
    pub draft: bool,
    /// Unix milliseconds, as `updated` is.
    pub opened: u64,
    pub updated: u64,
    pub files: u32,
    pub additions: u32,
    pub deletions: u32,
    pub labels: Vec<String>,
    pub checks: Checks,
    pub review: Review,
    pub mergeable: Mergeable,
    pub blocked: bool,
    pub base: String,
    pub branch: String,
}

/// What a PR's row says about it, first what it asks of the account.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Standing {
    ReviewRequested,
    ChecksFailed { mine: bool },
    ChangesRequested { mine: bool },
    Conflicts,
    Ready,
    Merged,
    Closed,
    Draft,
    ChecksRunning,
    Approved,
    Waiting,
}

impl Item {
    pub fn mine(&self) -> bool {
        self.author == self.account
    }

    pub fn gate(&self) -> Gate {
        github::gate(self.state, self.draft, self.mergeable, self.checks, self.review, self.blocked)
    }

    /// The repository without its owner.
    pub fn repo_name(&self) -> &str {
        self.repo.rsplit('/').next().unwrap_or_default()
    }

    /// What the PR asks of the account now; `None` when it's someone else's turn.
    pub fn need(&self) -> Option<Standing> {
        if self.state != PrState::Open || self.draft {
            return None;
        }
        if self.asked {
            return Some(Standing::ReviewRequested);
        }
        if !self.mine() {
            return None;
        }
        match () {
            _ if self.checks.failed > 0 => Some(Standing::ChecksFailed { mine: true }),
            _ if self.review == Review::ChangesRequested => Some(Standing::ChangesRequested { mine: true }),
            _ if self.mergeable == Mergeable::Conflicting => Some(Standing::Conflicts),
            _ => (self.gate() == Gate::Ready).then_some(Standing::Ready),
        }
    }

    pub fn standing(&self) -> Standing {
        match self.state {
            PrState::Merged => return Standing::Merged,
            PrState::Closed => return Standing::Closed,
            PrState::Open if self.draft => return Standing::Draft,
            PrState::Open => {}
        }
        self.need().unwrap_or(match () {
            _ if self.checks.failed > 0 => Standing::ChecksFailed { mine: false },
            _ if self.checks.pending > 0 => Standing::ChecksRunning,
            _ if self.review == Review::ChangesRequested => Standing::ChangesRequested { mine: false },
            _ if self.review == Review::Approved => Standing::Approved,
            _ => Standing::Waiting,
        })
    }

    /// Takes over what the PR's own page just read, so its row can't say otherwise.
    pub fn refresh(&mut self, pr: &Pr) {
        self.title.clone_from(&pr.title);
        (self.state, self.draft, self.checks, self.review) = (pr.state, pr.draft, pr.checks, pr.review);
        (self.mergeable, self.blocked) = (pr.mergeable, pr.blocked);
        (self.additions, self.deletions) = (pr.additions, pr.deletions);
        self.asked &= pr.team_requested || pr.requested.contains(&self.account);
    }
}

/// The title without a conventional commit's type, which the list has no room for.
pub fn plain_title(title: &str) -> &str {
    const TYPES: [&str; 11] = ["build", "chore", "ci", "docs", "feat", "fix", "perf", "refactor", "revert", "style", "test"];
    let Some((head, rest)) = title.split_once(": ") else { return title };
    let kind = head.trim_end_matches('!');
    let kind = kind.split_once('(').filter(|(_, scope)| scope.ends_with(')')).map_or(kind, |(kind, _)| kind);
    if TYPES.contains(&kind) && !rest.trim().is_empty() { rest.trim_start() } else { title }
}

/// The PRs `in_scope` accounts see, newest activity first and each once: as its author sees it, else as someone asked to review it.
pub fn merged(items: &[Item], in_scope: impl Fn(&str) -> bool) -> Vec<&Item> {
    let mut all: Vec<&Item> = items.iter().filter(|i| in_scope(&i.account)).collect();
    all.sort_by_key(|i| (&i.url, !i.mine(), !i.asked));
    all.dedup_by(|b, a| a.url == b.url);
    all.sort_by_key(|i| std::cmp::Reverse(i.updated));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> Item {
        Item {
            url: "https://github.com/acme/app/pull/1".into(),
            repo: "acme/app".into(),
            author: "me".into(),
            account: "me".into(),
            mergeable: Mergeable::Clean,
            ..Item::default()
        }
    }

    #[test]
    fn a_requested_review_comes_before_what_ails_the_pr() {
        let asked = Item { author: "rina".into(), asked: true, checks: Checks { failed: 2, ..Checks::default() }, ..item() };
        assert_eq!(asked.need(), Some(Standing::ReviewRequested));
        assert_eq!(Item { draft: true, ..asked }.need(), None);
    }

    #[test]
    fn my_own_pr_asks_for_a_fix_then_an_answer_then_a_rebase_then_a_merge() {
        let failed = Checks { failed: 1, ..Checks::default() };
        let worst = Item { checks: failed, review: Review::ChangesRequested, mergeable: Mergeable::Conflicting, ..item() };
        assert_eq!(worst.need(), Some(Standing::ChecksFailed { mine: true }));
        let reviewed = Item { checks: Checks::default(), ..worst };
        assert_eq!(reviewed.need(), Some(Standing::ChangesRequested { mine: true }));
        let conflicting = Item { review: Review::Approved, ..reviewed };
        assert_eq!(conflicting.need(), Some(Standing::Conflicts));
        assert_eq!(Item { mergeable: Mergeable::Clean, ..conflicting }.need(), Some(Standing::Ready));
    }

    #[test]
    fn a_pr_of_mine_waiting_on_checks_a_review_or_a_branch_rule_asks_nothing() {
        assert_eq!(Item { checks: Checks { pending: 1, ..Checks::default() }, ..item() }.need(), None);
        assert_eq!(Item { review: Review::Required, ..item() }.need(), None);
        assert_eq!(Item { blocked: true, review: Review::Approved, ..item() }.need(), None);
        assert_eq!(Item { blocked: true, review: Review::Approved, ..item() }.standing(), Standing::Approved);
    }

    #[test]
    fn someone_elses_pr_shows_where_it_stands_without_asking_me() {
        let theirs = Item { author: "rina".into(), ..item() };
        assert_eq!(theirs.need(), None);
        assert_eq!(theirs.standing(), Standing::Waiting);
        assert_eq!(Item { checks: Checks { failed: 1, ..Checks::default() }, ..theirs }.standing(), Standing::ChecksFailed { mine: false });
    }

    #[test]
    fn a_row_is_ready_exactly_when_the_prs_page_can_merge_it() {
        for blocked in [false, true] {
            for review in [Review::None, Review::Required, Review::Approved] {
                for mergeable in [Mergeable::Clean, Mergeable::Unknown] {
                    let pr = Pr { review, mergeable, blocked, ..Pr::default() };
                    let mut row = item();
                    row.refresh(&pr);
                    assert_eq!(row.need() == Some(Standing::Ready), pr.gate() == Gate::Ready, "{review:?} {mergeable:?} {blocked}");
                }
            }
        }
    }

    #[test]
    fn refreshing_a_row_drops_a_review_request_that_is_no_longer_this_accounts() {
        let mut row = Item { asked: true, author: "rina".into(), ..item() };
        row.refresh(&Pr { requested: vec!["me".into(), "tom".into()], ..Pr::default() });
        assert!(row.asked);
        row.refresh(&Pr { requested: vec!["cli".into()], team_requested: true, ..Pr::default() });
        assert!(row.asked);
        row.refresh(&Pr { requested: vec!["tom".into()], ..Pr::default() });
        assert!(!row.asked);
    }

    #[test]
    fn a_title_loses_its_commit_type_but_not_other_words_before_a_colon() {
        assert_eq!(plain_title("fix: photos upload again"), "photos upload again");
        assert_eq!(plain_title("docs(web)!: answer it"), "answer it");
        assert_eq!(plain_title("Android: photos upload again"), "Android: photos upload again");
        assert_eq!(plain_title("fix: "), "fix: ");
        assert_eq!(plain_title("fix(web: a"), "fix(web: a");
    }

    #[test]
    fn a_pr_two_accounts_read_at_different_times_still_shows_once_as_its_author_does() {
        let mine = Item { updated: 1, ..item() };
        let theirs = Item { account: "work".into(), asked: true, updated: 9, ..item() };
        let between = Item { url: "https://github.com/acme/app/pull/2".into(), updated: 5, ..item() };
        assert_eq!(merged(&[mine.clone(), theirs, between.clone()], |_| true), [&between, &mine]);
    }

    #[test]
    fn a_pr_two_accounts_see_shows_once_as_its_author_does() {
        let mine = Item { updated: 1, ..item() };
        let work = Item { account: "work".into(), asked: true, ..mine.clone() };
        let newer = Item { url: "https://github.com/acme/app/pull/2".into(), updated: 5, ..item() };
        let items = [work, mine, newer];
        let shown: Vec<_> = merged(&items, |_| true).into_iter().map(|i| (i.url.rsplit('/').next().unwrap(), i.account.as_str())).collect();
        assert_eq!(shown, [("2", "me"), ("1", "me")]);
        let shown: Vec<_> = merged(&items, |a| a == "work").into_iter().map(|i| i.account.as_str()).collect();
        assert_eq!(shown, ["work"]);
    }
}
