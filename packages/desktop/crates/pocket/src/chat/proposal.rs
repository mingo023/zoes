//! The card a bot's proposal draws in its chat: what it proposes, and Create / Edit / Not now until the owner answers.

use crate::chat::transcript::{View, ViewEvent};
use crate::desktop::Desktop;
use agents::bots::Draft;
use gpui_kit::*;
use serde_json::Value;
use theme::*;
use ui::Variant;

/// What the owner pressed on a proposal card.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ProposalAction {
    Accept(String),
    Dismiss(String),
    Edit(String),
    OpenBot(String),
}

/// Where the draft behind a card stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shown {
    Open,
    /// Accepted; `open` is the bot to open, for a bot proposal.
    Created {
        open: Option<String>,
    },
    Dismissed,
    Expired,
    /// pocketd no longer lists it.
    Gone,
}

/// The draft a proposal call made: its result's `draftId`, else the first `drf_` token in it.
pub(crate) fn draft_id(output: &str) -> Option<String> {
    let parsed = serde_json::from_str::<Value>(output.trim()).ok().and_then(|v| v.get("draftId").and_then(Value::as_str).map(str::to_string));
    parsed.or_else(|| output.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).find(|t| t.starts_with("drf_") && t.len() > 4).map(str::to_string))
}

/// Where `draft` stands at `now` (ms): an open draft past its expiry shows expired before pocketd marks it.
pub(crate) fn shown(draft: Option<&Draft>, now: i64) -> Shown {
    let Some(d) = draft else { return Shown::Gone };
    match d.status.as_str() {
        "accepted" => Shown::Created { open: d.result.bot_ids.first().cloned().filter(|_| d.kind == "bot") },
        "dismissed" => Shown::Dismissed,
        "expired" => Shown::Expired,
        _ if d.expires_at > 0 && d.expires_at <= now => Shown::Expired,
        _ => Shown::Open,
    }
}

/// What a card says about a draft.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Proposal {
    pub group: bool,
    pub name: String,
    /// The proposing bot's name.
    pub by: String,
    /// The draft soul's first paragraph.
    pub does: String,
    pub why: String,
    pub skills: Vec<String>,
    pub connectors: Vec<String>,
    pub members: Vec<String>,
    pub lead: String,
}

/// `d` as its card says it; `bots` maps bot ids to names.
pub(crate) fn proposal(d: &Draft, bots: &[(String, String)]) -> Proposal {
    let text = |key: &str| d.body.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let bot_name = |id: &str| bots.iter().find(|(b, _)| b == id).map_or_else(|| id.to_string(), |(_, n)| n.clone());
    // Group members as (key, name): an existing bot by its name, a new one marked "(new)".
    let members: Vec<(String, String)> = d
        .body
        .get("members")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|m| {
                    let key = m.get("key").and_then(Value::as_str).unwrap_or_default().to_string();
                    match (m.get("botId").and_then(Value::as_str), m.get("bot").and_then(|b| b.get("name")).and_then(Value::as_str)) {
                        (Some(id), _) => Some((key, bot_name(id))),
                        (None, Some(name)) => Some((key, format!("{name} (new)"))),
                        (None, None) => None,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let lead = text("lead");
    let lead = members.iter().find(|(k, _)| !lead.is_empty() && *k == lead).map(|(_, n)| n.trim_end_matches(" (new)").to_string()).unwrap_or_default();
    Proposal {
        group: d.kind == "group",
        name: text("name"),
        by: bot_name(&d.bot_id),
        does: first_paragraph(&text("soul")),
        why: d.why.clone(),
        skills: names(d.body.get("skills")),
        connectors: names(d.body.get("connectors")),
        members: members.into_iter().map(|(_, n)| n).collect(),
        lead,
    }
}

/// A list of names given as strings or as objects with a `name`.
fn names(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|list| list.iter().filter_map(|e| e.as_str().or_else(|| e.get("name").and_then(Value::as_str))).map(str::to_string).collect())
        .unwrap_or_default()
}

/// A soul's first paragraph of prose, its heading skipped and its lines joined.
fn first_paragraph(soul: &str) -> String {
    soul.lines().map(str::trim).skip_while(|l| l.is_empty() || l.starts_with('#')).take_while(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

fn emit(action: ProposalAction) -> impl Fn(&mut View, &ClickEvent, &mut Window, &mut Context<View>) + 'static {
    move |_, _, _, cx| cx.emit(ViewEvent::Proposal(action.clone()))
}

/// The card for draft `draft`, at transcript row `id`.
pub(crate) fn card(id: &str, draft: &str, p: &Proposal, shown: &Shown, cx: &mut Context<View>) -> Div {
    let kind = if p.group { "New group" } else { "New bot" };
    let head = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(ui::avatar(&crate::util::initials(&p.name), 28.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(TEXT).truncate().child(p.name.clone()))
                .child(div().text_size(px(12.)).text_color(TEXT_3).child(format!("Proposed by {}", p.by))),
        )
        .child(ui::tag(kind));
    let list = |v: &[String]| v.join(", ");
    let fields = [
        ("Does", p.does.clone()),
        ("Why", p.why.clone()),
        ("Members", list(&p.members)),
        ("Lead", p.lead.clone()),
        ("Skills", list(&p.skills)),
        ("Connectors", list(&p.connectors)),
    ];
    let fields = fields.into_iter().filter(|(_, v)| !v.is_empty()).map(|(label, value)| {
        div()
            .flex()
            .gap(px(10.))
            .text_size(px(12.5))
            .child(div().w(px(84.)).flex_none().text_color(TEXT_3).child(label))
            .child(div().flex_1().min_w_0().text_color(TEXT_2).child(value))
    });
    let note = |text: String| div().text_size(px(12.5)).text_color(TEXT_3).child(text);
    let foot = match shown {
        Shown::Open => {
            let create = if p.group { "Create group" } else { "Create bot" };
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    ui::button(SharedString::from(format!("{id}-edit")), Variant::Secondary, None, "Edit")
                        .on_click(cx.listener(emit(ProposalAction::Edit(draft.into())))),
                )
                .child(
                    ui::button(SharedString::from(format!("{id}-create")), Variant::Primary, None, create)
                        .on_click(cx.listener(emit(ProposalAction::Accept(draft.into())))),
                )
                .child(ui::link(SharedString::from(format!("{id}-dismiss")), "Not now").on_click(cx.listener(emit(ProposalAction::Dismiss(draft.into())))))
        }
        Shown::Created { open } => {
            div().flex().items_center().gap(px(8.)).child(div().text_size(px(12.5)).text_color(SUCCESS).child("Created")).children(open.clone().map(|bot| {
                ui::button(SharedString::from(format!("{id}-open")), Variant::Secondary, None, format!("Open {}", p.name))
                    .on_click(cx.listener(emit(ProposalAction::OpenBot(bot))))
            }))
        }
        Shown::Dismissed => note("Dismissed".into()),
        Shown::Expired => note(format!("Expired. Ask {} again if you still want it.", p.by)),
        Shown::Gone => note("This proposal is gone.".into()),
    };
    div().child(ui::card(SharedString::from(format!("{id}-proposal"))).flex().flex_col().gap(px(10.)).child(head).children(fields).child(foot))
}

impl Desktop {
    /// The owner's answer on a proposal card.
    pub(crate) fn on_proposal(&mut self, action: &ProposalAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            // No edits: W refuses `edits: {}`, so Null leaves the field out.
            ProposalAction::Accept(draft) => _ = self.outbox.local.draft_accept(draft, Value::Null),
            ProposalAction::Dismiss(draft) => _ = self.outbox.local.draft_dismiss(draft),
            ProposalAction::Edit(draft) => self.edit_draft(draft, window, cx),
            ProposalAction::OpenBot(bot) => self.open_bot(bot, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: with it, `#[test]` here hit the recursion limit on CI.
    use super::{Shown, draft_id, proposal, shown};
    use agents::bots::{Draft, DraftResult};
    use serde_json::json;

    fn draft(status: &str, body: serde_json::Value) -> Draft {
        Draft { id: "drf_1".into(), bot_id: "bot_seo".into(), kind: "bot".into(), body, status: status.into(), expires_at: 2_000, ..Default::default() }
    }

    #[test]
    fn the_draft_id_comes_from_the_tools_result_or_the_first_draft_token_in_it() {
        assert_eq!(draft_id(r#"{"draftId":"drf_ab12"}"#), Some("drf_ab12".into()));
        assert_eq!(draft_id("Proposed drf_zz9 for the owner."), Some("drf_zz9".into()));
        assert_eq!(draft_id("no draft here"), None);
    }

    #[test]
    fn a_draft_shows_open_until_accepted_dismissed_or_past_its_expiry() {
        assert_eq!(shown(Some(&draft("open", json!({}))), 1_000), Shown::Open);
        assert_eq!(shown(Some(&draft("open", json!({}))), 2_000), Shown::Expired);
        assert_eq!(shown(Some(&draft("expired", json!({}))), 0), Shown::Expired);
        assert_eq!(shown(Some(&draft("dismissed", json!({}))), 0), Shown::Dismissed);
        let made = Draft { result: DraftResult { bot_ids: vec!["bot_links".into()], ..Default::default() }, ..draft("accepted", json!({})) };
        assert_eq!(shown(Some(&made), 0), Shown::Created { open: Some("bot_links".into()) });
        let group = Draft { kind: "group".into(), result: DraftResult { group_id: "grp_1".into(), ..Default::default() }, ..draft("accepted", json!({})) };
        assert_eq!(shown(Some(&group), 0), Shown::Created { open: None });
        assert_eq!(shown(None, 0), Shown::Gone);
    }

    #[test]
    fn a_bot_proposal_says_what_it_does_from_its_souls_first_paragraph_and_names_its_skills_and_connectors() {
        let body = json!({
            "name": "Link checker",
            "soul": "# Link checker\n\nChecks every page for broken links\neach night.\n\nReports to the owner.",
            "skills": [{"name": "link-audit", "body": "Crawl and list."}, {"name": "report", "body": "Write it up."}],
            "connectors": ["github"]
        });
        let d = Draft { why: "Broken links keep coming back.".into(), ..draft("open", body) };
        let p = proposal(&d, &[("bot_seo".into(), "SEO watcher".into())]);
        assert_eq!((p.group, p.name.as_str(), p.by.as_str()), (false, "Link checker", "SEO watcher"));
        assert_eq!(p.does, "Checks every page for broken links each night.");
        assert_eq!(p.skills, ["link-audit", "report"]);
        assert_eq!(p.connectors, ["github"]);
        assert_eq!(p.why, "Broken links keep coming back.");
    }

    #[test]
    fn a_group_proposal_names_existing_members_by_their_bot_and_marks_new_ones() {
        let body = json!({
            "name": "Growth",
            "members": [{"key": "seo", "botId": "bot_seo"}, {"key": "copy", "bot": {"name": "Copywriter", "soul": "Writes."}}],
            "lead": "seo"
        });
        let d = Draft { kind: "group".into(), ..draft("open", body) };
        let p = proposal(&d, &[("bot_seo".into(), "SEO watcher".into())]);
        assert!(p.group);
        assert_eq!(p.members, ["SEO watcher", "Copywriter (new)"]);
        assert_eq!(p.lead, "SEO watcher");
    }
}
