use super::Item;
use crate::github::{Gate, Mergeable, Outcome, PrState, Review};
use std::collections::HashSet;
use std::mem::discriminant;

const DAY: u64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Debug, PartialEq)]
pub enum Who {
    Me,
    Bot,
    Login(String),
}

/// How long ago a PR last moved, in days.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Age {
    Within(u32),
    Over(u32),
}

/// Lines added and removed together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Under(u32),
    Over(u32),
}

/// What GitHub's search has no word for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Only {
    NeedsYou,
    Ready,
    Conflicts,
    Session,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
    State(PrState),
    Draft,
    Author(Who),
    Asked,
    Checks(Outcome),
    Review(Review),
    Repo(String),
    Owner(String),
    Label(String),
    Updated(Age),
    Size(Size),
    Only(Only),
    Title(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Term {
    pub filter: Filter,
    pub not: bool,
}

impl From<Filter> for Term {
    fn from(filter: Filter) -> Self {
        Term { filter, not: false }
    }
}

/// What a filter reads besides the PR.
pub struct Context<'a> {
    /// Unix milliseconds.
    pub now: u64,
    /// The URLs of the PRs a session works on.
    pub sessions: &'a HashSet<String>,
}

/// A list the page opens on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum View {
    #[default]
    NeedsYou,
    Mine,
    ToReview,
    AllOpen,
    Merged,
}

impl View {
    pub const ALL: [View; 5] = [View::NeedsYou, View::Mine, View::ToReview, View::AllOpen, View::Merged];

    pub fn name(self) -> &'static str {
        match self {
            View::NeedsYou => "Needs you",
            View::Mine => "Mine",
            View::ToReview => "To review",
            View::AllOpen => "All open",
            View::Merged => "Merged",
        }
    }

    pub fn terms(self) -> Vec<Term> {
        let open = Filter::State(PrState::Open);
        match self {
            View::NeedsYou => vec![Filter::Only(Only::NeedsYou).into()],
            View::Mine => vec![open.into(), Filter::Author(Who::Me).into()],
            View::ToReview => vec![open.into(), Filter::Asked.into()],
            View::AllOpen => vec![open.into()],
            View::Merged => vec![Filter::State(PrState::Merged).into()],
        }
    }
}

fn plural(n: u32, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

impl Filter {
    /// What a chip calls the filter's kind.
    pub fn name(&self) -> &'static str {
        match self {
            Filter::State(_) => "State",
            Filter::Draft => "Draft",
            Filter::Author(_) => "Author",
            Filter::Asked => "Review requested from",
            Filter::Checks(_) => "Checks",
            Filter::Review(_) => "Review",
            Filter::Repo(_) => "Repository",
            Filter::Owner(_) => "Owner",
            Filter::Label(_) => "Label",
            Filter::Updated(_) => "Updated",
            Filter::Size(_) => "Size",
            Filter::Only(_) => "Only",
            Filter::Title(_) => "Title has",
        }
    }

    pub fn value(&self) -> String {
        match self {
            Filter::State(PrState::Open) => "open".into(),
            Filter::State(PrState::Merged) => "merged".into(),
            Filter::State(PrState::Closed) => "closed".into(),
            Filter::Draft => "yes".into(),
            Filter::Author(Who::Me) | Filter::Asked => "me".into(),
            Filter::Author(Who::Bot) => "a bot".into(),
            Filter::Checks(Outcome::Failed) => "failing".into(),
            Filter::Checks(Outcome::Pending) => "in progress".into(),
            Filter::Checks(_) => "passing".into(),
            Filter::Review(Review::None) => "none yet".into(),
            Filter::Review(Review::Required) => "required".into(),
            Filter::Review(Review::Approved) => "approved".into(),
            Filter::Review(Review::ChangesRequested) => "changes requested".into(),
            Filter::Updated(Age::Within(1)) => "today".into(),
            Filter::Updated(Age::Within(days)) => format!("in the last {}", plural(*days, "day")),
            Filter::Updated(Age::Over(days)) => format!("over {} ago", plural(*days, "day")),
            Filter::Size(Size::Under(lines)) => format!("under {}", plural(*lines, "line")),
            Filter::Size(Size::Over(lines)) => format!("over {}", plural(*lines, "line")),
            Filter::Only(Only::NeedsYou) => "what needs you".into(),
            Filter::Only(Only::Ready) => "ready to merge".into(),
            Filter::Only(Only::Conflicts) => "with conflicts".into(),
            Filter::Only(Only::Session) => "with a session".into(),
            Filter::Author(Who::Login(v)) | Filter::Repo(v) | Filter::Owner(v) | Filter::Label(v) | Filter::Title(v) => v.clone(),
        }
    }

    /// Several of these widen the list rather than emptying it: a PR has one repository.
    fn widens(&self) -> bool {
        matches!(self, Filter::Repo(_) | Filter::Owner(_))
    }

    fn holds(&self, i: &Item, cx: &Context) -> bool {
        match self {
            Filter::State(s) => i.state == *s,
            Filter::Draft => i.draft,
            Filter::Author(Who::Me) => i.mine(),
            Filter::Author(Who::Bot) => i.bot,
            Filter::Author(Who::Login(login)) => i.author.eq_ignore_ascii_case(login),
            Filter::Asked => i.state == PrState::Open && i.asked,
            Filter::Checks(o) => outcome(i) == Some(*o),
            Filter::Review(r) => i.review == *r,
            Filter::Repo(repo) => i.repo.eq_ignore_ascii_case(repo),
            Filter::Owner(owner) => i.repo.split('/').next().is_some_and(|o| o.eq_ignore_ascii_case(owner)),
            Filter::Label(label) => i.labels.iter().any(|l| l.eq_ignore_ascii_case(label)),
            Filter::Updated(age) => {
                let since = cx.now.saturating_sub(i.updated);
                match age {
                    Age::Within(days) => since <= u64::from(*days) * DAY,
                    Age::Over(days) => since > u64::from(*days) * DAY,
                }
            }
            Filter::Size(size) => {
                let lines = i.additions.saturating_add(i.deletions);
                match size {
                    Size::Under(n) => lines < *n,
                    Size::Over(n) => lines > *n,
                }
            }
            Filter::Only(Only::NeedsYou) => i.need().is_some(),
            Filter::Only(Only::Ready) => i.gate() == Gate::Ready,
            Filter::Only(Only::Conflicts) => i.mergeable == Mergeable::Conflicting,
            Filter::Only(Only::Session) => cx.sessions.contains(&i.url),
            Filter::Title(words) => {
                let text = format!("{} {} #{}", i.title, i.repo, i.number).to_lowercase();
                words.to_lowercase().split_whitespace().all(|w| text.contains(w))
            }
        }
    }

    fn parse(word: &str) -> Option<Filter> {
        let (key, value) = word.split_once(':')?;
        let value = value.trim_matches('"');
        let bounded = |v: &str| -> Option<(bool, u32)> {
            let (under, n) = v.strip_prefix('<').map(|n| (true, n)).or_else(|| v.strip_prefix('>').map(|n| (false, n)))?;
            Some((under, n.parse().ok()?))
        };
        Some(match (key, value) {
            (_, "") => return None,
            ("is", "open") => Filter::State(PrState::Open),
            ("is", "merged") => Filter::State(PrState::Merged),
            ("is", "closed") => Filter::State(PrState::Closed),
            ("is", "draft") | ("draft", "true") => Filter::Draft,
            ("author", "@me") => Filter::Author(Who::Me),
            ("author", "bot") => Filter::Author(Who::Bot),
            ("author", login) => Filter::Author(Who::Login(login.into())),
            ("review-requested", "@me") => Filter::Asked,
            ("status", "failure") => Filter::Checks(Outcome::Failed),
            ("status", "pending") => Filter::Checks(Outcome::Pending),
            ("status", "success") => Filter::Checks(Outcome::Passed),
            ("review", "none") => Filter::Review(Review::None),
            ("review", "required") => Filter::Review(Review::Required),
            ("review", "approved") => Filter::Review(Review::Approved),
            ("review", "changes_requested") => Filter::Review(Review::ChangesRequested),
            ("repo", repo) if repo.contains('/') => Filter::Repo(repo.into()),
            ("org", owner) => Filter::Owner(owner.into()),
            ("label", label) => Filter::Label(label.into()),
            ("updated", v) => {
                let (within, days) = bounded(v.strip_suffix('d')?)?;
                Filter::Updated(if within { Age::Within(days) } else { Age::Over(days) })
            }
            ("size", v) => {
                let (under, lines) = bounded(v)?;
                Filter::Size(if under { Size::Under(lines) } else { Size::Over(lines) })
            }
            ("only", "needs-me") => Filter::Only(Only::NeedsYou),
            ("only", "ready") => Filter::Only(Only::Ready),
            ("only", "conflicts") => Filter::Only(Only::Conflicts),
            ("only", "session") => Filter::Only(Only::Session),
            ("title", words) => Filter::Title(words.into()),
            _ => return None,
        })
    }
}

/// Where the PR's checks stand together; `None` without any.
fn outcome(i: &Item) -> Option<Outcome> {
    match i.checks {
        c if c.failed > 0 => Some(Outcome::Failed),
        c if c.pending > 0 => Some(Outcome::Pending),
        c if c.passed > 0 => Some(Outcome::Passed),
        _ => None,
    }
}

/// Every term must hold, except that repositories or owners named side by side each let theirs in.
pub fn matches(i: &Item, terms: &[Term], cx: &Context) -> bool {
    let widening = |t: &&Term| t.filter.widens() && !t.not;
    terms.iter().filter(|t| !widening(t)).all(|t| t.filter.holds(i, cx) != t.not)
        && terms.iter().filter(widening).all(|t| {
            let mut same = terms.iter().filter(widening).filter(|o| discriminant(&o.filter) == discriminant(&t.filter));
            same.any(|o| o.filter.holds(i, cx))
        })
}

fn has(terms: &[Term], filter: &Filter) -> bool {
    terms.iter().any(|t| !t.not && t.filter == *filter)
}

/// Whether the filter menu checks `filter`: a draft is open too, but Draft is the one picked.
pub fn ticked(terms: &[Term], filter: &Filter) -> bool {
    has(terms, filter) && !(matches!(filter, Filter::State(_)) && has(terms, &Filter::Draft))
}

/// `terms` once `filter` is picked, or let go of when it was. What can't hold beside it goes.
pub fn toggle(terms: &[Term], filter: Filter) -> Vec<Term> {
    let on = ticked(terms, &filter);
    let live = |f: &Filter| matches!(f, Filter::Only(o) if *o != Only::Session);
    let mut kept: Vec<Term> = terms.iter().filter(|t| t.filter != filter).cloned().collect();
    if matches!(filter, Filter::State(_) | Filter::Draft) {
        let open = filter == Filter::State(PrState::Open);
        kept.retain(|t| match &t.filter {
            Filter::State(_) => false,
            Filter::Draft => t.not && filter != Filter::Draft,
            f => on || open || !live(f),
        });
        if !on {
            let state = if filter == Filter::Draft { vec![Filter::State(PrState::Open), filter] } else { vec![filter] };
            kept.splice(0..0, state.into_iter().map(Term::from));
        }
    } else if !on {
        if live(&filter) {
            kept.retain(|t| !matches!(t.filter, Filter::State(PrState::Merged | PrState::Closed)) && (t.filter != Filter::Draft || t.not));
        }
        if !filter.widens() && !matches!(filter, Filter::Only(_)) {
            kept.retain(|t| discriminant(&t.filter) != discriminant(&filter));
        }
        kept.push(filter.into());
    }
    kept
}

/// Reads filters written as GitHub's search writes them, `-` before one that must not hold; `None` when any word is something else.
pub fn parse_terms(text: &str) -> Option<Vec<Term>> {
    let mut words: Vec<String> = vec![String::new()];
    let mut quoted = false;
    for c in text.trim().trim_matches('`').chars() {
        if c == '"' {
            quoted = !quoted;
        }
        match words.last_mut() {
            Some(word) if quoted || !c.is_whitespace() => word.push(c),
            _ => words.push(String::new()),
        }
    }
    let terms: Option<Vec<Term>> = words
        .iter()
        .filter(|w| !w.is_empty() && *w != "is:pr")
        .map(|w| {
            let (not, word) = w.strip_prefix('-').map_or((false, w.as_str()), |rest| (true, rest));
            Some(Term { filter: Filter::parse(word)?, not })
        })
        .collect();
    terms.filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::Checks;

    fn item(repo: &str) -> Item {
        Item { repo: repo.into(), account: "me".into(), author: "me".into(), mergeable: Mergeable::Clean, ..Item::default() }
    }

    fn holds(i: &Item, words: &str) -> bool {
        matches(i, &parse_terms(words).unwrap(), &Context { now: 10 * DAY, sessions: &HashSet::new() })
    }

    #[test]
    fn repositories_side_by_side_widen_the_list_and_other_filters_narrow_it() {
        let app = item("acme/app");
        assert!(holds(&app, "repo:acme/web repo:acme/app"));
        assert!(!holds(&app, "repo:acme/web repo:acme/api"));
        assert!(!holds(&app, "repo:acme/app org:other"));
        assert!(!holds(&app, "-repo:acme/app"));
        assert!(!holds(&app, "repo:acme/app author:rina"));
    }

    #[test]
    fn age_and_size_split_at_their_bound() {
        let i = Item { updated: 3 * DAY, additions: 60, deletions: 40, ..item("a/b") };
        assert!(holds(&i, "updated:<7d") && !holds(&i, "updated:>7d"));
        assert!(!holds(&i, "updated:<6d") && holds(&i, "updated:>6d"));
        assert!(!holds(&i, "size:<100") && !holds(&i, "size:>100"));
        assert!(holds(&i, "size:<101") && holds(&i, "size:>99"));
    }

    #[test]
    fn a_title_search_wants_every_word_in_any_case_and_finds_numbers_and_repos() {
        let i = Item { title: "Keep the Cart after sign-in".into(), number: 4817, ..item("northwind/storefront") };
        assert!(holds(&i, "title:\"cart keep\"") && holds(&i, "title:#4817") && holds(&i, "title:STOREFRONT"));
        assert!(!holds(&i, "title:\"cart checkout\""));
    }

    #[test]
    fn a_pr_without_checks_is_neither_passing_nor_failing() {
        let none = item("a/b");
        assert!(!holds(&none, "status:success") && !holds(&none, "status:failure") && holds(&none, "-status:failure"));
        let mixed = Item { checks: Checks { passed: 3, failed: 1, pending: 1 }, ..none };
        assert!(holds(&mixed, "status:failure") && !holds(&mixed, "status:pending"));
    }

    #[test]
    fn every_word_the_agent_may_answer_with_is_its_own_filter() {
        let words = "is:open is:merged is:closed draft:true author:@me author:bot author:rina review-requested:@me status:failure status:pending status:success review:none review:required review:approved review:changes_requested repo:a/b org:a label:\"good first issue\" updated:<7d updated:>30d size:<100 size:>500 only:needs-me only:ready only:conflicts only:session title:\"two words\"";
        let said: Vec<_> = parse_terms(words).unwrap().iter().map(|t| format!("{} {}", t.filter.name(), t.filter.value())).collect();
        let want = "State open|State merged|State closed|Draft yes|Author me|Author a bot|Author rina|Review requested from me|Checks failing|Checks in progress|Checks passing|Review none yet|Review required|Review approved|Review changes requested|Repository a/b|Owner a|Label good first issue|Updated in the last 7 days|Updated over 30 days ago|Size under 100 lines|Size over 500 lines|Only what needs you|Only ready to merge|Only with conflicts|Only with a session|Title has two words";
        assert_eq!(said.join("|"), want);
    }

    #[test]
    fn an_answer_with_any_other_word_in_it_is_refused() {
        assert_eq!(
            parse_terms("`is:pr is:open -author:bot`"),
            Some(vec![Filter::State(PrState::Open).into(), Term { filter: Filter::Author(Who::Bot), not: true }])
        );
        for bad in ["", "Here you go: is:open", "is:open banana:1", "repo:app", "updated:<week", "size:100", "label:"] {
            assert_eq!(parse_terms(bad), None, "{bad}");
        }
    }

    #[test]
    fn picking_a_state_replaces_the_one_before_and_drops_what_only_open_prs_can_be() {
        let ready = toggle(&View::AllOpen.terms(), Filter::Only(Only::Ready));
        assert_eq!(ready.len(), 2);
        assert_eq!(toggle(&ready, Filter::State(PrState::Merged)), View::Merged.terms());
        assert_eq!(toggle(&View::Merged.terms(), Filter::Only(Only::Ready)), [Filter::Only(Only::Ready).into()]);
    }

    #[test]
    fn draft_keeps_the_pr_open_but_is_the_one_shown_picked() {
        let drafts = toggle(&View::AllOpen.terms(), Filter::Draft);
        assert_eq!(drafts, [Filter::State(PrState::Open).into(), Filter::Draft.into()]);
        assert!(ticked(&drafts, &Filter::Draft) && !ticked(&drafts, &Filter::State(PrState::Open)));
        assert_eq!(toggle(&drafts, Filter::State(PrState::Open)), View::AllOpen.terms());
    }

    #[test]
    fn a_kind_with_one_answer_is_replaced_and_repositories_pile_up_and_a_second_pick_lets_go() {
        let rina = toggle(&[], Filter::Author(Who::Login("rina".into())));
        assert_eq!(toggle(&rina, Filter::Author(Who::Me)), [Filter::Author(Who::Me).into()]);
        let two = toggle(&toggle(&[], Filter::Repo("a/b".into())), Filter::Repo("a/c".into()));
        assert_eq!(two.len(), 2);
        assert_eq!(toggle(&two, Filter::Repo("a/b".into())), [Filter::Repo("a/c".into()).into()]);
    }

    #[test]
    fn every_view_but_merged_leaves_closed_prs_out() {
        let closed = Item { state: PrState::Merged, asked: true, ..item("a/b") };
        let cx = Context { now: 0, sessions: &HashSet::new() };
        let shows: Vec<View> = View::ALL.into_iter().filter(|v| matches(&closed, &v.terms(), &cx)).collect();
        assert_eq!(shows, [View::Merged]);
    }
}
