//! The logic behind an event's page and form, apart from drawing: dates and times as typed
//! and shown, how the end follows the start, and what is wrong with a form.

use std::ops::Range;

use bemail_engine::{
    CalendarDate, CalendarId, EventDetail, EventDraft, EventId, EventTime, Occurrence, Repeat,
    RepeatKind, Timestamp,
};
use jiff::civil::{Date, DateTime, Time, date};
use jiff::tz::TimeZone;
use jiff::{Span, ToSpan, Unit};

pub const DAY: u32 = 24 * 60;
/// Nine in the morning of the day before an all-day event, in minutes before midnight.
pub const DAY_BEFORE_MORNING: u32 = DAY - 9 * 60;
/// The most days, weeks, months or years between two times; the engine's own limit.
pub const MAX_INTERVAL: u32 = 1000;

// ---- days and zones ----

pub fn to_date(day: CalendarDate) -> Date {
    Date::new(day.year as i16, day.month as i8, day.day as i8).unwrap_or(date(1970, 1, 1))
}

pub fn from_date(day: Date) -> CalendarDate {
    CalendarDate {
        year: day.year().into(),
        month: day.month() as u32,
        day: day.day() as u32,
    }
}

/// A zone by name; as in the engine, an unknown one counts as UTC.
fn zone(name: &str) -> (TimeZone, String) {
    match TimeZone::get(name) {
        Ok(zone) => (zone, name.to_string()),
        Err(_) => (TimeZone::UTC, "UTC".into()),
    }
}

fn local(at: Timestamp, zone: &TimeZone) -> DateTime {
    let at = jiff::Timestamp::from_second(at).unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    zone.to_datetime(at)
}

fn instant(at: DateTime, zone: &TimeZone) -> Timestamp {
    // As every clock does: a time that is skipped moves on, one that happens twice is the first.
    zone.to_ambiguous_timestamp(at)
        .compatible()
        .map_or(0, |at| at.as_second())
}

/// The day `at` falls on in the named zone.
pub fn day_of(at: Timestamp, name: &str) -> Date {
    local(at, &zone(name).0).date()
}

fn plus(at: DateTime, span: Span) -> DateTime {
    at.checked_add(span).unwrap_or(at)
}

pub fn plus_days(day: Date, days: i64) -> Date {
    Span::new()
        .try_days(days)
        .and_then(|span| day.checked_add(span))
        .unwrap_or(day)
}

pub fn plus_months(day: Date, months: i64) -> Date {
    Span::new()
        .try_months(months)
        .and_then(|span| day.checked_add(span))
        .unwrap_or(day)
}

/// The next quarter of an hour in the direction of `by`, a number of minutes.
pub fn stepped(at: DateTime, by: i64) -> DateTime {
    let size = by.abs().max(1);
    let over = i64::from(minutes(at)).rem_euclid(size);
    let by = match (by > 0, over) {
        (_, 0) => by,
        (true, _) => size - over,
        (false, _) => -over,
    };
    plus(at, by.minutes())
}

fn minutes(at: DateTime) -> i32 {
    i32::from(at.hour()) * 60 + i32::from(at.minute())
}

/// The whole weeks, from Monday, that show the month of `day`.
pub fn month_grid(day: Date) -> Vec<Date> {
    let first = day.first_of_month();
    let from = plus_days(first, -i64::from(first.weekday().to_monday_zero_offset()));
    let last = day.last_of_month();
    let to = plus_days(last, i64::from(6 - last.weekday().to_monday_zero_offset()));
    let days = from.until(to).map_or(0, |span| span.get_days());
    (0..=days).map(|n| plus_days(from, n.into())).collect()
}

// ---- words ----

pub fn time_text(at: DateTime) -> String {
    at.strftime("%H:%M").to_string()
}

/// "Tuesday 29 December", with the year when it is not this one.
pub fn long_day(day: Date, today: Date) -> String {
    let format = if day.year() == today.year() {
        "%A %-d %B"
    } else {
        "%A %-d %B %Y"
    };
    day.strftime(format).to_string()
}

pub fn full_date(day: Date) -> String {
    day.strftime("%-d %B %Y").to_string()
}

/// A date as its field shows it, which [`parse_date`] reads back.
pub fn date_text(day: Date) -> String {
    day.strftime("%a %-d %b %Y").to_string()
}

/// When an event is, in two lines.
pub fn when_text(row: &Occurrence, zone_name: &str, today: Date) -> (String, String) {
    if row.all_day {
        let (first, last) = (to_date(row.first_day), to_date(row.last_day));
        let second = if first == last {
            "All day".into()
        } else {
            format!("to {}", long_day(last, today))
        };
        return (long_day(first, today), second);
    }
    let zone = zone(zone_name).0;
    let (start, end) = (local(row.start, &zone), local(row.end, &zone));
    if start.date() == end.date() {
        (
            long_day(start.date(), today),
            format!("{} to {}", time_text(start), time_text(end)),
        )
    } else {
        (
            format!("{}, {}", long_day(start.date(), today), time_text(start)),
            format!("to {}, {}", long_day(end.date(), today), time_text(end)),
        )
    }
}

pub fn reminder_label(minutes: u32, all_day: bool) -> String {
    let count = |n: u32, unit: &str| format!("{n} {unit}{} before", if n == 1 { "" } else { "s" });
    match minutes {
        DAY_BEFORE_MORNING if all_day => "The day before at 09:00".into(),
        0 if all_day => "On the day".into(),
        0 => "At the start".into(),
        m if m % (7 * DAY) == 0 => count(m / (7 * DAY), "week"),
        m if m % DAY == 0 => count(m / DAY, "day"),
        m if m % 60 == 0 => count(m / 60, "hour"),
        m => count(m, "minute"),
    }
}

/// The reminders to choose from; whatever another app set stays among them.
pub fn reminder_choices(all_day: bool, set: &[u32]) -> Vec<(u32, String)> {
    let mut choices: Vec<(u32, String)> = if all_day {
        vec![(DAY_BEFORE_MORNING, "Day before, 09:00".into())]
    } else {
        vec![
            (15, "15 min".into()),
            (60, "1 hour".into()),
            (DAY, "1 day".into()),
        ]
    };
    for minutes in set {
        if !choices.iter().any(|(offered, _)| offered == minutes) {
            choices.push((*minutes, reminder_label(*minutes, all_day)));
        }
    }
    choices
}

/// The https addresses in a text, and only those.
pub fn links(text: &str) -> Vec<Range<usize>> {
    const START: &str = "https://";
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find(START).map(|at| at + from) {
        let rest = &text[at..];
        let end = rest
            .find(|c: char| c.is_whitespace() || "<>\"'()[]".contains(c))
            .unwrap_or(rest.len());
        let link = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
        if link.len() > START.len() {
            found.push(at..at + link.len());
        }
        from = at + end;
    }
    found
}

/// What to ask before deleting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteQuestion {
    pub title: &'static str,
    pub text: &'static str,
    /// Whether one time can be deleted alone. An invitation can only go as a whole.
    pub one_or_all: bool,
}

pub fn delete_question(detail: &EventDetail) -> DeleteQuestion {
    let tells = if detail.invitation {
        "It is taken off this calendar, and the organiser may be told that you declined."
    } else if detail.notifies_others {
        "The people invited get an email."
    } else {
        ""
    };
    let one_or_all = detail.row.repeating && !detail.invitation;
    DeleteQuestion {
        title: match (one_or_all, detail.row.repeating) {
            (true, _) => "Delete a repeating event",
            (false, true) => "Delete all times of this meeting?",
            (false, false) => "Delete this event?",
        },
        text: if tells.is_empty() && !one_or_all {
            "It is removed from the calendar on the server too."
        } else {
            tells
        },
        one_or_all,
    }
}

// ---- reading what is typed ----

/// The digits and the words of a date, whatever is between them.
fn pieces(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last = None;
    for c in text.trim().chars().flat_map(char::to_lowercase) {
        let kind = match c {
            _ if c.is_ascii_digit() => Some(true),
            _ if c.is_alphabetic() => Some(false),
            _ => None,
        };
        match (kind, out.last_mut()) {
            (Some(_), Some(piece)) if kind == last => piece.push(c),
            (Some(_), _) => out.push(c.into()),
            (None, _) => {}
        }
        last = kind;
    }
    out
}

/// Whether `word` is a name's beginning, of three letters or more.
fn is_name(word: &str, name: &str) -> bool {
    word.len() >= 3 && name.starts_with(word)
}

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
const WEEKDAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// Reads "6 Jan", "Wed 6 January 2027", "2027-01-06", "6/1/27" or "6"; the day comes before
/// the month. Without a year it is the one that brings the date nearest to `near`.
pub fn parse_date(text: &str, near: Date) -> Option<Date> {
    let mut month = None;
    let mut numbers = Vec::new();
    for piece in pieces(text) {
        if piece.starts_with(|c: char| c.is_ascii_digit()) {
            numbers.push((piece.len(), piece.parse::<i16>().ok()?));
        } else if let Some(at) = MONTHS
            .iter()
            .position(|m| is_name(&piece, m) || (piece == "sept" && *m == "september"))
        {
            if month.replace(at as i16 + 1).is_some() {
                return None;
            }
        } else if !WEEKDAYS.iter().any(|d| is_name(&piece, d))
            && !(numbers.len() == 1 && matches!(piece.as_str(), "st" | "nd" | "rd" | "th"))
        {
            return None;
        }
    }
    let (year, month, day) = match (month, numbers.as_slice()) {
        (Some(m), [(4, y), (_, d)]) => (Some((4, *y)), m, *d),
        (Some(m), [(_, d), y]) => (Some(*y), m, *d),
        (Some(m), [(_, d)]) => (None, m, *d),
        (None, [(4, y), (_, m), (_, d)]) => (Some((4, *y)), *m, *d),
        (None, [(_, d), (_, m), y]) => (Some(*y), *m, *d),
        (None, [(_, d), (_, m)]) => (None, *m, *d),
        (None, [(_, d)]) => (Some((4, near.year())), near.month().into(), *d),
        _ => return None,
    };
    let (month, day) = (i8::try_from(month).ok()?, i8::try_from(day).ok()?);
    match year {
        Some((2, y)) => Date::new(2000 + y, month, day).ok(),
        Some((4, y)) if (1900..=2100).contains(&y) => Date::new(y, month, day).ok(),
        Some(_) => None,
        None => (near.year() - 1..=near.year() + 1)
            .filter_map(|y| Date::new(y, month, day).ok())
            .min_by_key(|d| {
                d.since((Unit::Day, near))
                    .map_or(i32::MAX, |span| span.get_days().abs())
            }),
    }
}

/// Reads "8", "08:30", "8.30", "830", "8:30 pm".
pub fn parse_time(text: &str) -> Option<Time> {
    let text = text.trim().to_lowercase();
    let (clock, half) = match text.strip_suffix('m').unwrap_or(&text) {
        t if t.ends_with('a') => (t.trim_end_matches('a'), Some(0)),
        t if t.ends_with('p') => (t.trim_end_matches('p'), Some(12)),
        _ => (text.as_str(), None),
    };
    let clock = clock.trim_end();
    let digits = |s: &str| {
        (!s.is_empty() && s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<i8>().ok())
            .flatten()
    };
    let (hour, minute) = match clock.split_once([':', '.', ' ']) {
        Some((h, m)) => (digits(h)?, digits(m).filter(|_| m.len() == 2)?),
        None if matches!(clock.len(), 3 | 4) && clock.is_ascii() => {
            let (h, m) = clock.split_at(clock.len() - 2);
            (digits(h)?, digits(m)?)
        }
        None => (digits(clock)?, 0),
    };
    let hour = match half {
        Some(half) if (1..=12).contains(&hour) => hour % 12 + half,
        Some(_) => return None,
        None => hour,
    };
    Time::new(hour, minute, 0, 0).ok()
}

pub fn parse_interval(text: &str) -> Option<u32> {
    text.trim()
        .parse()
        .ok()
        .filter(|n| (1..=MAX_INTERVAL).contains(n))
}

// ---- the form ----

/// What the form holds: dates and times as the user sees them, in `zone`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    pub title: String,
    pub location: String,
    pub notes: String,
    pub all_day: bool,
    /// For an all-day event only the dates count, and the end is the last day. May be before
    /// the start while it is being typed; then [`Self::problems`] says so.
    pub start: DateTime,
    pub end: DateTime,
    /// The stored instants, kept while the fields are untouched: a clock change can make a
    /// time ambiguous.
    kept_start: Option<Timestamp>,
    kept_end: Option<Timestamp>,
    /// The zone the fields are in: this computer's.
    zone: String,
    /// The zone the event is kept in.
    event_zone: String,
    pub kind: RepeatKind,
    pub interval: u32,
    /// 1 = Monday to 7 = Sunday. Empty means the day it starts on.
    weekdays: Vec<u32>,
    pub until: Option<Date>,
    pub reminders: Vec<u32>,
    pub calendar: CalendarId,
}

/// What keeps a form from being saved, by field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Problems {
    pub title: Option<&'static str>,
    pub end: Option<&'static str>,
    pub until: Option<&'static str>,
    pub calendar: Option<&'static str>,
}

fn weekday(day: Date) -> u32 {
    day.weekday().to_monday_one_offset() as u32
}

impl Form {
    /// A new event on `day` at the next full hour, an hour long.
    pub fn new(day: Date, now: Timestamp, zone_name: &str, calendar: CalendarId) -> Self {
        let (tz, zone) = zone(zone_name);
        let start = day.at((local(now, &tz).hour() + 1).min(23), 0, 0, 0);
        Self {
            title: String::new(),
            location: String::new(),
            notes: String::new(),
            all_day: false,
            start,
            end: plus(start, 1.hour()),
            kept_start: None,
            kept_end: None,
            event_zone: zone.clone(),
            zone,
            kind: RepeatKind::Never,
            interval: 1,
            weekdays: Vec::new(),
            until: None,
            reminders: vec![15],
            calendar,
        }
    }

    pub fn of(draft: &EventDraft, zone_name: &str) -> Self {
        let (tz, zone) = zone(zone_name);
        let sorted = |list: &[u32]| {
            let mut list = list.to_vec();
            list.sort_unstable();
            list
        };
        let base = Self {
            title: draft.title.clone(),
            location: draft.location.clone(),
            notes: draft.notes.clone(),
            all_day: false,
            start: DateTime::default(),
            end: DateTime::default(),
            kept_start: None,
            kept_end: None,
            event_zone: zone.clone(),
            zone,
            kind: draft.repeat.kind,
            interval: draft.repeat.interval.max(1),
            weekdays: sorted(&draft.repeat.weekdays),
            until: draft.repeat.until.map(to_date),
            reminders: sorted(&draft.reminders),
            calendar: draft.calendar,
        };
        match &draft.time {
            EventTime::AllDay { first, last } => Self {
                all_day: true,
                start: to_date(*first).at(9, 0, 0, 0),
                end: to_date(*last).at(10, 0, 0, 0),
                ..base
            },
            EventTime::Timed { start, end, zone } => {
                let shown = |at| {
                    let at = local(at, &tz);
                    at.date().at(at.hour(), at.minute(), 0, 0)
                };
                Self {
                    start: shown(*start),
                    end: shown(*end),
                    kept_start: Some(*start),
                    kept_end: Some(*end),
                    event_zone: zone.clone(),
                    ..base
                }
            }
        }
    }

    fn ends_early(&self) -> bool {
        if self.all_day {
            self.end.date() < self.start.date()
        } else {
            self.end < self.start
        }
    }

    /// Moving the start keeps the length.
    pub fn set_start(&mut self, start: DateTime) {
        if start == self.start {
            return;
        }
        // An end still to be put right is left as it was typed.
        if !self.ends_early() {
            self.end = if self.all_day {
                let days = self
                    .start
                    .date()
                    .until(self.end.date())
                    .map_or(0, |span| span.get_days());
                plus_days(start.date(), days.into()).to_datetime(self.end.time())
            } else {
                let length = self.start.duration_until(self.end);
                start.checked_add(length).unwrap_or(start)
            };
        }
        // A weekly repeat on the start's own weekday moves with it.
        if self.weekdays == [weekday(self.start.date())] {
            self.weekdays = vec![weekday(start.date())];
        }
        self.until = self.until.map(|until| until.max(start.date()));
        self.start = start;
        self.kept_start = None;
        self.kept_end = None;
    }

    pub fn set_end(&mut self, end: DateTime) {
        if end != self.end {
            self.end = end;
            self.kept_end = None;
        }
    }

    /// A step that would put the end before the start is not taken.
    pub fn step_end(&mut self, end: DateTime) {
        let mut next = self.clone();
        next.set_end(end);
        if !next.ends_early() || self.ends_early() {
            *self = next;
        }
    }

    pub fn set_all_day(&mut self, on: bool) {
        if on == self.all_day {
            return;
        }
        self.all_day = on;
        self.kept_start = None;
        self.kept_end = None;
        // Minutes before midnight mean something else than minutes before the start.
        self.reminders.clear();
        if !on && self.ends_early() {
            let last = self.start.date().at(23, 59, 0, 0);
            self.end = plus(self.start, 1.hour()).min(last);
        }
    }

    pub fn set_kind(&mut self, kind: RepeatKind) {
        if kind == self.kind {
            return;
        }
        self.kind = kind;
        self.interval = 1;
        self.weekdays.clear();
        if kind == RepeatKind::Never {
            self.until = None;
        }
    }

    /// The days a weekly repeat is on: the day it starts on unless others were chosen.
    pub fn repeat_days(&self) -> Vec<u32> {
        if self.weekdays.is_empty() {
            vec![weekday(self.start.date())]
        } else {
            self.weekdays.clone()
        }
    }

    /// The last day cannot be taken away.
    pub fn toggle_weekday(&mut self, day: u32) {
        let mut days = self.repeat_days();
        match days.iter().position(|d| *d == day) {
            Some(_) if days.len() == 1 => return,
            Some(at) => drop(days.remove(at)),
            None => days.push(day),
        }
        days.sort_unstable();
        self.weekdays = days;
    }

    pub fn toggle_reminder(&mut self, minutes: u32) {
        match self.reminders.iter().position(|m| *m == minutes) {
            Some(at) => drop(self.reminders.remove(at)),
            None => self.reminders.push(minutes),
        }
        self.reminders.sort_unstable();
    }

    pub fn time(&self) -> EventTime {
        if self.all_day {
            let first = self.start.date();
            return EventTime::AllDay {
                first: from_date(first),
                last: from_date(self.end.date().max(first)),
            };
        }
        let tz = zone(&self.zone).0;
        let start = self.kept_start.unwrap_or_else(|| instant(self.start, &tz));
        let end = self.kept_end.unwrap_or_else(|| instant(self.end, &tz));
        EventTime::Timed {
            start,
            end: end.max(start),
            zone: self.event_zone.clone(),
        }
    }

    pub fn draft(&self, event: Option<EventId>, occurrence: i64) -> EventDraft {
        let on_days = matches!(self.kind, RepeatKind::Weekly | RepeatKind::Custom);
        EventDraft {
            event,
            occurrence,
            calendar: self.calendar,
            title: self.title.trim().into(),
            location: self.location.trim().into(),
            notes: self.notes.clone(),
            time: self.time(),
            repeat: Repeat {
                kind: self.kind,
                interval: self.interval,
                weekdays: if on_days {
                    self.weekdays.clone()
                } else {
                    Vec::new()
                },
                until: self
                    .until
                    .filter(|_| self.kind != RepeatKind::Never)
                    .map(from_date),
            },
            reminders: self.reminders.clone(),
        }
    }

    pub fn problems(&self, writable: &[CalendarId]) -> Problems {
        let repeats = !matches!(self.kind, RepeatKind::Never | RepeatKind::Custom);
        Problems {
            title: self.title.trim().is_empty().then_some("Enter a title"),
            end: self.ends_early().then_some("It must end after it starts"),
            until: self
                .until
                .is_some_and(|until| repeats && until < self.start.date())
                .then_some("Choose a day after it starts"),
            calendar: if writable.is_empty() {
                Some("None of your calendars can be changed")
            } else if !writable.contains(&self.calendar) {
                Some("Choose a calendar")
            } else {
                None
            },
        }
    }
}

#[cfg(test)]
#[path = "eventform_tests.rs"]
mod tests;
