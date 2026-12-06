//! A group a bot proposed, opened in the New group form ([Edit] on its proposal card): its members by key, and the
//! `draft.accept` edits the form's ticks make of it.

use super::draft::{Draft, MIN_MEMBERS, Problem};
use agents::bots::{BotInfo, Draft as Proposed};
use serde_json::{Value, json};

/// One proposed member: an existing bot (its `botId`) or a new one (its `bot`), kept as proposed in `wire`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Member {
    pub key: String,
    pub name: String,
    pub avatar: String,
    pub wire: Value,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Proposal {
    pub draft_id: String,
    pub members: Vec<Member>,
}

/// A group draft as the form opens it: the proposal, the form's draft (every member ticked by key, the proposed lead)
/// and the group's name. A member whose existing bot was deleted is left out; `None` for any other kind.
pub(crate) fn open(d: &Proposed, bots: &[BotInfo]) -> Option<(Proposal, Draft, String)> {
    if d.kind != "group" {
        return None;
    }
    let members: Vec<Member> = d.body["members"]
        .as_array()?
        .iter()
        .filter_map(|m| {
            let key = m["key"].as_str()?.to_string();
            let (name, avatar) = match m["botId"].as_str() {
                Some(id) => bots.iter().find(|b| b.id == id).map(|b| (b.name.clone(), b.avatar.clone()))?,
                None => (m["bot"]["name"].as_str()?.to_string(), String::new()),
            };
            Some(Member { key, name, avatar, wire: m.clone() })
        })
        .collect();
    let lead = d.body["lead"].as_str().filter(|k| members.iter().any(|m| m.key == *k)).map(str::to_string);
    let picked = members.iter().map(|m| m.key.clone()).collect();
    let name = d.body["name"].as_str().unwrap_or_default().to_string();
    Some((Proposal { draft_id: d.id.clone(), members }, Draft { picked, lead, ..Default::default() }, name))
}

/// What holds a proposal back: fewer than two members ticked.
pub(crate) fn problems(d: &Draft) -> Vec<Problem> {
    if d.picked.len() < MIN_MEMBERS { vec![Problem::TooFew] } else { Vec::new() }
}

/// The `draft.accept` edits (W's `DraftBody`): the group named `name` with the ticked members as proposed, and its lead
/// while still ticked.
pub(crate) fn edits(p: &Proposal, d: &Draft, name: &str) -> Value {
    let members: Vec<Value> = p.members.iter().filter(|m| d.picked.contains(&m.key)).map(|m| m.wire.clone()).collect();
    let mut group = json!({"name": name.trim(), "members": members});
    if let Some(lead) = d.lead.as_ref().filter(|l| d.picked.contains(l)) {
        group["lead"] = json!(lead);
    }
    json!({"group": group})
}

#[cfg(test)]
mod tests {
    use super::{edits, open, problems};
    use crate::modals::new_group::draft::Problem;
    use agents::bots::{BotInfo, Draft};
    use serde_json::json;

    fn proposal() -> Draft {
        let body = json!({"name": "SEO desk", "lead": "scout", "members": [
            {"key": "lead", "botId": "bot_seo"},
            {"key": "scout", "bot": {"name": "Scout", "soul": "Finds keywords.", "skills": [], "connectors": []}},
            {"key": "old", "botId": "bot_gone"}
        ]});
        Draft { id: "drf_g".into(), bot_id: "bot_planner".into(), kind: "group".into(), body, status: "open".into(), ..Default::default() }
    }

    fn bots() -> Vec<BotInfo> {
        vec![BotInfo { id: "bot_seo".into(), name: "SEO watcher".into(), ..Default::default() }]
    }

    #[test]
    fn a_group_proposal_ticks_its_members_and_lead_and_drops_a_deleted_bot() {
        let (p, d, name) = open(&proposal(), &bots()).unwrap();
        assert_eq!(name, "SEO desk");
        assert_eq!(p.draft_id, "drf_g");
        let names: Vec<&str> = p.members.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["SEO watcher", "Scout"]);
        assert_eq!(d.picked, ["lead", "scout"]);
        assert_eq!(d.lead.as_deref(), Some("scout"));
        assert!(problems(&d).is_empty());
        assert!(open(&Draft { kind: "bot".into(), ..proposal() }, &bots()).is_none());
    }

    #[test]
    fn create_on_a_group_proposal_accepts_it_with_the_members_kept() {
        let (p, mut d, _) = open(&proposal(), &bots()).unwrap();
        let sent = json!({"group": {"name": "Rank desk", "members": [{"key": "lead", "botId": "bot_seo"}, {"key": "scout", "bot": {"name": "Scout", "soul": "Finds keywords.", "skills": [], "connectors": []}}], "lead": "scout"}});
        assert_eq!(edits(&p, &d, " Rank desk "), sent);
        d.picked.retain(|k| k != "scout");
        assert_eq!(problems(&d), [Problem::TooFew]);
        assert_eq!(edits(&p, &d, "Rank desk")["group"].get("lead"), None);
    }
}
