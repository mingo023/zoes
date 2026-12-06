//! A bot a bot proposed, opened in the New bot form ([Edit] on its proposal card): the form's fields from the draft,
//! and the `draft.accept` edits the form makes of them.

use super::draft::Problem;
use agents::bots::Draft;
use serde_json::{Value, json};

/// What the form keeps of a bot draft besides its name and soul: they go back as proposed.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Proposal {
    pub draft_id: String,
    pub skills: Value,
    pub connectors: Value,
}

/// A bot draft as the form opens it: the proposal, its name and its soul (the Identity field); `None` for any other kind.
pub(crate) fn open(d: &Draft) -> Option<(Proposal, String, String)> {
    if d.kind != "bot" {
        return None;
    }
    let text = |k: &str| d.body[k].as_str().unwrap_or_default().to_string();
    let list = |k: &str| if d.body[k].is_array() { d.body[k].clone() } else { json!([]) };
    let p = Proposal { draft_id: d.id.clone(), skills: list("skills"), connectors: list("connectors") };
    Some((p, text("name"), text("soul")))
}

/// What holds a proposal back: its soul is a whole SOUL.md, not a short job, and a draft carries no GitHub identity, so
/// only the name can.
pub(crate) fn blocking(problems: Vec<Problem>) -> Vec<Problem> {
    problems.into_iter().filter(Problem::on_name).collect()
}

/// The `draft.accept` edits (W's `DraftBody`): the bot as proposed, with the name and soul the owner left in the form.
pub(crate) fn edits(p: &Proposal, name: &str, soul: &str) -> Value {
    json!({"bot": {"name": name.trim(), "soul": soul.trim(), "skills": p.skills, "connectors": p.connectors}})
}

#[cfg(test)]
mod tests {
    use super::{blocking, edits, open};
    use crate::modals::new_bot::draft::Problem;
    use agents::bots::Draft;
    use serde_json::{Value, json};

    fn proposed(kind: &str, body: Value) -> Draft {
        Draft { id: "drf_1".into(), bot_id: "bot_planner".into(), kind: kind.into(), body, status: "open".into(), ..Default::default() }
    }

    fn seo() -> Draft {
        let body = json!({"name": "SEO watcher", "soul": "# SEO watcher\n\nWatches rankings.", "skills": [{"name": "seo", "body": "# SEO"}], "connectors": ["search-console"]});
        proposed("bot", body)
    }

    #[test]
    fn a_bot_proposal_fills_the_new_bot_form_with_its_name_and_soul() {
        let (p, name, soul) = open(&seo()).unwrap();
        assert_eq!(p.draft_id, "drf_1");
        assert_eq!(name, "SEO watcher");
        assert_eq!(soul, "# SEO watcher\n\nWatches rankings.");
        assert!(open(&proposed("skill", json!({"name": "seo", "body": "# SEO"}))).is_none());
    }

    #[test]
    fn create_on_a_bot_proposal_accepts_it_with_the_name_and_soul_the_owner_left() {
        let (p, _, _) = open(&seo()).unwrap();
        let sent = json!({"bot": {"name": "Rank watcher", "soul": "Watches rankings daily.", "skills": [{"name": "seo", "body": "# SEO"}], "connectors": ["search-console"]}});
        assert_eq!(edits(&p, " Rank watcher ", "Watches rankings daily.\n"), sent);
    }

    #[test]
    fn only_the_name_holds_a_bot_proposal_back() {
        let all = vec![Problem::NameTaken, Problem::JobTooLong(1400), Problem::NotAcknowledged];
        assert_eq!(blocking(all), vec![Problem::NameTaken]);
    }
}
