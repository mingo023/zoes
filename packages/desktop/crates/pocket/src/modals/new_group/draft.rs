//! The New group / Manage members dialog's values, its checks, the request it sends and what pocketd's reply does
//! to it (Orca's group dialog, with our lead picker in place of its "Replies:"). The dialog only renders it.

#![cfg_attr(not(test), expect(dead_code, reason = "task 61's dialog renders it; this task writes the values and their tests"))]

use crate::bots::reply::message;
use crate::modals::new_bot::draft::Identity;
use agents::bots::{BotError, BotInfo, GroupInfo, GroupPatch, NewGroup, OWN_LOGIN_NOT_ACKNOWLEDGED, TemplateInfo, UNKNOWN_BOT};

/// A group holds two bots or more (Orca: "Pick 2 or more bots").
pub(crate) const MIN_MEMBERS: usize = 2;

/// What the form makes or changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Mode {
    #[default]
    Create,
    /// A group from template `id`; `keys` are all its members' keys, and the ones not picked go out as `omit`.
    Template { id: String, keys: Vec<String> },
    /// Manage members of a group, as it was when the form opened.
    Edit(GroupInfo),
}

/// What the dialog holds besides its two text fields (name, member filter).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Draft {
    pub mode: Mode,
    /// Bot ids in the order picked; from a template, the member keys kept.
    pub picked: Vec<String>,
    /// The lead's bot id; from a template, its member key.
    pub lead: Option<String>,
    /// The project path on this Mac; never changed by Manage members.
    pub project: Option<String>,
    pub identity: Identity,
    pub acked: bool,
    /// Create was pressed once, so problems show.
    pub tried: bool,
    /// pocketd said a picked bot is gone; cleared by the next pick.
    pub gone: bool,
    /// The request id while pocketd has not answered.
    pub pending: Option<String>,
}

fn identity_of(wire: &str) -> Identity {
    if wire == Identity::Owner.wire() { Identity::Owner } else { Identity::App }
}

/// A template's form: every member kept, its lead marked, its name typed in.
pub(crate) fn from_template(t: &TemplateInfo) -> (Draft, String) {
    let keys: Vec<String> = t.members.iter().map(|m| m.key.clone()).collect();
    let lead = (!t.lead.is_empty()).then(|| t.lead.clone());
    let d = Draft { mode: Mode::Template { id: t.id.clone(), keys: keys.clone() }, picked: keys, lead, ..Default::default() };
    (d, t.name.clone())
}

/// Manage members: the group as it stands, its name typed in.
pub(crate) fn edit(g: &GroupInfo) -> (Draft, String) {
    let d = Draft {
        mode: Mode::Edit(g.clone()),
        picked: g.members.clone(),
        lead: (!g.lead_bot_id.is_empty()).then(|| g.lead_bot_id.clone()),
        project: (!g.project.is_empty()).then(|| g.project.clone()),
        identity: identity_of(&g.github_identity),
        ..Default::default()
    };
    (d, g.name.clone())
}

/// Picks or drops one member; dropping the lead leaves the group with no lead.
pub(crate) fn toggle(d: &mut Draft, id: &str) {
    if let Some(at) = d.picked.iter().position(|p| p == id) {
        d.picked.remove(at);
        if d.lead.as_deref() == Some(id) {
            d.lead = None;
        }
    } else {
        d.picked.push(id.to_string());
    }
    d.gone = false;
}

/// The picks that still count: bots pocketd still lists (a template's keys always count).
pub(crate) fn picked<'a>(d: &'a Draft, bots: &[BotInfo]) -> Vec<&'a str> {
    let template = matches!(d.mode, Mode::Template { .. });
    d.picked.iter().filter(|p| template || bots.iter().any(|b| b.id == **p)).map(String::as_str).collect()
}

/// Whether a member named `name` shows under the filter typed.
pub(crate) fn matches(name: &str, filter: &str) -> bool {
    name.to_lowercase().contains(&filter.trim().to_lowercase())
}

/// The name a group gets when none is typed, from its first members (Orca suggests "A & B").
pub(crate) fn suggested(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [a] => (*a).to_string(),
        [a, b] => format!("{a} & {b}"),
        [a, b, c] => format!("{a}, {b} & {c}"),
        [a, b, rest @ ..] => format!("{a}, {b} & {} more", rest.len()),
    }
}

/// Moving onto own login needs the warning acknowledged; keeping an own login the group already has does not.
pub(crate) fn needs_ack(d: &Draft) -> bool {
    let had = matches!(&d.mode, Mode::Edit(g) if identity_of(&g.github_identity) == Identity::Owner);
    d.identity == Identity::Owner && !had
}

/// What stops the form from sending, shown once Create was pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Problem {
    Gone,
    TooFew,
    NotAcknowledged,
}

impl Problem {
    pub(crate) fn text(self) -> &'static str {
        match self {
            Problem::Gone => "A bot you picked was deleted. Pick again.",
            Problem::TooFew => "Pick 2 or more bots",
            Problem::NotAcknowledged => "Tick the box to use your own login",
        }
    }
}

pub(crate) fn problems(d: &Draft, bots: &[BotInfo]) -> Vec<Problem> {
    let mut out = Vec::new();
    if d.gone {
        out.push(Problem::Gone);
    }
    if picked(d, bots).len() < MIN_MEMBERS {
        out.push(Problem::TooFew);
    }
    if needs_ack(d) && !d.acked {
        out.push(Problem::NotAcknowledged);
    }
    out
}

/// The request the form sends.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Send {
    Create(NewGroup),
    Update {
        group: String,
        patch: GroupPatch,
        ack: bool,
    },
    /// Manage members with nothing changed: the dialog just closes.
    Nothing,
}

/// The request for the form as it stands, named `name` (typed, else the suggestion).
pub(crate) fn request(d: &Draft, name: &str, bots: &[BotInfo]) -> Send {
    let members: Vec<String> = picked(d, bots).into_iter().map(str::to_string).collect();
    let github_identity = d.identity.wire().to_string();
    let ack_own_login = needs_ack(d) && d.acked;
    match &d.mode {
        Mode::Create => Send::Create(NewGroup {
            name: name.to_string(),
            project: d.project.clone(),
            members,
            lead_bot_id: d.lead.clone(),
            github_identity,
            ack_own_login,
            ..Default::default()
        }),
        Mode::Template { id, keys } => Send::Create(NewGroup {
            name: name.to_string(),
            template: Some(id.clone()),
            omit: keys.iter().filter(|k| !d.picked.contains(k)).cloned().collect(),
            project: d.project.clone(),
            members: Vec::new(),
            github_identity,
            ack_own_login,
            ..Default::default()
        }),
        Mode::Edit(g) => {
            let lead = d.lead.clone().unwrap_or_default();
            let patch = GroupPatch {
                name: (name != g.name).then(|| name.to_string()),
                members: (members != g.members).then_some(members),
                lead_bot_id: (lead != g.lead_bot_id).then_some(lead),
                github_identity: (identity_of(&g.github_identity) != d.identity).then_some(github_identity),
            };
            if patch == GroupPatch::default() { Send::Nothing } else { Send::Update { group: g.id.clone(), patch, ack: ack_own_login } }
        }
    }
}

/// What pocketd's answer did to the form.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Outcome {
    /// It answers some other request.
    NotMine,
    /// Made or changed: the dialog closes.
    Done,
    /// A problem the form shows next to its field.
    Shown,
    /// Any other refusal: a toast, and the form stays.
    Failed(String),
}

pub(crate) fn on_reply(d: &mut Draft, request: &str, error: Option<&BotError>) -> Outcome {
    if d.pending.as_deref() != Some(request) {
        return Outcome::NotMine;
    }
    d.pending = None;
    let Some(e) = error else { return Outcome::Done };
    d.tried = true;
    match e.code.as_str() {
        OWN_LOGIN_NOT_ACKNOWLEDGED => {
            d.acked = false;
            Outcome::Shown
        }
        UNKNOWN_BOT => {
            d.gone = true;
            Outcome::Shown
        }
        _ => Outcome::Failed(message(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::{Draft, Mode, Outcome, Problem, Send, edit, from_template, matches, needs_ack, on_reply, problems, request, suggested, toggle};
    use crate::modals::new_bot::draft::Identity;
    use agents::bots::{
        BotError, BotInfo, GroupInfo, GroupPatch, NewGroup, OWN_LOGIN_NOT_ACKNOWLEDGED, TemplateInfo, TemplateMember, UNKNOWN_BOT, UNKNOWN_GROUP,
    };

    fn bot(id: &str, name: &str) -> BotInfo {
        BotInfo { id: id.into(), name: name.into(), ..Default::default() }
    }

    fn bots() -> Vec<BotInfo> {
        vec![bot("bot-1", "Ana"), bot("bot-2", "Bo"), bot("bot-3", "Cy")]
    }

    fn growth() -> GroupInfo {
        GroupInfo {
            id: "grp-1".into(),
            name: "Growth".into(),
            lead_bot_id: "bot-1".into(),
            github_identity: "app".into(),
            members: vec!["bot-1".into(), "bot-2".into()],
            ..Default::default()
        }
    }

    fn refused(code: &str) -> BotError {
        BotError { request: "botreq-1".into(), code: code.into(), message: "no".into(), ..Default::default() }
    }

    #[test]
    fn a_group_needs_two_bots_that_are_still_listed() {
        let mut d = Draft::default();
        toggle(&mut d, "bot-1");
        assert_eq!(problems(&d, &bots()), vec![Problem::TooFew]);
        toggle(&mut d, "bot-9");
        assert_eq!(problems(&d, &bots()), vec![Problem::TooFew]);
        toggle(&mut d, "bot-2");
        assert!(problems(&d, &bots()).is_empty());
        assert_eq!(Problem::TooFew.text(), "Pick 2 or more bots");
    }

    #[test]
    fn dropping_the_lead_leaves_the_group_without_one() {
        let mut d = Draft { picked: vec!["bot-1".into(), "bot-2".into()], lead: Some("bot-2".into()), ..Default::default() };
        toggle(&mut d, "bot-1");
        assert_eq!(d.lead.as_deref(), Some("bot-2"));
        toggle(&mut d, "bot-2");
        assert_eq!(d.lead, None);
        assert!(d.picked.is_empty());
    }

    #[test]
    fn the_suggested_name_comes_from_the_first_members() {
        assert_eq!(suggested(&[]), "");
        assert_eq!(suggested(&["Ana"]), "Ana");
        assert_eq!(suggested(&["Ana", "Bo"]), "Ana & Bo");
        assert_eq!(suggested(&["Ana", "Bo", "Cy"]), "Ana, Bo & Cy");
        assert_eq!(suggested(&["Ana", "Bo", "Cy", "Di"]), "Ana, Bo & 2 more");
    }

    #[test]
    fn the_member_filter_ignores_case_and_spaces_around_it() {
        assert!(matches("Release captain", " CAPT "));
        assert!(matches("Release captain", ""));
        assert!(!matches("Release captain", "seo"));
    }

    #[test]
    fn own_login_needs_the_warning_acknowledged_unless_the_group_already_has_it() {
        let mut d = Draft { picked: vec!["bot-1".into(), "bot-2".into()], identity: Identity::Owner, ..Default::default() };
        assert!(needs_ack(&d));
        assert_eq!(problems(&d, &bots()), vec![Problem::NotAcknowledged]);
        d.acked = true;
        assert!(problems(&d, &bots()).is_empty());
        let (mut kept, _) = edit(&GroupInfo { github_identity: "owner".into(), ..growth() });
        assert_eq!(kept.identity, Identity::Owner);
        assert!(!needs_ack(&kept));
        kept.identity = Identity::App;
        assert!(!needs_ack(&kept));
    }

    #[test]
    fn a_new_group_sends_its_members_lead_and_identity() {
        let d = Draft {
            picked: vec!["bot-2".into(), "bot-9".into(), "bot-1".into()],
            lead: Some("bot-1".into()),
            identity: Identity::Owner,
            acked: true,
            ..Default::default()
        };
        assert_eq!(
            request(&d, "Launch crew", &bots()),
            Send::Create(NewGroup {
                name: "Launch crew".into(),
                members: vec!["bot-2".into(), "bot-1".into()],
                lead_bot_id: Some("bot-1".into()),
                github_identity: "owner".into(),
                ack_own_login: true,
                ..Default::default()
            })
        );
    }

    #[test]
    fn a_template_group_omits_the_members_left_unticked() {
        let t = TemplateInfo {
            id: "software-house".into(),
            name: "Software house".into(),
            lead: "pm".into(),
            members: ["pm", "dev", "designer"].iter().map(|k| TemplateMember { key: (*k).into(), name: k.to_uppercase(), ..Default::default() }).collect(),
            ..Default::default()
        };
        let (mut d, name) = from_template(&t);
        assert_eq!(name, "Software house");
        assert_eq!(d.lead.as_deref(), Some("pm"));
        toggle(&mut d, "designer");
        assert!(problems(&d, &[]).is_empty());
        d.project = Some("/w/app".into());
        assert_eq!(
            request(&d, "Software house", &[]),
            Send::Create(NewGroup {
                name: "Software house".into(),
                template: Some("software-house".into()),
                omit: vec!["designer".into()],
                project: Some("/w/app".into()),
                github_identity: "app".into(),
                ..Default::default()
            })
        );
        toggle(&mut d, "dev");
        assert_eq!(problems(&d, &[]), vec![Problem::TooFew]);
    }

    #[test]
    fn managing_members_sends_only_what_changed_and_nothing_when_nothing_did() {
        let (mut d, name) = edit(&growth());
        assert!(matches!(d.mode, Mode::Edit(_)));
        assert_eq!(request(&d, &name, &bots()), Send::Nothing);
        toggle(&mut d, "bot-3");
        toggle(&mut d, "bot-1");
        assert_eq!(
            request(&d, "Growth", &bots()),
            Send::Update {
                group: "grp-1".into(),
                patch: GroupPatch { members: Some(vec!["bot-2".into(), "bot-3".into()]), lead_bot_id: Some(String::new()), ..Default::default() },
                ack: false,
            }
        );
        d.identity = Identity::Owner;
        d.acked = true;
        let Send::Update { patch, ack, .. } = request(&d, "Growth team", &bots()) else { panic!("an update") };
        assert_eq!(patch.name.as_deref(), Some("Growth team"));
        assert_eq!(patch.github_identity.as_deref(), Some("owner"));
        assert!(ack);
    }

    #[test]
    fn pocketds_reply_closes_the_form_shows_what_to_fix_or_fails() {
        let mut d = Draft { picked: vec!["bot-1".into(), "bot-2".into()], identity: Identity::Owner, acked: true, ..Default::default() };
        assert_eq!(on_reply(&mut d, "botreq-1", None), Outcome::NotMine);
        d.pending = Some("botreq-1".into());
        assert_eq!(on_reply(&mut d, "botreq-1", Some(&refused(OWN_LOGIN_NOT_ACKNOWLEDGED))), Outcome::Shown);
        assert!(!d.acked && d.pending.is_none());
        assert_eq!(problems(&d, &bots()), vec![Problem::NotAcknowledged]);
        d.pending = Some("botreq-2".into());
        assert_eq!(on_reply(&mut d, "botreq-2", Some(&BotError { request: "botreq-2".into(), ..refused(UNKNOWN_BOT) })), Outcome::Shown);
        assert_eq!(problems(&d, &bots())[0], Problem::Gone);
        toggle(&mut d, "bot-3");
        assert!(!problems(&d, &bots()).contains(&Problem::Gone));
        d.pending = Some("botreq-3".into());
        assert!(matches!(on_reply(&mut d, "botreq-3", Some(&refused(UNKNOWN_GROUP))), Outcome::Failed(m) if m.starts_with("That group is gone")));
        d.pending = Some("botreq-4".into());
        assert_eq!(on_reply(&mut d, "botreq-4", None), Outcome::Done);
    }
}
