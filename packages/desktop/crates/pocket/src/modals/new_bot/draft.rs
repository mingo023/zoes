//! The Create bot screen over plain data: its starting points, what it checks before sending, the `bot.create` it sends,
//! and the patch that follows once pocketd lists the bot.

use crate::bots::soul::settings::CodeWork;
use agents::bots::{BotInfo, BotPatch, NewBot};
use ui::{Eyes, Face, FaceTone};

pub(crate) struct Template {
    pub(crate) title: &'static str,
    pub(crate) line: &'static str,
    pub(crate) name: &'static str,
    pub(crate) job: &'static str,
    pub(crate) face: Face,
    pub(crate) code_work: CodeWork,
}

pub(crate) const TEMPLATES: [Template; 5] = [
    Template {
        title: "CI watcher",
        line: "Sorts failed CI",
        name: "CI Watch",
        job: "Every weekday at 9:00, checks failed CI on main, sorts each failure into flaky or broken, and files a fix for flaky tests.",
        face: Face { eyes: Eyes::Mascot, tone: FaceTone::Sage },
        code_work: CodeWork::Todo,
    },
    Template {
        title: "Dep reviewer",
        line: "Reviews Renovate",
        name: "Dep Review",
        job: "Reviews the PRs Renovate opens and tells me which are safe to merge.",
        face: Face { eyes: Eyes::Dots, tone: FaceTone::Plum },
        code_work: CodeWork::Never,
    },
    Template {
        title: "Release notes",
        line: "From merged PRs",
        name: "Release Notes",
        job: "Drafts release notes from the PRs merged since the last release.",
        face: Face { eyes: Eyes::Sleepy, tone: FaceTone::Ochre },
        code_work: CodeWork::Never,
    },
    Template {
        title: "Morning brief",
        line: "Overnight changes",
        name: "Morning Brief",
        job: "Every weekday at 8:30, sums up what changed overnight: merged PRs, failed CI, and tickets that need me.",
        face: Face { eyes: Eyes::Round, tone: FaceTone::Teal },
        code_work: CodeWork::Never,
    },
    Template {
        title: "Blank",
        line: "Start from a chat",
        name: "",
        job: "",
        face: Face { eyes: Eyes::Mascot, tone: FaceTone::Graphite },
        code_work: CodeWork::Todo,
    },
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Draft {
    pub(crate) template: Option<usize>,
    pub(crate) face: Face,
    pub(crate) code_work: CodeWork,
    /// The path of the project the bot belongs to; none makes a bot of no project.
    pub(crate) project: Option<String>,
}

impl Default for Draft {
    /// A new bot files into To do, as pocketd makes it.
    fn default() -> Self {
        Draft { template: None, face: Face::default(), code_work: CodeWork::Todo, project: None }
    }
}

impl Draft {
    /// The draft once card `card` is picked: its face and code work replace the choices made, the project stays.
    pub(crate) fn picked(&self, card: usize) -> Draft {
        let t = &TEMPLATES[card];
        Draft { template: Some(card), face: t.face, code_work: t.code_work, project: self.project.clone() }
    }

    /// The card still selected: it stays only while the fields it filled are its own, so editing one clears it.
    pub(crate) fn selection(&self, name: &str, job: &str) -> Option<usize> {
        self.template.filter(|&card| {
            let t = &TEMPLATES[card];
            t.name == name && t.job == job && t.face == self.face && t.code_work == self.code_work
        })
    }
}

/// The card `t` is, among the Create bot screen's own.
pub(crate) fn card_of(t: &Template) -> Option<usize> {
    TEMPLATES.iter().position(|card| card.name == t.name)
}

/// The `bot.create` for `name` and `job` in the draft's project, or why it can't go: no name, or another bot's, ignoring case.
pub(crate) fn request(draft: &Draft, name: &str, job: &str, bots: &[BotInfo]) -> Result<NewBot, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A bot needs a name.".into());
    }
    if bots.iter().any(|b| b.name.trim().eq_ignore_ascii_case(name)) {
        return Err(format!("{name} is taken. Pick another name."));
    }
    let job = job.trim();
    Ok(NewBot {
        name: name.into(),
        job: (!job.is_empty()).then(|| job.into()),
        project: draft.project.clone(),
        avatar: Some(draft.face.encode()),
        ..Default::default()
    })
}

/// The automation the dialog turns into a bot, as much of it as the dialog shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FromAutomation {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) webhook: bool,
}

/// The `bot.create` that turns `from` into a bot named `name`: pocketd takes its prompt as the job and its folder as
/// the project.
pub(crate) fn turn_request(draft: &Draft, name: &str, from: &FromAutomation, bots: &[BotInfo]) -> Result<NewBot, String> {
    request(draft, name, "", bots).map(|req| NewBot { automation_id: Some(from.id.clone()), project: None, ..req })
}

/// The face Shuffle gives for `seed`.
pub(crate) fn shuffled(seed: u64) -> Face {
    let n = seed as usize;
    Face { eyes: Eyes::ALL[n % Eyes::ALL.len()], tone: FaceTone::ALL[n / Eyes::ALL.len() % FaceTone::ALL.len()] }
}

/// What `bot.create` can't carry, sent as a `bot.update` once the bot is listed.
pub(crate) fn follow_up(draft: &Draft) -> Option<BotPatch> {
    (draft.code_work != CodeWork::Todo).then(|| BotPatch { code_work: Some(draft.code_work.wire().into()), ..Default::default() })
}

/// What a `bot.create` was asked for, held until pocketd answers it: the form may change or close meanwhile.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Submitted {
    pub(crate) name: String,
    pub(crate) follow_up: Option<BotPatch>,
}

impl Submitted {
    pub(crate) fn of(draft: &Draft, name: &str) -> Self {
        Self { name: name.trim().to_string(), follow_up: follow_up(draft) }
    }
}

/// The bot a create named `name` made: the newest of that name.
pub(crate) fn created<'a>(bots: &'a [BotInfo], name: &str) -> Option<&'a BotInfo> {
    bots.iter().filter(|b| b.name.trim().eq_ignore_ascii_case(name.trim())).max_by_key(|b| b.created_at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str, created_at: i64) -> BotInfo {
        BotInfo { id: format!("bot_{created_at}"), name: name.into(), created_at, ..Default::default() }
    }

    #[test]
    fn a_new_bot_sends_its_name_job_and_face() {
        let draft = Draft { face: Face { eyes: Eyes::Round, tone: FaceTone::Teal }, ..Default::default() };
        let sent = request(&draft, "  Morning Brief ", " Sums up the night. ", &[]).unwrap();
        assert_eq!(
            sent,
            NewBot { name: "Morning Brief".into(), job: Some("Sums up the night.".into()), avatar: Some("face:round:teal".into()), ..Default::default() }
        );
        assert_eq!(request(&draft, "Blank", "  ", &[]).unwrap().job, None);
    }

    #[test]
    fn a_name_that_is_empty_or_taken_is_refused() {
        let draft = Draft::default();
        assert_eq!(request(&draft, " ", "", &[]), Err("A bot needs a name.".into()));
        assert_eq!(request(&draft, "ci watch", "", &[named("CI Watch", 1)]), Err("ci watch is taken. Pick another name.".into()));
    }

    #[test]
    fn only_a_choice_other_than_to_do_follows_the_create() {
        assert_eq!(follow_up(&Draft::default()), None);
        let queued = Draft { code_work: CodeWork::Queued, ..Default::default() };
        assert_eq!(follow_up(&queued), Some(BotPatch { code_work: Some("queued".into()), ..Default::default() }));
        let never = Draft { code_work: CodeWork::Never, ..Default::default() };
        assert_eq!(follow_up(&never).and_then(|p| p.code_work).as_deref(), Some("never"));
    }

    #[test]
    fn a_submitted_create_keeps_the_choice_and_name_it_was_asked_with() {
        let queued = Draft { code_work: CodeWork::Queued, ..Default::default() };
        assert_eq!(Submitted::of(&queued, " Scout "), Submitted { name: "Scout".into(), follow_up: follow_up(&queued) });
        assert_eq!(Submitted::of(&queued, "Scout").follow_up.and_then(|p| p.code_work).as_deref(), Some("queued"));
    }

    #[test]
    fn the_created_bot_is_the_newest_of_its_name() {
        let bots = [named("Scout", 1), named("Other", 5), named("scout", 3)];
        assert_eq!(created(&bots, "Scout").map(|b| b.id.as_str()), Some("bot_3"));
        assert!(created(&bots, "Nova").is_none());
    }

    #[test]
    fn turning_an_automation_into_a_bot_names_it_and_sends_no_job() {
        let from = FromAutomation { id: "auto_1".into(), name: "Triage new GitHub issues".into(), webhook: true };
        let sent = turn_request(&Draft::default(), " Issue Triage ", &from, &[]).unwrap();
        assert_eq!((sent.name.as_str(), sent.job, sent.automation_id.as_deref()), ("Issue Triage", None, Some("auto_1")));
        assert!(turn_request(&Draft::default(), "", &from, &[]).is_err());
    }

    #[test]
    fn shuffle_reaches_every_eyes_and_tone() {
        let faces: Vec<Face> = (0..64).map(shuffled).collect();
        assert!(Eyes::ALL.iter().all(|e| faces.iter().any(|f| f.eyes == *e)));
        assert!(FaceTone::ALL.iter().all(|t| faces.iter().any(|f| f.tone == *t)));
    }

    #[test]
    fn a_bot_in_a_project_sends_its_path_and_one_in_none_sends_nothing() {
        let draft = Draft { project: Some("/Users/me/code/app".into()), ..Default::default() };
        assert_eq!(request(&draft, "Scout", "", &[]).unwrap().project.as_deref(), Some("/Users/me/code/app"));
        assert_eq!(request(&Draft::default(), "Scout", "", &[]).unwrap().project, None);
    }

    #[test]
    fn an_automation_turned_into_a_bot_takes_its_project_from_the_automation() {
        let from = FromAutomation { id: "auto_1".into(), name: "Triage".into(), webhook: false };
        let draft = Draft { project: Some("/Users/me/code/app".into()), ..Default::default() };
        assert_eq!(turn_request(&draft, "Triage", &from, &[]).unwrap().project, None);
    }

    #[test]
    fn picking_a_card_sets_its_face_and_code_work_and_keeps_the_project() {
        let before = Draft { code_work: CodeWork::Queued, project: Some("/p".into()), ..Default::default() };
        let after = before.picked(1);
        assert_eq!((after.template, after.face, after.code_work), (Some(1), TEMPLATES[1].face, TEMPLATES[1].code_work));
        assert_eq!(after.project.as_deref(), Some("/p"));
    }

    #[test]
    fn a_card_stays_selected_while_the_name_and_job_are_its_own() {
        let t = &TEMPLATES[0];
        let draft = Draft::default().picked(0);
        assert_eq!(draft.selection(t.name, t.job), Some(0));
        assert_eq!(Draft::default().selection(t.name, t.job), None);
    }

    #[test]
    fn editing_the_name_or_the_job_clears_the_selected_card() {
        let t = &TEMPLATES[0];
        let draft = Draft::default().picked(0);
        assert_eq!(draft.selection("CI Watcher", t.job), None);
        assert_eq!(draft.selection(t.name, "Checks CI."), None);
        let cleared = Draft { template: draft.selection("CI Watcher", t.job), ..draft };
        assert_eq!(cleared.selection(t.name, t.job), None);
    }

    #[test]
    fn changing_the_face_or_the_code_work_clears_the_selected_card() {
        let t = &TEMPLATES[0];
        let draft = Draft::default().picked(0);
        let other_tone = Face { tone: FaceTone::Rose, ..draft.face };
        assert_eq!(Draft { face: other_tone, ..draft.clone() }.selection(t.name, t.job), None);
        assert_eq!(Draft { code_work: CodeWork::Queued, ..draft }.selection(t.name, t.job), None);
    }

    #[test]
    fn the_blank_card_is_selected_until_something_is_typed() {
        let blank = TEMPLATES.len() - 1;
        let draft = Draft::default().picked(blank);
        assert_eq!(draft.selection("", ""), Some(blank));
        assert_eq!(draft.selection("S", ""), None);
    }
}
