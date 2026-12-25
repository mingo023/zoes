use super::listing::Listing;
use crate::models::capitalised;
use git::github::{Outcome, PrState, Review};
use git::triage::{Age, Filter, Only, Size, Who};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    State,
    Person,
    Repo,
    Label,
    Checks,
    Review,
    Updated,
    Size,
}

impl Kind {
    pub(super) const ALL: [Kind; 8] = [Kind::State, Kind::Person, Kind::Repo, Kind::Label, Kind::Checks, Kind::Review, Kind::Updated, Kind::Size];

    pub(super) fn name(self) -> &'static str {
        match self {
            Kind::State => "State",
            Kind::Person => "Person",
            Kind::Repo => "Repository",
            Kind::Label => "Label",
            Kind::Checks => "Checks",
            Kind::Review => "Review",
            Kind::Updated => "Updated",
            Kind::Size => "Size",
        }
    }

    pub(super) fn icon(self) -> &'static str {
        match self {
            Kind::State => "pull-request",
            Kind::Person => "people",
            Kind::Repo => "folder",
            Kind::Label => "tag",
            Kind::Checks => "circle-check",
            Kind::Review => "eye",
            Kind::Updated => "clock",
            Kind::Size => "diff-multiple",
        }
    }
}

/// What the filter menu offers under its pages.
pub(super) const QUICK: [(Only, &str, &str); 3] =
    [(Only::Ready, "Ready to merge", "merge"), (Only::Conflicts, "Has conflicts", "warning"), (Only::Session, "Has a session", "session")];

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Choice {
    Head(String),
    Pick(Filter, String),
}

fn pick(filter: Filter) -> Choice {
    let label = capitalised(&filter.value());
    Choice::Pick(filter, label)
}

/// What `kind`'s page offers, people, repositories and labels from the PRs listed.
pub(super) fn choices(kind: Kind, list: &Listing) -> Vec<Choice> {
    match kind {
        Kind::State => [Filter::State(PrState::Open), Filter::Draft, Filter::State(PrState::Merged), Filter::State(PrState::Closed)]
            .into_iter()
            .map(|f| if f == Filter::Draft { Choice::Pick(f, "Draft".into()) } else { pick(f) })
            .collect(),
        Kind::Person => {
            let people = list.values(|i| if i.bot || i.mine() { Vec::new() } else { vec![i.author.clone()] });
            [
                Choice::Pick(Filter::Author(Who::Me), "Opened by you".into()),
                Choice::Pick(Filter::Asked, "Needs your review".into()),
                Choice::Head("Opened by".into()),
            ]
            .into_iter()
            .chain(people.into_iter().map(|p| Choice::Pick(Filter::Author(Who::Login(p.clone())), p)))
            .chain([Choice::Pick(Filter::Author(Who::Bot), "Bots".into())])
            .collect()
        }
        Kind::Repo => {
            let repos = list.values(|i| vec![i.repo.clone()]);
            let mut out = Vec::new();
            for owned in repos.chunk_by(|a, b| owner(a) == owner(b)) {
                let owner = owner(&owned[0]);
                out.push(Choice::Head(owner.into()));
                if owned.len() > 1 {
                    out.push(Choice::Pick(Filter::Owner(owner.into()), "All repositories".into()));
                }
                out.extend(owned.iter().map(|r| Choice::Pick(Filter::Repo(r.clone()), r.rsplit('/').next().unwrap_or_default().into())));
            }
            out
        }
        Kind::Label => list.values(|i| i.labels.clone()).into_iter().map(|l| Choice::Pick(Filter::Label(l.clone()), l)).collect(),
        Kind::Checks => [Outcome::Failed, Outcome::Passed, Outcome::Pending].into_iter().map(|o| pick(Filter::Checks(o))).collect(),
        Kind::Review => [Review::None, Review::Required, Review::Approved, Review::ChangesRequested].into_iter().map(|r| pick(Filter::Review(r))).collect(),
        Kind::Updated => [Age::Within(1), Age::Within(7), Age::Over(7), Age::Over(30)].into_iter().map(|a| pick(Filter::Updated(a))).collect(),
        Kind::Size => [Size::Under(100), Size::Under(300), Size::Over(500)].into_iter().map(|s| pick(Filter::Size(s))).collect(),
    }
}

fn owner(repo: &str) -> &str {
    repo.split('/').next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use git::triage::{Found, Item};

    fn list(repos: &[&str]) -> Listing {
        let items = repos
            .iter()
            .enumerate()
            .map(|(i, r)| Item { url: format!("{r}/{i}"), repo: r.to_string(), author: format!("p{i}"), account: "me".into(), ..Item::default() })
            .collect();
        let mut l = Listing::new();
        l.take(vec![("me".into(), Some(Found { items, ..Found::default() }))], 0);
        l
    }

    fn labels(choices: Vec<Choice>) -> Vec<String> {
        choices
            .into_iter()
            .map(|c| match c {
                Choice::Head(h) => format!("# {h}"),
                Choice::Pick(_, label) => label,
            })
            .collect()
    }

    #[test]
    fn repositories_group_under_their_owner_which_is_offered_whole_only_with_several() {
        let got = labels(choices(Kind::Repo, &list(&["me/dots", "acme/web", "acme/app", "acme/app"])));
        assert_eq!(got, ["# acme", "All repositories", "app", "web", "# me", "dots"]);
    }

    #[test]
    fn people_are_the_authors_besides_me_and_bots() {
        let got = labels(choices(Kind::Person, &list(&["a/b", "a/c"])));
        assert_eq!(got, ["Opened by you", "Needs your review", "# Opened by", "p0", "p1", "Bots"]);
    }

    #[test]
    fn a_page_reads_as_a_menu_does() {
        assert_eq!(labels(choices(Kind::State, &list(&[]))), ["Open", "Draft", "Merged", "Closed"]);
        assert_eq!(labels(choices(Kind::Review, &list(&[]))), ["None yet", "Required", "Approved", "Changes requested"]);
        assert!(choices(Kind::Label, &list(&[])).is_empty());
    }
}
