use super::Item;
use crate::github::{author, count, list, mergeable, runs, stamp, state, str, tally, verdict};
use serde_json::Value;
use std::collections::HashSet;

/// How many PRs a search reads, the latest active ones.
const PAGE: usize = 50;

const QUERY: &str = "query($q:String!,$n:Int!){search(query:$q,type:ISSUE,first:$n){issueCount nodes{... on PullRequest{url number title isDraft state createdAt updatedAt additions deletions changedFiles baseRefName headRefName mergeable mergeStateStatus reviewDecision author{__typename login} repository{nameWithOwner} labels(first:20){nodes{name}} commits(last:1){nodes{commit{statusCheckRollup{contexts(first:100){nodes{__typename ... on CheckRun{name status conclusion startedAt detailsUrl checkSuite{workflowRun{workflow{name}}}} ... on StatusContext{context state targetUrl}}}}}}}}}}}";

/// What an account's list is made of: open PRs it's involved in, those waiting for its review, which `involves` leaves out when
/// a team was asked, and closed ones.
pub const SEARCHES: [&str; 3] = [
    "is:pr archived:false is:open involves:@me sort:updated-desc",
    "is:pr archived:false is:open review-requested:@me sort:updated-desc",
    "is:pr archived:false is:closed involves:@me sort:updated-desc",
];

pub fn search_argv(search: &str) -> Vec<String> {
    let (q, n, query) = (format!("q={search}"), format!("n={PAGE}"), format!("query={QUERY}"));
    ["gh", "api", "graphql", "-f", &q, "-F", &n, "-f", &query].map(String::from).to_vec()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub items: Vec<Item>,
    /// GitHub has more than a search reads.
    pub more_open: bool,
    pub more_closed: bool,
}

/// Reads what the [`SEARCHES`] printed for `account`, in their order; `None` when one isn't an answer.
pub fn read(account: &str, [involved, asked, closed]: [&str; 3]) -> Option<Found> {
    let (involved, more_involved) = page(account, involved)?;
    let (mut items, more_asked) = page(account, asked)?;
    let (closed, more_closed) = page(account, closed)?;
    items.iter_mut().for_each(|i| i.asked = true);
    let waiting: HashSet<String> = items.iter().map(|i| i.url.clone()).collect();
    items.extend(involved.into_iter().filter(|i| !waiting.contains(&i.url)));
    items.extend(closed);
    Some(Found { items, more_open: more_involved || more_asked, more_closed })
}

fn page(account: &str, json: &str) -> Option<(Vec<Item>, bool)> {
    let v: Value = serde_json::from_str(json).ok()?;
    let found = &v["data"]["search"];
    let items: Vec<Item> = found["nodes"].as_array()?.iter().filter_map(|n| item(account, n)).collect();
    Some((items, found["issueCount"].as_u64()? > PAGE as u64))
}

fn item(account: &str, n: &Value) -> Option<Item> {
    let contexts = &n["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"]["nodes"];
    // As `gh pr view` spells them, so a check run twice counts once here too.
    let rollup: Vec<Value> = list(contexts)
        .cloned()
        .map(|mut c| {
            c["workflowName"] = c["checkSuite"]["workflowRun"]["workflow"]["name"].clone();
            c
        })
        .collect();
    Some(Item {
        url: n["url"].as_str()?.to_string(),
        repo: n["repository"]["nameWithOwner"].as_str()?.to_string(),
        number: u32::try_from(n["number"].as_u64()?).ok()?,
        title: str(&n["title"]),
        author: author(&n["author"]),
        bot: n["author"]["__typename"].as_str() == Some("Bot"),
        account: account.to_string(),
        asked: false,
        state: state(n["state"].as_str()?),
        draft: n["isDraft"].as_bool().unwrap_or(false),
        opened: stamp(&n["createdAt"]),
        updated: stamp(&n["updatedAt"]),
        files: count(&n["changedFiles"]),
        additions: count(&n["additions"]),
        deletions: count(&n["deletions"]),
        labels: list(&n["labels"]["nodes"]).map(|l| str(&l["name"])).collect(),
        checks: tally(&runs(&Value::Array(rollup))),
        review: verdict(n["reviewDecision"].as_str().unwrap_or("")),
        mergeable: mergeable(&n["mergeable"]),
        blocked: n["mergeStateStatus"].as_str() == Some("BLOCKED"),
        base: str(&n["baseRefName"]),
        branch: str(&n["headRefName"]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::{Checks, Mergeable, PrState, Review};

    const EMPTY: &str = r#"{"data":{"search":{"issueCount":0,"nodes":[]}}}"#;

    fn answer(count: usize, numbers: &[u32]) -> String {
        let nodes: Vec<String> = numbers
            .iter()
            .map(|n| {
                format!(
                    r#"{{"url":"https://github.com/acme/app/pull/{n}","number":{n},"title":"PR {n}","isDraft":false,"state":"OPEN","updatedAt":"2026-12-01T00:00:00Z","author":{{"__typename":"User","login":"rina"}},"repository":{{"nameWithOwner":"acme/app"}},"reviewDecision":"REVIEW_REQUIRED","mergeable":"MERGEABLE","mergeStateStatus":"BLOCKED","labels":{{"nodes":[{{"name":"bug"}}]}},"commits":{{"nodes":[{{"commit":{{"statusCheckRollup":{{"contexts":{{"nodes":[
                    {{"__typename":"CheckRun","name":"test","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"https://github.com/acme/app/actions/runs/1/job/1","checkSuite":{{"workflowRun":{{"workflow":{{"name":"CI"}}}}}}}},
                    {{"__typename":"CheckRun","name":"test","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":"https://github.com/acme/app/actions/runs/2/job/2","checkSuite":{{"workflowRun":{{"workflow":{{"name":"CI"}}}}}}}},
                    {{"__typename":"CheckRun","name":"test","status":"IN_PROGRESS","conclusion":null,"checkSuite":{{"workflowRun":{{"workflow":{{"name":"Nightly"}}}}}}}}]}}}}}}}}]}}}}"#
                )
            })
            .collect();
        format!(r#"{{"data":{{"search":{{"issueCount":{count},"nodes":[{}]}}}}}}"#, nodes.join(","))
    }

    #[test]
    fn a_pr_in_both_open_searches_shows_once_as_waiting_for_my_review() {
        let found = read("me", [&answer(2, &[1, 2]), &answer(1, &[2]), EMPTY]).unwrap();
        let seen: Vec<_> = found.items.iter().map(|i| (i.number, i.asked)).collect();
        assert_eq!(seen, [(2, true), (1, false)]);
        assert!(!found.more_open && !found.more_closed);
    }

    #[test]
    fn a_re_run_check_counts_only_its_latest_run_within_its_workflow() {
        let found = read("me", [&answer(1, &[1]), EMPTY, EMPTY]).unwrap();
        let i = &found.items[0];
        assert_eq!(i.checks, Checks { passed: 1, failed: 0, pending: 1 });
        assert_eq!((i.review, i.mergeable, i.blocked, i.state), (Review::Required, Mergeable::Clean, true, PrState::Open));
        assert_eq!((i.labels.as_slice(), i.repo_name()), (&["bug".to_string()][..], "app"));
    }

    #[test]
    fn more_than_a_page_is_told_apart_and_a_pr_without_checks_or_an_author_still_reads() {
        assert!(!read("me", [&answer(50, &[1]), EMPTY, EMPTY]).unwrap().more_open);
        assert!(read("me", [EMPTY, &answer(51, &[1]), EMPTY]).unwrap().more_open);
        assert!(read("me", [EMPTY, EMPTY, &answer(51, &[1])]).unwrap().more_closed);
        let bare = r#"{"data":{"search":{"issueCount":1,"nodes":[{"url":"u","number":1,"state":"MERGED","author":null,"repository":{"nameWithOwner":"a/b"},"commits":{"nodes":[{"commit":{"statusCheckRollup":null}}]}},{}]}}}"#;
        let found = read("me", [EMPTY, EMPTY, bare]).unwrap();
        assert_eq!(found.items.len(), 1);
        assert_eq!((found.items[0].author.as_str(), found.items[0].checks), ("ghost", Checks::default()));
    }

    #[test]
    fn an_error_in_any_search_is_no_answer() {
        assert_eq!(read("me", [EMPTY, r#"{"errors":[{"message":"rate limited"}]}"#, EMPTY]), None);
        assert_eq!(read("me", ["", EMPTY, EMPTY]), None);
    }
}
