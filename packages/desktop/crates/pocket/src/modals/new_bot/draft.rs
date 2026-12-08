//! The New bot dialog over plain data: its starting points, what it checks before sending, the `bot.create` it sends,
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
}

pub(crate) const TEMPLATES: [Template; 5] = [
    Template {
        title: "CI watcher",
        line: "Sorts failed CI",
        name: "CI Watch",
        job: "Every weekday at 9:00, checks failed CI on main, sorts each failure into flaky or broken, and files a fix for flaky tests.",
        face: Face { eyes: Eyes::Mascot, tone: FaceTone::Sage },
    },
    Template {
        title: "Dep reviewer",
        line: "Reviews Renovate",
        name: "Dep Review",
        job: "Reviews the PRs Renovate opens and tells me which are safe to merge.",
        face: Face { eyes: Eyes::Dots, tone: FaceTone::Plum },
    },
    Template {
        title: "Release notes",
        line: "From merged PRs",
        name: "Release Notes",
        job: "Drafts release notes from the PRs merged since the last release.",
        face: Face { eyes: Eyes::Sleepy, tone: FaceTone::Ochre },
    },
    Template {
        title: "Morning brief",
        line: "Overnight changes",
        name: "Morning Brief",
        job: "Every weekday at 8:30, sums up what changed overnight: merged PRs, failed CI, and tickets that need me.",
        face: Face { eyes: Eyes::Round, tone: FaceTone::Teal },
    },
    Template { title: "Blank", line: "Start from a chat", name: "", job: "", face: Face { eyes: Eyes::Mascot, tone: FaceTone::Graphite } },
];

/// The Bots page's empty state offers these, in longer words; one that is also a dialog card opens New bot on it.
pub(crate) const EMPTY_STARTS: [Template; 4] = [
    Template { title: "CI watcher", line: "Sorts failed CI and files a fix for flaky tests", ..TEMPLATES[0] },
    Template { title: "Dependency reviewer", line: "Reviews the PRs Renovate opens", ..TEMPLATES[1] },
    Template { title: "Release notes", line: "Drafts notes from merged PRs", ..TEMPLATES[2] },
    Template {
        title: "Issue triage",
        line: "Labels new GitHub issues",
        name: "Issue Triage",
        job: "Labels each new GitHub issue and asks me about the ones it can't place.",
        face: Face { eyes: Eyes::Wink, tone: FaceTone::Slate },
    },
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Draft {
    pub(crate) template: Option<usize>,
    pub(crate) face: Face,
    pub(crate) code_work: CodeWork,
}

impl Default for Draft {
    /// A new bot files into To do, as pocketd makes it.
    fn default() -> Self {
        Draft { template: None, face: Face::default(), code_work: CodeWork::Todo }
    }
}

/// The `bot.create` for `name` and `job`, or why it can't go: no name, or another bot's, ignoring case.
pub(crate) fn request(draft: &Draft, name: &str, job: &str, bots: &[BotInfo]) -> Result<NewBot, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A bot needs a name.".into());
    }
    if bots.iter().any(|b| b.name.trim().eq_ignore_ascii_case(name)) {
        return Err(format!("{name} is taken. Pick another name."));
    }
    let job = job.trim();
    Ok(NewBot { name: name.into(), job: (!job.is_empty()).then(|| job.into()), avatar: Some(draft.face.encode()), ..Default::default() })
}

/// The automation the dialog turns into a bot, as much of it as the dialog shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FromAutomation {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) webhook: bool,
}

/// The `bot.create` that turns `from` into a bot named `name`: pocketd takes its prompt as the job.
pub(crate) fn turn_request(draft: &Draft, name: &str, from: &FromAutomation, bots: &[BotInfo]) -> Result<NewBot, String> {
    request(draft, name, "", bots).map(|req| NewBot { automation_id: Some(from.id.clone()), ..req })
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
}
