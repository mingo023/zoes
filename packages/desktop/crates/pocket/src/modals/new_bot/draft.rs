//! The New bot dialog's values, its checks and the `bot.create` it sends, as a plain value the dialog renders.

#![expect(dead_code, reason = "task 50 builds the New bot dialog on it; this task writes the logic and its tests")]

use agents::bots::{BOT_EXISTS, BotError, BotInfo, NewBot, OWN_LOGIN_NOT_ACKNOWLEDGED, TemplateInfo};

/// The most an identity paragraph may hold, as Orca's purpose field.
pub(crate) const JOB_MAX: usize = 1000;

/// Shown when the owner picks their own GitHub login for a bot (Decisions 22-24).
pub(crate) const OWN_LOGIN_WARNING: &str = "Pushes, comments and pull requests go out under your own GitHub account. The guard blocks the writes it can read, but it is a seatbelt, not a sandbox: a script it runs, a build tool or an MCP server with its own token can still act as you. Pull requests are authored by you, so a repo that requires a review needs a second reviewer.";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Identity {
    #[default]
    App,
    Owner,
}

impl Identity {
    pub(crate) fn wire(self) -> &'static str {
        match self {
            Identity::App => "app",
            Identity::Owner => "owner",
        }
    }
}

/// What the New bot dialog holds besides its two text fields (name, identity paragraph).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Draft {
    /// The host it runs on; `None` is this Mac.
    pub host: Option<String>,
    /// The project's path on that host.
    pub project: Option<String>,
    pub template: Option<String>,
    /// An emoji from `PIXEL_PACK`; `None` shows its initials.
    pub avatar: Option<String>,
    pub identity: Identity,
    pub acked: bool,
    /// Create was pressed once: problems show from then on.
    pub tried: bool,
    /// The name pocketd answered `bot_exists` for.
    pub taken: Option<String>,
    /// The request id of the `bot.create` in flight.
    pub pending: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Problem {
    NoName,
    NameTaken,
    JobTooLong(usize),
    NotAcknowledged,
}

impl Problem {
    pub(crate) fn text(&self) -> String {
        match self {
            Problem::NoName => "Add a name".into(),
            Problem::NameTaken => "Another bot already has that name.".into(),
            Problem::JobTooLong(n) => format!("Too long \u{b7} {n}/{JOB_MAX}"),
            Problem::NotAcknowledged => "Tick the box to use your own login".into(),
        }
    }

    /// Whether it shows under the name (else under its own field).
    pub(crate) fn on_name(&self) -> bool {
        matches!(self, Problem::NoName | Problem::NameTaken)
    }
}

/// What keeps `d` from being created, in the order the dialog shows them.
pub(crate) fn problems(d: &Draft, name: &str, job: &str, bots: &[BotInfo]) -> Vec<Problem> {
    let name = name.trim();
    let mut out = Vec::new();
    if name.is_empty() {
        out.push(Problem::NoName);
    } else if d.taken.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(name)) || bots.iter().any(|b| b.name.eq_ignore_ascii_case(name)) {
        out.push(Problem::NameTaken);
    }
    let len = job.trim().chars().count();
    if len > JOB_MAX {
        out.push(Problem::JobTooLong(len));
    }
    if d.identity == Identity::Owner && !d.acked {
        out.push(Problem::NotAcknowledged);
    }
    out
}

/// The `bot.create` for `d`; an empty job is left out, so pocketd writes its starter soul.
pub(crate) fn request(d: &Draft, name: &str, job: &str) -> NewBot {
    let job = job.trim();
    NewBot {
        name: name.trim().to_string(),
        host_id: d.host.clone(),
        project: d.project.clone(),
        template: d.template.clone(),
        job: (!job.is_empty()).then(|| job.to_string()),
        avatar: d.avatar.clone(),
        github_identity: Some(d.identity.wire().to_string()),
        ack_own_login: d.identity == Identity::Owner && d.acked,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Outcome {
    /// Not a reply to the form's request.
    NotMine,
    Created,
    /// The form shows it inline (a taken name, own login not acknowledged).
    Shown,
    /// Any other refusal, shown as a toast with pocketd's message.
    Failed(String),
}

/// Applies pocketd's reply (`error` is `None` for an ack) to the form's pending `bot.create`; `name` is what was sent.
pub(crate) fn on_reply(d: &mut Draft, name: &str, request: &str, error: Option<&BotError>) -> Outcome {
    if d.pending.as_deref() != Some(request) {
        return Outcome::NotMine;
    }
    d.pending = None;
    let Some(err) = error else { return Outcome::Created };
    match err.code.as_str() {
        BOT_EXISTS => {
            d.taken = Some(name.trim().to_string());
            d.tried = true;
            Outcome::Shown
        }
        OWN_LOGIN_NOT_ACKNOWLEDGED => {
            d.acked = false;
            d.tried = true;
            Outcome::Shown
        }
        _ => Outcome::Failed(err.message.clone()),
    }
}

/// The bot a create just made: the newest named `name`, since names are unique per host but not across hosts.
pub(crate) fn created<'a>(bots: &'a [BotInfo], name: &str) -> Option<&'a BotInfo> {
    bots.iter().filter(|b| b.name.eq_ignore_ascii_case(name.trim())).max_by_key(|b| b.created_at)
}

/// A one-member template's form: its member's name, and the template.
pub(crate) fn seed(t: &TemplateInfo) -> (Draft, String) {
    let name = t.members.first().map_or_else(|| t.name.clone(), |m| m.name.clone());
    (Draft { template: Some(t.id.clone()), ..Default::default() }, name)
}

#[cfg(test)]
mod tests {
    use super::{Draft, Identity, Outcome, Problem, created, on_reply, problems, request, seed};
    use agents::bots::{BOT_EXISTS, BotError, BotInfo, NewBot, TemplateInfo, TemplateMember};

    fn bot(name: &str, created_at: i64) -> BotInfo {
        BotInfo { id: format!("bot_{name}"), name: name.into(), created_at, ..Default::default() }
    }

    fn refused(request: &str, code: &str, message: &str) -> BotError {
        BotError { request: request.into(), code: code.into(), message: message.into(), ..Default::default() }
    }

    #[test]
    fn a_bot_with_no_name_asks_for_one() {
        assert_eq!(problems(&Draft::default(), "   ", "", &[]), vec![Problem::NoName]);
        assert_eq!(Problem::NoName.text(), "Add a name");
    }

    #[test]
    fn a_name_another_bot_has_is_taken_whatever_its_case() {
        let bots = [bot("SEO watcher", 1)];
        assert_eq!(problems(&Draft::default(), "seo WATCHER", "", &bots), vec![Problem::NameTaken]);
        assert_eq!(Problem::NameTaken.text(), "Another bot already has that name.");
    }

    #[test]
    fn a_name_pocketd_refused_stays_taken_until_it_changes() {
        let d = Draft { taken: Some("Scout".into()), ..Default::default() };
        assert_eq!(problems(&d, "Scout", "", &[]), vec![Problem::NameTaken]);
        assert!(problems(&d, "Scout 2", "", &[]).is_empty());
    }

    #[test]
    fn a_job_over_a_thousand_characters_is_too_long_and_says_by_how_much() {
        let job = "x".repeat(1004);
        assert_eq!(problems(&Draft::default(), "Scout", &job, &[]), vec![Problem::JobTooLong(1004)]);
        assert_eq!(Problem::JobTooLong(1004).text(), "Too long \u{b7} 1004/1000");
        assert!(problems(&Draft::default(), "Scout", &"x".repeat(1000), &[]).is_empty());
    }

    #[test]
    fn own_login_needs_the_warning_acknowledged() {
        let d = Draft { identity: Identity::Owner, ..Default::default() };
        assert_eq!(problems(&d, "Scout", "", &[]), vec![Problem::NotAcknowledged]);
        assert!(problems(&Draft { acked: true, ..d }, "Scout", "", &[]).is_empty());
    }

    #[test]
    fn the_request_trims_and_leaves_out_what_was_not_given() {
        let d = Draft { host: Some("h1".into()), project: Some("/code/site".into()), avatar: Some("\u{1f989}".into()), ..Default::default() };
        let want = NewBot {
            name: "SEO watcher".into(),
            host_id: Some("h1".into()),
            project: Some("/code/site".into()),
            avatar: Some("\u{1f989}".into()),
            github_identity: Some("app".into()),
            ..Default::default()
        };
        assert_eq!(request(&d, "  SEO watcher ", "   "), want);
    }

    #[test]
    fn the_job_and_own_login_go_out_with_the_acknowledgement() {
        let d = Draft { identity: Identity::Owner, acked: true, template: Some("tpl_seo".into()), ..Default::default() };
        let r = request(&d, "Scout", " Watches our search rankings. ");
        assert_eq!(r.job.as_deref(), Some("Watches our search rankings."));
        assert_eq!(r.github_identity.as_deref(), Some("owner"));
        assert!(r.ack_own_login);
        assert_eq!(r.template.as_deref(), Some("tpl_seo"));
    }

    #[test]
    fn a_reply_to_another_request_is_not_the_forms() {
        let mut d = Draft { pending: Some("botreq-1".into()), ..Default::default() };
        assert_eq!(on_reply(&mut d, "Scout", "botreq-2", None), Outcome::NotMine);
        assert_eq!(d.pending.as_deref(), Some("botreq-1"));
    }

    #[test]
    fn an_ack_means_created_and_a_taken_name_shows_under_the_name() {
        let mut d = Draft { pending: Some("botreq-1".into()), ..Default::default() };
        assert_eq!(on_reply(&mut d, "Scout", "botreq-1", None), Outcome::Created);
        assert_eq!(d.pending, None);

        let mut d = Draft { pending: Some("botreq-2".into()), ..Default::default() };
        let taken = refused("botreq-2", BOT_EXISTS, "taken");
        assert_eq!(on_reply(&mut d, "Scout", "botreq-2", Some(&taken)), Outcome::Shown);
        assert_eq!(d.taken.as_deref(), Some("Scout"));
        assert!(d.tried);
    }

    #[test]
    fn any_other_refusal_is_a_failure_with_pocketds_message() {
        let mut d = Draft { pending: Some("botreq-3".into()), ..Default::default() };
        let e = refused("botreq-3", "bad_request", "no such host");
        assert_eq!(on_reply(&mut d, "Scout", "botreq-3", Some(&e)), Outcome::Failed("no such host".into()));
        assert_eq!(d.pending, None);
    }

    #[test]
    fn the_created_bot_is_the_newest_with_that_name() {
        let bots = [bot("Scout", 5), bot("scout", 9), bot("Nova", 12)];
        assert_eq!(created(&bots, "SCOUT").map(|b| b.created_at), Some(9));
        assert_eq!(created(&bots, "Echo"), None);
    }

    #[test]
    fn a_one_member_template_seeds_its_member_name_and_the_template() {
        let t = TemplateInfo {
            id: "tpl_seo".into(),
            name: "SEO watcher".into(),
            members: vec![TemplateMember { key: "seo".into(), name: "SEO watcher".into(), ..Default::default() }],
            ..Default::default()
        };
        let (d, name) = seed(&t);
        assert_eq!(name, "SEO watcher");
        assert_eq!(d.template.as_deref(), Some("tpl_seo"));
        assert_eq!(d.identity, Identity::App);
    }
}
