//! What bot settings show and send, over plain data: the choices of each row, the `bot.update` patch a change
//! makes, the GitHub identity a bot runs with, and its skills in the order the owner deals with them.

use agents::bots::{BotInfo, BotPatch, Draft, GroupInfo, Skill};

/// The models a bot can run on: `""` is the host's default.
pub(crate) const MODELS: [(&str, &str); 4] = [("", "Default"), ("haiku", "Haiku"), ("sonnet", "Sonnet"), ("opus", "Opus")];

/// The efforts a bot can run at, in order; `crate::models::effort_label` names each.
pub(crate) const EFFORTS: [&str; 6] = ["", "low", "medium", "high", "xhigh", "max"];

/// A bot's permission modes as (value, label, hint), the composer's words for each.
pub(crate) const ACCESSES: [(&str, &str, &str); 4] = [
    ("ask", "Ask", "Ask before commands and file changes."),
    ("edits", "Edits", "Auto-approve edits, ask before other actions."),
    ("auto", "Auto", "A reviewer model approves or denies actions."),
    ("full", "Full", "Skip every approval."),
];

pub(crate) const NO_SKILLS: &str = "No skills of its own yet.";

/// Who a bot's pushes, comments and pull requests go out as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Identity {
    /// Whatever its group uses.
    Inherit,
    App,
    Owner,
}

impl Identity {
    pub(crate) fn of(wire: &str) -> Self {
        match wire {
            "app" => Self::App,
            "owner" => Self::Owner,
            _ => Self::Inherit,
        }
    }

    pub(crate) fn wire(self) -> &'static str {
        match self {
            Self::Inherit => "",
            Self::App => "app",
            Self::Owner => "owner",
        }
    }
}

fn identity_name(i: Identity) -> &'static str {
    match i {
        Identity::Owner => "my login",
        _ => "GitHub App",
    }
}

fn groups_of<'a>(bot: &'a BotInfo, groups: &'a [GroupInfo]) -> impl Iterator<Item = &'a GroupInfo> {
    groups.iter().filter(|g| g.members.contains(&bot.id))
}

/// The identity a bot's row shows as picked: a bot in no group that inherits runs as the App.
pub(crate) fn shown_identity(bot: &BotInfo, groups: &[GroupInfo]) -> Identity {
    match Identity::of(&bot.github_identity) {
        Identity::Inherit if groups_of(bot, groups).next().is_none() => Identity::App,
        i => i,
    }
}

/// The identities a bot's row offers, with their labels; only a bot in a group may follow it. A bot in several
/// groups follows the group the job came through, so the label names the first one's.
pub(crate) fn identities(bot: &BotInfo, groups: &[GroupInfo]) -> Vec<(Identity, String)> {
    let mut out = Vec::with_capacity(3);
    if let Some(g) = groups_of(bot, groups).next() {
        out.push((Identity::Inherit, format!("Group default ({})", identity_name(Identity::of(&g.github_identity)))));
    }
    out.push((Identity::App, "GitHub App".into()));
    out.push((Identity::Owner, "My login".into()));
    out
}

/// One change the owner makes in bot settings.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Change {
    Name(String),
    Model(String),
    Effort(String),
    Access(String),
    /// The Active switch: off pauses the bot.
    Active(bool),
    Identity(Identity),
}

/// What a change sends to pocketd.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Send {
    Nothing,
    Patch(BotPatch),
    /// Own login: show the warning first; `own_login` is what its "Use my login" sends.
    AskOwnLogin,
    /// A patch sent with `ackOwnLogin`.
    OwnLogin(BotPatch),
}

/// What `change` sends for `bot` (in `groups`), or why it can't (a name that is empty or another bot's, ignoring case).
pub(crate) fn change(bot: &BotInfo, change: Change, bots: &[BotInfo], groups: &[GroupInfo]) -> Result<Send, String> {
    let patch = |p: BotPatch| -> Result<Send, String> { Ok(Send::Patch(p)) };
    match change {
        Change::Name(name) => {
            let name = name.trim();
            if name.is_empty() {
                return Err("A bot needs a name.".into());
            }
            if name == bot.name {
                return Ok(Send::Nothing);
            }
            if bots.iter().any(|b| b.id != bot.id && b.name.eq_ignore_ascii_case(name)) {
                return Err(format!("{name} is taken. Pick another name."));
            }
            patch(BotPatch { name: Some(name.into()), ..Default::default() })
        }
        Change::Model(m) if m == bot.model => Ok(Send::Nothing),
        Change::Model(m) => patch(BotPatch { model: Some(m), ..Default::default() }),
        Change::Effort(e) if e == bot.effort => Ok(Send::Nothing),
        Change::Effort(e) => patch(BotPatch { effort: Some(e), ..Default::default() }),
        Change::Access(a) if a == bot.access => Ok(Send::Nothing),
        Change::Access(a) => patch(BotPatch { access: Some(a), ..Default::default() }),
        Change::Active(on) if on != bot.paused => Ok(Send::Nothing),
        Change::Active(on) => patch(BotPatch { paused: Some(!on), ..Default::default() }),
        Change::Identity(i) if i == shown_identity(bot, groups) => Ok(Send::Nothing),
        Change::Identity(Identity::Owner) => Ok(Send::AskOwnLogin),
        Change::Identity(i) => patch(BotPatch { github_identity: Some(i.wire().into()), ..Default::default() }),
    }
}

/// What the own-login warning's "Use my login" sends.
pub(crate) fn own_login() -> Send {
    Send::OwnLogin(BotPatch { github_identity: Some("owner".into()), ..Default::default() })
}

/// Where one of a bot's skills stands with its owner.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SkillState {
    /// The bot proposed it (`propose_skill`); it is a draft, never a file, until the owner accepts it.
    Proposed {
        draft: String,
        body: String,
        why: String,
    },
    /// Its SKILL.md is not the one the owner approved (changed since, or never approved); `sha` is the file's now.
    Unapproved {
        sha: String,
    },
    Approved,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SkillRow {
    pub(crate) name: String,
    pub(crate) state: SkillState,
}

impl SkillRow {
    pub(crate) fn hint(&self) -> String {
        match &self.state {
            SkillState::Proposed { why, .. } if !why.trim().is_empty() => format!("Proposed: {}", why.trim()),
            SkillState::Proposed { .. } => "Proposed, needs your approval".into(),
            SkillState::Unapproved { .. } => "Not approved. Runs don't get it until you approve it.".into(),
            SkillState::Approved => "Approved".into(),
        }
    }

    /// Its file in the bot's folder; a proposed skill has none yet.
    pub(crate) fn path(&self) -> Option<String> {
        (!matches!(self.state, SkillState::Proposed { .. })).then(|| format!("skills/{}/SKILL.md", self.name))
    }
}

fn rank(s: &SkillState) -> u8 {
    match s {
        SkillState::Proposed { .. } => 0,
        SkillState::Unapproved { .. } => 1,
        SkillState::Approved => 2,
    }
}

/// An open skill draft's row: the skill's name and text from its body, and the bot's reason.
fn proposed_row(d: &Draft) -> SkillRow {
    let text = |key: &str| d.body.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    SkillRow { name: text("name"), state: SkillState::Proposed { draft: d.id.clone(), body: text("body"), why: d.why.clone() } }
}

/// A skill file's row.
fn file_row(s: &Skill) -> SkillRow {
    let state = if s.approved { SkillState::Approved } else { SkillState::Unapproved { sha: s.sha.clone() } };
    SkillRow { name: s.name.clone(), state }
}

/// `bot`'s skills: its open skill drafts, then its files not approved as they stand, then the approved ones, each
/// by name.
pub(crate) fn skill_rows(bot: &str, skills: &[Skill], drafts: &[Draft]) -> Vec<SkillRow> {
    let proposed = drafts.iter().filter(|d| d.bot_id == bot && d.kind == "skill" && d.status == "open").map(proposed_row);
    let mut rows: Vec<SkillRow> = proposed.chain(skills.iter().map(file_row)).collect();
    rows.sort_by(|a, b| rank(&a.state).cmp(&rank(&b.state)).then_with(|| a.name.cmp(&b.name)));
    rows
}

/// How many of `rows` wait for the owner.
pub(crate) fn waiting(rows: &[SkillRow]) -> usize {
    rows.iter().filter(|r| r.state != SkillState::Approved).count()
}

pub(crate) fn skills_title(bot: &str) -> String {
    format!("{bot}'s own skills")
}

/// `text` without a leading front matter block (`---` lines around a skill's `name:` and `description:`), for the
/// rendered view; text that does not open with one comes back unchanged.
pub(crate) fn without_front_matter(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("---\n") else { return text };
    if let Some(body) = rest.strip_prefix("---\n") {
        return body;
    }
    rest.split_once("\n---\n").map_or(text, |(_, body)| body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bot(id: &str, name: &str) -> BotInfo {
        BotInfo { id: id.into(), name: name.into(), access: "ask".into(), ..Default::default() }
    }

    fn group(members: &[&str], identity: &str) -> GroupInfo {
        GroupInfo { id: "grp_a".into(), members: members.iter().map(|m| m.to_string()).collect(), github_identity: identity.into(), ..Default::default() }
    }

    fn skill_draft(id: &str, bot: &str, name: &str, why: &str, status: &str) -> Draft {
        Draft {
            id: id.into(),
            bot_id: bot.into(),
            kind: "skill".into(),
            body: json!({"name": name, "body": "Do it."}),
            why: why.into(),
            status: status.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_new_model_sends_only_the_model() {
        let scout = bot("bot_a", "Scout");
        let sent = change(&scout, Change::Model("opus".into()), std::slice::from_ref(&scout), &[]);
        assert_eq!(sent, Ok(Send::Patch(BotPatch { model: Some("opus".into()), ..Default::default() })));
    }

    #[test]
    fn picking_what_a_bot_already_has_sends_nothing() {
        let mut scout = bot("bot_a", "Scout");
        scout.effort = "high".into();
        assert_eq!(change(&scout, Change::Effort("high".into()), &[], &[]), Ok(Send::Nothing));
        assert_eq!(change(&scout, Change::Access("ask".into()), &[], &[]), Ok(Send::Nothing));
        assert_eq!(change(&scout, Change::Active(true), &[], &[]), Ok(Send::Nothing));
    }

    #[test]
    fn turning_a_bot_off_pauses_it() {
        let scout = bot("bot_a", "Scout");
        assert_eq!(change(&scout, Change::Active(false), &[], &[]), Ok(Send::Patch(BotPatch { paused: Some(true), ..Default::default() })));
    }

    #[test]
    fn a_rename_is_trimmed_and_refused_when_empty_or_taken_by_another_bot() {
        let scout = bot("bot_a", "Scout");
        let all = [scout.clone(), bot("bot_b", "Writer")];
        assert_eq!(
            change(&scout, Change::Name("  Seeker ".into()), &all, &[]),
            Ok(Send::Patch(BotPatch { name: Some("Seeker".into()), ..Default::default() }))
        );
        assert_eq!(change(&scout, Change::Name("   ".into()), &all, &[]), Err("A bot needs a name.".into()));
        assert_eq!(change(&scout, Change::Name("writer".into()), &all, &[]), Err("writer is taken. Pick another name.".into()));
        assert_eq!(change(&scout, Change::Name("scout".into()), &all, &[]), Ok(Send::Patch(BotPatch { name: Some("scout".into()), ..Default::default() })));
        assert_eq!(change(&scout, Change::Name("Scout".into()), &all, &[]), Ok(Send::Nothing));
    }

    #[test]
    fn own_login_asks_for_the_warning_first_and_the_app_does_not() {
        let scout = bot("bot_a", "Scout");
        assert_eq!(change(&scout, Change::Identity(Identity::Owner), &[], &[]), Ok(Send::AskOwnLogin));
        assert_eq!(own_login(), Send::OwnLogin(BotPatch { github_identity: Some("owner".into()), ..Default::default() }));
        let mut mine = scout.clone();
        mine.github_identity = "owner".into();
        assert_eq!(
            change(&mine, Change::Identity(Identity::App), &[], &[]),
            Ok(Send::Patch(BotPatch { github_identity: Some("app".into()), ..Default::default() }))
        );
    }

    #[test]
    fn a_bot_in_no_group_runs_as_the_app_and_is_not_offered_a_group_default() {
        let scout = bot("bot_a", "Scout");
        assert_eq!(shown_identity(&scout, &[]), Identity::App);
        assert_eq!(identities(&scout, &[]).iter().map(|(i, _)| *i).collect::<Vec<_>>(), [Identity::App, Identity::Owner]);
        assert_eq!(change(&scout, Change::Identity(Identity::App), &[], &[]), Ok(Send::Nothing));
    }

    #[test]
    fn a_bot_in_a_group_may_follow_it_and_the_label_says_what_the_group_uses() {
        let scout = bot("bot_a", "Scout");
        let groups = [group(&["bot_a", "bot_b"], "owner")];
        assert_eq!(shown_identity(&scout, &groups), Identity::Inherit);
        assert_eq!(identities(&scout, &groups)[0], (Identity::Inherit, "Group default (my login)".to_string()));
        let app = [group(&["bot_a"], "app")];
        assert_eq!(identities(&scout, &app)[0].1, "Group default (GitHub App)");
    }

    #[test]
    fn skills_list_what_waits_for_the_owner_first_then_the_approved_ones() {
        let skills = [Skill { name: "deploy".into(), sha: "s1".into(), approved: true }, Skill { name: "audit".into(), sha: "s2".into(), approved: false }];
        let drafts = [
            skill_draft("drf_1", "bot_a", "weekly-report", "You asked for it every Monday", "open"),
            skill_draft("drf_2", "bot_b", "other-bot", "w", "open"),
            skill_draft("drf_3", "bot_a", "old", "w", "dismissed"),
            Draft { id: "drf_4".into(), bot_id: "bot_a".into(), kind: "bot".into(), status: "open".into(), ..Default::default() },
        ];
        let rows = skill_rows("bot_a", &skills, &drafts);
        assert_eq!(
            rows,
            [
                SkillRow {
                    name: "weekly-report".into(),
                    state: SkillState::Proposed { draft: "drf_1".into(), body: "Do it.".into(), why: "You asked for it every Monday".into() },
                },
                SkillRow { name: "audit".into(), state: SkillState::Unapproved { sha: "s2".into() } },
                SkillRow { name: "deploy".into(), state: SkillState::Approved },
            ]
        );
        assert_eq!(waiting(&rows), 2);
        assert_eq!(rows[0].hint(), "Proposed: You asked for it every Monday");
        assert_eq!(rows[1].hint(), "Not approved. Runs don't get it until you approve it.");
        assert_eq!(rows[2].hint(), "Approved");
    }

    #[test]
    fn a_bot_with_no_skills_says_so() {
        assert!(skill_rows("bot_a", &[], &[]).is_empty());
        assert_eq!(skills_title("Scout"), "Scout's own skills");
        assert_eq!(NO_SKILLS, "No skills of its own yet.");
    }

    #[test]
    fn the_rendered_skill_drops_its_front_matter_and_other_text_stays_whole() {
        assert_eq!(without_front_matter("---\nname: hotfix\ndescription: Ship a fix.\n---\n# Hotfix\n"), "# Hotfix\n");
        assert_eq!(without_front_matter("---\n---\nBody"), "Body");
        assert_eq!(without_front_matter("# Soul\n\n---\nnot front matter\n---\n"), "# Soul\n\n---\nnot front matter\n---\n");
        assert_eq!(without_front_matter("---\nunclosed"), "---\nunclosed");
    }
}
