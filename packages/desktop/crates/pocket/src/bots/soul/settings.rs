//! What the Settings pages show and send, over plain data: the bot's name and face, the agent's choices, where its
//! tickets land, which ticket changes wake it, pausing, and its skills in the order the owner deals with them.

use agents::bots::{BotInfo, BotPatch, Draft, Skill};

pub(crate) const MODELS: [(&str, &str); 4] = [("", "Default"), ("haiku", "Haiku"), ("sonnet", "Sonnet"), ("opus", "Opus")];

pub(crate) const EFFORTS: [&str; 6] = ["", "low", "medium", "high", "xhigh", "max"];

pub(crate) const ACCESSES: [(&str, &str); 4] = [("ask", "Ask"), ("edits", "Edits"), ("auto", "Auto"), ("full", "Full")];

/// What happens when the bot needs code changed: nothing, or a ticket in To do or in Queued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodeWork {
    Never,
    Todo,
    Queued,
}

impl CodeWork {
    pub(crate) const ALL: [(CodeWork, &'static str); 3] = [(CodeWork::Never, "Never"), (CodeWork::Todo, "To do"), (CodeWork::Queued, "Queued")];

    pub(crate) fn of(wire: &str) -> Self {
        match wire {
            "never" => CodeWork::Never,
            "queued" => CodeWork::Queued,
            _ => CodeWork::Todo,
        }
    }

    pub(crate) fn wire(self) -> &'static str {
        match self {
            CodeWork::Never => "never",
            CodeWork::Todo => "todo",
            CodeWork::Queued => "queued",
        }
    }
}

/// Under the code-work choice; `limit` is the Board's, how many tickets work at once.
pub(crate) fn code_work_hint(limit: usize) -> String {
    format!("Queued starts on its own when a slot frees ({limit} at once; a ticket that needs you keeps its slot). To do waits for you to press Start.")
}

/// The changes to a ticket the bot filed that can wake it, as (wire, label).
pub(crate) const TICKET_WAKES: [(&str, &str); 3] = [("merged", "Merged"), ("failed", "Failed"), ("closed", "Closed by you")];

pub(crate) const OPEN_AT_ONCE: std::ops::RangeInclusive<u32> = 1..=12;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Change {
    Name(String),
    Face(ui::Face),
    Paused(bool),
    Model(String),
    Effort(String),
    Access(String),
    CodeWork(CodeWork),
    OpenAtOnce(i32),
    /// The switch for a ticket change, by wire name: on wakes the bot.
    Wake(String, bool),
}

pub(crate) fn patch(bot: &BotInfo, change: Change) -> Option<BotPatch> {
    let p = match change {
        Change::Name(n) => {
            let n = n.trim();
            if n.is_empty() || n == bot.name {
                return None;
            }
            BotPatch { name: Some(n.into()), ..Default::default() }
        }
        Change::Face(f) if f.encode() != bot.avatar => BotPatch { avatar: Some(f.encode()), ..Default::default() },
        Change::Paused(p) if p != bot.paused => BotPatch { paused: Some(p), ..Default::default() },
        Change::Model(m) if m != bot.model => BotPatch { model: Some(m), ..Default::default() },
        Change::Effort(e) if e != bot.effort => BotPatch { effort: Some(e), ..Default::default() },
        Change::Access(a) if a != bot.access => BotPatch { access: Some(a), ..Default::default() },
        Change::CodeWork(w) if w != CodeWork::of(&bot.code_work) => BotPatch { code_work: Some(w.wire().into()), ..Default::default() },
        Change::OpenAtOnce(step) => {
            let now = bot.open_at_once;
            let next = now.saturating_add_signed(step).clamp(*OPEN_AT_ONCE.start(), *OPEN_AT_ONCE.end());
            if next == now {
                return None;
            }
            BotPatch { open_at_once: Some(next), ..Default::default() }
        }
        Change::Wake(name, on) if wakes(bot, &name) != on => {
            let mut quiet: Vec<String> = bot.ticket_quiet.iter().filter(|q| **q != name).cloned().collect();
            if !on {
                quiet.push(name);
            }
            BotPatch { ticket_quiet: Some(quiet), ..Default::default() }
        }
        _ => return None,
    };
    Some(p)
}

pub(crate) fn wakes(bot: &BotInfo, name: &str) -> bool {
    !bot.ticket_quiet.iter().any(|q| q == name)
}

/// Where one of a bot's skills stands with its owner.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SkillState {
    /// The bot proposed it (`propose_skill`); it is a draft, never a file, until the owner accepts it.
    Proposed {
        draft: String,
        why: String,
    },
    /// Its file changed since the owner approved it, or was never approved: runs don't load it.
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
            SkillState::Unapproved { .. } => "Runs don't get it until you approve it".into(),
            SkillState::Approved => "Approved".into(),
        }
    }

    /// Its file, to read; a proposal has none yet.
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

/// `bot`'s skills and the skills it proposed that wait on the owner, what waits first, then by name.
/// The proposal shown, while it is still open: pocketd keeps an accepted or dismissed one in `drafts` with its new
/// status.
pub(crate) fn open_draft(shown: Option<String>, drafts: &[Draft]) -> Option<String> {
    shown.filter(|id| drafts.iter().any(|d| &d.id == id && d.status == "open"))
}

pub(crate) fn skill_rows(bot: &str, skills: &[Skill], drafts: &[Draft]) -> Vec<SkillRow> {
    let proposed = drafts.iter().filter(|d| d.bot_id == bot && d.kind == "skill" && d.status == "open").map(|d| SkillRow {
        name: d.body.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        state: SkillState::Proposed { draft: d.id.clone(), why: d.why.clone() },
    });
    let files = skills
        .iter()
        .map(|s| SkillRow { name: s.name.clone(), state: if s.approved { SkillState::Approved } else { SkillState::Unapproved { sha: s.sha.clone() } } });
    let mut rows: Vec<SkillRow> = proposed.chain(files).collect();
    rows.sort_by(|a, b| rank(&a.state).cmp(&rank(&b.state)).then_with(|| a.name.cmp(&b.name)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn bot() -> BotInfo {
        BotInfo { id: "bot_ci".into(), name: "CI Watch".into(), access: "ask".into(), code_work: "todo".into(), open_at_once: 3, ..Default::default() }
    }

    #[test]
    fn a_new_name_is_trimmed_and_an_empty_or_unchanged_one_sends_nothing() {
        let b = bot();
        assert_eq!(patch(&b, Change::Name("  Release watch ".into())), Some(BotPatch { name: Some("Release watch".into()), ..Default::default() }));
        assert_eq!(patch(&b, Change::Name("   ".into())), None);
        assert_eq!(patch(&b, Change::Name("CI Watch ".into())), None);
    }

    #[test]
    fn a_face_is_sent_as_the_avatar_unless_the_bot_already_wears_it() {
        let mut b = bot();
        let face = ui::Face { eyes: ui::Eyes::ALL[1], tone: ui::FaceTone::ALL[2] };
        assert_eq!(patch(&b, Change::Face(face)), Some(BotPatch { avatar: Some(face.encode()), ..Default::default() }));
        b.avatar = face.encode();
        assert_eq!(patch(&b, Change::Face(face)), None);
        b.avatar = "🤖".into();
        assert!(patch(&b, Change::Face(face)).is_some());
    }

    #[test]
    fn pausing_sends_only_a_change_of_state() {
        let mut b = bot();
        assert_eq!(patch(&b, Change::Paused(true)), Some(BotPatch { paused: Some(true), ..Default::default() }));
        assert_eq!(patch(&b, Change::Paused(false)), None);
        b.paused = true;
        assert_eq!(patch(&b, Change::Paused(false)), Some(BotPatch { paused: Some(false), ..Default::default() }));
    }

    #[test]
    fn a_proposal_shown_closes_once_it_leaves_the_drafts() {
        let mut drafts = vec![Draft { id: "d1".into(), status: "open".into(), ..Default::default() }];
        assert_eq!(open_draft(Some("d1".into()), &drafts), Some("d1".into()));
        assert_eq!(open_draft(Some("d1".into()), &[]), None);
        drafts[0].status = "accepted".into();
        assert_eq!(open_draft(Some("d1".into()), &drafts), None);
    }

    #[test]
    fn turning_a_ticket_change_off_adds_it_to_the_quiet_list_and_on_takes_it_out() {
        let mut b = bot();
        assert_eq!(patch(&b, Change::Wake("closed".into(), false)), Some(BotPatch { ticket_quiet: Some(vec!["closed".into()]), ..Default::default() }));
        b.ticket_quiet = vec!["closed".into()];
        assert!(!wakes(&b, "closed"));
        assert_eq!(patch(&b, Change::Wake("closed".into(), true)), Some(BotPatch { ticket_quiet: Some(vec![]), ..Default::default() }));
        assert_eq!(patch(&b, Change::Wake("closed".into(), false)), None);
    }

    #[test]
    fn open_at_once_steps_between_one_and_twelve() {
        let mut b = bot();
        assert_eq!(patch(&b, Change::OpenAtOnce(1)).and_then(|p| p.open_at_once), Some(4));
        b.open_at_once = 12;
        assert_eq!(patch(&b, Change::OpenAtOnce(1)), None);
        b.open_at_once = 1;
        assert_eq!(patch(&b, Change::OpenAtOnce(-1)), None);
    }

    #[test]
    fn picking_where_tickets_land_sends_only_a_new_choice() {
        let b = bot();
        assert_eq!(patch(&b, Change::CodeWork(CodeWork::Todo)), None);
        assert_eq!(patch(&b, Change::CodeWork(CodeWork::Queued)), Some(BotPatch { code_work: Some("queued".into()), ..Default::default() }));
        assert_eq!(CodeWork::of(""), CodeWork::Todo);
        assert_eq!(patch(&b, Change::Model("opus".into())), Some(BotPatch { model: Some("opus".into()), ..Default::default() }));
        assert_eq!(patch(&b, Change::Access("ask".into())), None);
    }

    #[test]
    fn proposed_skills_come_first_then_unapproved_then_approved() {
        let skills = [Skill { name: "deploy".into(), sha: "a1".into(), approved: true }, Skill { name: "audit".into(), sha: "b2".into(), approved: false }];
        let proposal = Draft {
            id: "drf_1".into(),
            bot_id: "bot_ci".into(),
            kind: "skill".into(),
            status: "open".into(),
            body: json!({"name": "triage"}),
            ..Default::default()
        };
        let other = Draft { bot_id: "bot_dep".into(), ..proposal.clone() };
        let rows = skill_rows("bot_ci", &skills, &[proposal, other]);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["triage", "audit", "deploy"]);
        assert_eq!(rows[0].path(), None);
        assert_eq!(rows[1].path().as_deref(), Some("skills/audit/SKILL.md"));
        assert_eq!(rows[1].state, SkillState::Unapproved { sha: "b2".into() });
    }
}
