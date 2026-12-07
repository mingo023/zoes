//! What the Wakes view and editor show and send, over plain data: a wake's title and lines, the ticket wake's
//! switch, and the automation a schedule saves as.

use crate::automations::glyph;
use crate::automations::logic::{stamp, when_label};
use crate::bots::soul::settings::TICKET_WAKES;
use agents::automations::{Automation, AutomationDraft, Run, Schedule};
use agents::bots::BotInfo;
use chrono::TimeZone;
use std::fmt::Display;

pub(crate) fn title(s: &Schedule) -> String {
    match s {
        Schedule::Webhook => "When its webhook is called".into(),
        s => when_label(s),
    }
}

pub(crate) fn meta(s: &Schedule) -> &'static str {
    match s {
        Schedule::Webhook => "Webhook · results in a new chat each time",
        _ => "Schedule · results in a new chat each time",
    }
}

/// "today 09:00" from `stamp`'s "Today 09:00"; a weekday or date keeps its capital.
fn in_line<Tz: TimeZone>(ms: i64, now: i64, tz: &Tz) -> String
where
    Tz::Offset: Display,
{
    let s = stamp(ms, now, tz);
    match ["Today", "Yesterday", "Tomorrow"].iter().any(|d| s.starts_with(d)) {
        true => s[..1].to_lowercase() + &s[1..],
        false => s,
    }
}

/// "Done today 09:00 · next tomorrow 09:00", or "Not woken yet" before its first run.
pub(crate) fn status_line<Tz: TimeZone>(a: &Automation, last: Option<&Run>, now: i64, tz: &Tz) -> String
where
    Tz::Offset: Display,
{
    let ran = match last {
        Some(r) => format!("{} {}", glyph::label(r.status), in_line(r.started_at, now, tz)).trim().to_string(),
        None => "Not woken yet".into(),
    };
    match a.enabled && a.next_run_at > 0 {
        true => format!("{ran} · next {}", in_line(a.next_run_at, now, tz)),
        false => ran,
    }
}

fn or_list(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// Names the changes that wake the bot; with none, the ones its switch turns back on.
pub(crate) fn ticket_title(quiet: &[String]) -> String {
    let short = |label: &'static str| label.split(' ').next().unwrap_or(label);
    let waking: Vec<&str> = TICKET_WAKES.iter().filter(|(w, _)| !quiet.iter().any(|q| q == w)).map(|(_, l)| short(l)).collect();
    let named = if waking.is_empty() { TICKET_WAKES.map(|(_, l)| short(l)).to_vec() } else { waking };
    format!("When a ticket I filed is {}", or_list(&named))
}

pub(crate) fn ticket_on(quiet: &[String]) -> bool {
    TICKET_WAKES.iter().any(|(w, _)| !quiet.iter().any(|q| q == w))
}

/// The `ticketQuiet` the switch sends: on, every change wakes the bot; off, none does.
pub(crate) fn ticket_switch(on: bool) -> Vec<String> {
    if on { Vec::new() } else { TICKET_WAKES.map(|(w, _)| w.to_string()).to_vec() }
}

/// The automation as `automation.save` takes it back, kept as it is.
pub(crate) fn draft_of(a: &Automation) -> AutomationDraft {
    AutomationDraft {
        id: Some(a.id.clone()),
        name: a.name.clone(),
        prompt: a.prompt.clone(),
        provider: a.provider.clone(),
        folder: a.folder.clone(),
        schedule: a.schedule.clone(),
        enabled: a.enabled,
        access: a.access.clone(),
        new_worktree: a.new_worktree,
        base: a.base.clone(),
        model: a.model.clone(),
        effort: a.effort.clone(),
        bot_id: String::new(),
    }
}

/// Off, so the owner turns the copy on deliberately.
/// None for a webhook wake: its endpoint is made by the bot's own tool, so a copy would have none.
pub(crate) fn duplicate(a: &Automation) -> Option<AutomationDraft> {
    (a.schedule != Schedule::Webhook).then(|| AutomationDraft { id: None, bot_id: a.bot_id.clone(), enabled: false, ..draft_of(a) })
}

/// What a schedule saves: a new wake of `bot`, or `editing` on the new schedule. A wake still named for its old
/// schedule takes the new one's name.
pub(crate) fn schedule_draft(bot: &BotInfo, editing: Option<&Automation>, schedule: Schedule) -> Result<AutomationDraft, String> {
    if editing.is_none() && bot.project.is_empty() {
        return Err(format!("{} has no project, so a schedule has nowhere to run.", bot.name));
    }
    let name = title(&schedule);
    let draft = match editing {
        Some(a) => {
            let name = if a.name == title(&a.schedule) { name } else { a.name.clone() };
            AutomationDraft { name, schedule, ..draft_of(a) }
        }
        None => AutomationDraft {
            id: None,
            prompt: format!("You woke on your schedule ({name}). Do your job as your soul says."),
            name,
            provider: "claude".into(),
            folder: bot.project.clone(),
            schedule,
            enabled: true,
            access: String::new(),
            new_worktree: false,
            base: String::new(),
            model: String::new(),
            effort: String::new(),
            bot_id: bot.id.clone(),
        },
    };
    draft.problem().map_or(Ok(draft), |p| Err(p.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, TimeZone};

    fn tz() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    fn at(d: u32, h: u32) -> i64 {
        tz().with_ymd_and_hms(2026, 12, d, h, 0, 0).unwrap().timestamp_millis()
    }

    fn weekdays() -> Schedule {
        Schedule::Days { days: vec![1, 2, 3, 4, 5], time: "09:00".into() }
    }

    fn wake(schedule: Schedule) -> Automation {
        serde_json::from_value(serde_json::json!({"id": "au1", "name": title(&schedule), "prompt": "Do your job.", "provider": "claude", "folder": "/app", "schedule": schedule, "enabled": true, "botId": "bot_ci"})).unwrap()
    }

    fn run(status: &str, started_at: i64) -> Run {
        serde_json::from_value(serde_json::json!({"id": "r1", "automationId": "au1", "status": status, "trigger": "schedule", "startedAt": started_at}))
            .unwrap()
    }

    fn bot() -> BotInfo {
        BotInfo { id: "bot_ci".into(), name: "CI Watch".into(), project: "/app".into(), ..Default::default() }
    }

    #[test]
    fn a_wake_is_titled_by_its_schedule_and_a_webhook_by_its_call() {
        assert_eq!(title(&weekdays()), "Weekdays at 09:00");
        assert_eq!(title(&Schedule::Interval { every_min: 30 }), "Every 30 minutes");
        assert_eq!(title(&Schedule::Webhook), "When its webhook is called");
        assert_eq!(meta(&Schedule::Webhook), "Webhook · results in a new chat each time");
    }

    #[test]
    fn the_status_line_says_how_the_last_run_went_and_when_the_next_one_is() {
        let now = at(2, 12);
        let mut a = wake(weekdays());
        a.next_run_at = at(3, 9);
        assert_eq!(status_line(&a, Some(&run("succeeded", at(2, 9))), now, &tz()), "Done today 09:00 · next tomorrow 09:00");
        assert_eq!(status_line(&a, None, now, &tz()), "Not woken yet · next tomorrow 09:00");
        a.enabled = false;
        assert_eq!(status_line(&a, Some(&run("failed", at(1, 14))), now, &tz()), "Failed yesterday 14:00");
    }

    #[test]
    fn the_ticket_wake_names_the_changes_that_wake_it() {
        assert_eq!(ticket_title(&[]), "When a ticket I filed is Merged, Failed or Closed");
        assert_eq!(ticket_title(&["closed".into()]), "When a ticket I filed is Merged or Failed");
        assert_eq!(ticket_title(&["merged".into(), "closed".into()]), "When a ticket I filed is Failed");
        assert_eq!(ticket_title(&ticket_switch(false)), "When a ticket I filed is Merged, Failed or Closed");
    }

    #[test]
    fn the_ticket_switch_is_on_while_any_change_wakes_and_turns_all_of_them_on_or_off() {
        assert!(ticket_on(&["closed".into()]));
        assert!(!ticket_on(&ticket_switch(false)));
        assert!(ticket_on(&ticket_switch(true)));
        assert_eq!(ticket_switch(false), ["merged", "failed", "closed"]);
    }

    #[test]
    fn a_new_schedule_is_a_claude_wake_of_the_bot_in_its_project_told_to_do_its_job() {
        let d = schedule_draft(&bot(), None, weekdays()).unwrap();
        assert_eq!((d.id, d.bot_id.as_str(), d.folder.as_str(), d.provider.as_str()), (None, "bot_ci", "/app", "claude"));
        assert_eq!(
            (d.name.as_str(), d.prompt.as_str()),
            ("Weekdays at 09:00", "You woke on your schedule (Weekdays at 09:00). Do your job as your soul says.")
        );
    }

    #[test]
    fn an_edited_schedule_keeps_its_wake_and_takes_the_new_name_unless_it_was_renamed() {
        let fridays = Schedule::Days { days: vec![5], time: "17:00".into() };
        let d = schedule_draft(&bot(), Some(&wake(weekdays())), fridays.clone()).unwrap();
        assert_eq!((d.id.as_deref(), d.name.as_str(), d.prompt.as_str(), d.bot_id.as_str()), (Some("au1"), "Fridays at 17:00", "Do your job.", ""));
        let named = Automation { name: "Morning check".into(), ..wake(weekdays()) };
        assert_eq!(schedule_draft(&bot(), Some(&named), fridays).unwrap().name, "Morning check");
    }

    #[test]
    fn a_schedule_needs_a_project_a_day_and_a_time() {
        let none = BotInfo { project: String::new(), ..bot() };
        assert_eq!(schedule_draft(&none, None, weekdays()).unwrap_err(), "CI Watch has no project, so a schedule has nowhere to run.");
        let no_days = Schedule::Days { days: vec![], time: "09:00".into() };
        assert_eq!(schedule_draft(&bot(), None, no_days).unwrap_err(), "Pick at least one day");
        let bad_time = Schedule::Days { days: vec![1], time: "9am".into() };
        assert_eq!(schedule_draft(&bot(), None, bad_time).unwrap_err(), "Set a time as HH:MM");
    }

    #[test]
    fn a_wake_keeps_its_folder_when_its_bot_has_lost_its_project() {
        let lost = BotInfo { project: String::new(), ..bot() };
        let a = wake(weekdays());
        let d = schedule_draft(&lost, Some(&a), Schedule::Days { days: vec![5], time: "17:00".into() }).unwrap();
        assert_eq!(d.folder, a.folder);
        assert!(schedule_draft(&lost, None, weekdays()).is_err());
    }

    #[test]
    fn a_duplicate_is_a_new_wake_of_the_same_bot_turned_off() {
        let d = duplicate(&wake(weekdays())).unwrap();
        assert_eq!((d.id, d.bot_id.as_str(), d.name.as_str(), d.enabled), (None, "bot_ci", "Weekdays at 09:00", false));
        assert_eq!(duplicate(&wake(Schedule::Webhook)), None);
    }
}
