use super::{message, started};
use chat::{Row, Transcript};
use chrono::{Datelike as _, NaiveDate, TimeZone};
use gpui_kit::*;
use std::ops::Range;
use theme::*;

/// When `row` happened, for the rows a day's separator can sit above; a send still on its way is `pending`'s i-th.
pub(super) fn row_at(t: &Transcript, row: &Row, pending: impl Fn(usize) -> Option<i64>) -> Option<i64> {
    let at = match row {
        Row::Prompt { turn } | Row::Fold { turn } => t.turns.get(*turn).and_then(started),
        Row::Text { turn, block, .. } => message(t, *turn, *block).map(|m| m.at),
        Row::Pending(i) => pending(*i),
        _ => None,
    };
    at.filter(|at| *at > 0)
}

fn day_of<Tz: TimeZone>(ms: i64, tz: &Tz) -> Option<NaiveDate> {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(tz).date_naive())
}

/// Per row, when it is the first on a calendar day later than every row above it. Rows with no time carry none.
pub(super) fn starts<Tz: TimeZone>(times: impl IntoIterator<Item = Option<i64>>, tz: &Tz) -> Vec<Option<i64>> {
    let mut last: Option<NaiveDate> = None;
    times
        .into_iter()
        .map(|at| {
            let at = at?;
            let day = day_of(at, tz)?;
            let opens = last.is_none_or(|last| day > last);
            if opens {
                last = Some(day);
            }
            opens.then_some(at)
        })
        .collect()
}

/// The rows kept through a splice of `count` rows over the old `replaced` whose day opening differs from before, which
/// leaves their measured height wrong: rows loaded above can take a day's opening from the row that held it.
pub(super) fn reopened(old: &[Option<i64>], new: &[Option<i64>], replaced: &Range<usize>, count: usize) -> Vec<usize> {
    let was = |ix: usize| match ix {
        _ if ix < replaced.start => Some(ix),
        _ if ix < replaced.start + count => None,
        _ => (ix + replaced.len()).checked_sub(count),
    };
    (0..new.len()).filter(|ix| was(*ix).is_some_and(|was| old.get(was) != new.get(*ix))).collect()
}

/// "Today 7:34 AM", "Yesterday 9:02 AM", else "Mon, Dec 1 9:02 AM" (with the year when it isn't this one).
pub(super) fn label<Tz: TimeZone>(at: i64, now: i64, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let (Some(t), Some(n)) = (chrono::DateTime::from_timestamp_millis(at), chrono::DateTime::from_timestamp_millis(now)) else { return String::new() };
    let (t, n) = (t.with_timezone(tz), n.with_timezone(tz));
    let clock = t.format("%-I:%M %p");
    match n.date_naive().signed_duration_since(t.date_naive()).num_days() {
        0 => format!("Today {clock}"),
        1 => format!("Yesterday {clock}"),
        _ if t.year() == n.year() => t.format("%a, %b %-d %-I:%M %p").to_string(),
        _ => t.format("%a, %b %-d, %Y %-I:%M %p").to_string(),
    }
}

/// The line over the first row of a day.
pub(super) fn line(text: String) -> Div {
    div().w_full().flex().justify_center().pt(px(10.)).pb(px(16.)).text_size(px(13.)).line_height(px(16.)).text_color(TEXT_3).child(text)
}

#[cfg(test)]
mod tests {
    use super::{label, row_at, starts};
    use chat::{Block, Message, Row, Transcript, Turn};
    use chrono::{FixedOffset, TimeZone as _, Utc};

    fn utc() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    fn ms(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
        Utc.with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap().timestamp_millis()
    }

    #[test]
    fn a_separator_opens_each_calendar_day_once() {
        let times = [Some(ms(2026, 12, 7, 9, 0)), Some(ms(2026, 12, 7, 23, 59)), Some(ms(2026, 12, 8, 0, 1)), None, Some(ms(2026, 12, 8, 7, 34))];
        assert_eq!(starts(times, &utc()), [Some(ms(2026, 12, 7, 9, 0)), None, Some(ms(2026, 12, 8, 0, 1)), None, None]);
    }

    #[test]
    fn midnight_falls_where_the_reader_is() {
        let times = [Some(ms(2026, 12, 7, 22, 30)), Some(ms(2026, 12, 7, 23, 30))];
        let east = FixedOffset::east_opt(3600).unwrap();
        assert_eq!(starts(times, &east), [times[0], times[1]]);
        assert_eq!(starts(times, &utc()), [times[0], None]);
    }

    #[test]
    fn a_row_stamped_before_an_earlier_days_latest_opens_nothing() {
        let times = [Some(ms(2026, 12, 8, 1, 0)), Some(ms(2026, 12, 7, 23, 0)), Some(ms(2026, 12, 8, 2, 0))];
        assert_eq!(starts(times, &utc()), [times[0], None, None]);
    }

    #[test]
    fn rows_loaded_above_take_the_opening_from_the_row_that_held_it() {
        // Row 0 opened the day; two rows of the same day are loaded above it.
        let old = [Some(1), None, None];
        let new = [Some(1), None, None, None, None];
        assert_eq!(super::reopened(&old, &new, &(0..0), 2), [2]);
        // A row appended at the end changes none before it.
        assert!(super::reopened(&old, &[Some(1), None, None, None], &(3..3), 1).is_empty());
        // The rows replaced are new, not kept.
        assert!(super::reopened(&old, &[Some(1), Some(5)], &(1..3), 1).is_empty());
    }

    #[test]
    fn the_label_names_today_yesterday_or_the_date() {
        let now = ms(2026, 12, 8, 15, 0);
        assert_eq!(label(ms(2026, 12, 8, 7, 34), now, &utc()), "Today 7:34 AM");
        assert_eq!(label(ms(2026, 12, 7, 21, 2), now, &utc()), "Yesterday 9:02 PM");
        assert_eq!(label(ms(2026, 12, 1, 9, 2), now, &utc()), "Tue, Dec 1 9:02 AM");
        assert_eq!(label(ms(2025, 12, 1, 0, 5), now, &utc()), "Mon, Dec 1, 2025 12:05 AM");
    }

    #[test]
    fn a_row_is_stamped_by_its_prompt_its_text_or_its_send() {
        let msg = |at| Message { id: "m".into(), at, text: "hi".into() };
        let t = Transcript { turns: vec![Turn { id: "a".into(), prompt: Some(msg(1_000)), blocks: vec![Block::Text(msg(2_000))], end: None }] };
        let at = |row: Row| row_at(&t, &row, |i| (i == 0).then_some(9_000));
        assert_eq!(at(Row::Prompt { turn: 0 }), Some(1_000));
        assert_eq!(at(Row::Text { turn: 0, block: 0, range: 0..2 }), Some(2_000));
        assert_eq!(at(Row::Pending(0)), Some(9_000));
        assert_eq!(at(Row::Pending(1)), None);
        assert_eq!(at(Row::Working), None);
    }
}
