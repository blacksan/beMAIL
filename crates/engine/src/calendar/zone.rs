//! Time zones: IANA names from the system's data, and for other names (Zimbra's and
//! Outlook's) the `VTIMEZONE` that came with the event.

use jiff::civil::{Date, DateTime};
use jiff::tz::{Offset, TimeZone, TimeZoneDatabase};
use jiff::{Timestamp, ToSpan};

use super::api::CalendarDate;
use super::ical::{Component, Prop};
use super::rrule::{DAY_NAMES, Rule};

#[derive(Clone, Debug)]
pub struct Observance {
    start: DateTime,
    /// Seconds east of UTC before and after.
    from: i32,
    to: i32,
    rule: Option<Rule>,
    also: Vec<DateTime>,
}

#[derive(Clone, Debug)]
pub enum Zone {
    Named(TimeZone),
    Custom(Vec<Observance>),
}

pub fn named(name: &str) -> Option<TimeZone> {
    if ["UTC", "GMT", "Z", "Etc/UTC"]
        .iter()
        .any(|u| name.eq_ignore_ascii_case(u))
    {
        return Some(TimeZone::UTC);
    }
    let db = database();
    if let Ok(zone) = db.get(name) {
        return Some(zone);
    }
    // Such as "/mozilla.org/20070129_1/Europe/London".
    let parts: Vec<&str> = name.split('/').collect();
    [3, 2].iter().find_map(|&n| {
        let at = parts.len().checked_sub(n).filter(|&at| at > 0)?;
        db.get(&parts[at..].join("/")).ok()
    })
}

/// The system's time zone data. Android keeps the current one in a module that the
/// general search does not look in.
fn database() -> &'static TimeZoneDatabase {
    #[cfg(target_os = "android")]
    {
        static CURRENT: std::sync::OnceLock<Option<TimeZoneDatabase>> = std::sync::OnceLock::new();
        let current = CURRENT.get_or_init(|| {
            TimeZoneDatabase::from_concatenated_path("/apex/com.android.tzdata/etc/tz/tzdata").ok()
        });
        if let Some(db) = current {
            return db;
        }
    }
    jiff::tz::db()
}

/// The zone the user is in; UTC if the name means nothing.
pub fn viewer(name: &str) -> Zone {
    Zone::Named(named(name).unwrap_or(TimeZone::UTC))
}

/// The zone of a `TZID`, from the calendar object it was found in.
pub fn of(tzid: &str, calendar: &Component) -> Option<Zone> {
    if let Some(zone) = named(tzid) {
        return Some(Zone::Named(zone));
    }
    let definition = calendar
        .children("VTIMEZONE")
        .find(|z| z.prop("TZID").is_some_and(|p| p.text() == tzid))?;
    let observances: Vec<Observance> = definition
        .items
        .iter()
        .filter_map(|i| match i {
            super::ical::Item::Child(c) => observance(c),
            _ => None,
        })
        .take(100)
        .collect();
    (!observances.is_empty()).then_some(Zone::Custom(observances))
}

/// `+0300`, `-033000` in seconds.
fn offset_seconds(value: &str) -> Option<i32> {
    let sign = if value.starts_with('-') { -1 } else { 1 };
    let digits = value.trim_start_matches(['+', '-']);
    let part = |a: usize| digits.get(a..a + 2).and_then(|d| d.parse::<i32>().ok());
    let seconds = part(0)? * 3600 + part(2)? * 60 + part(4).unwrap_or(0);
    (seconds < 26 * 3600).then_some(sign * seconds)
}

fn observance(c: &Component) -> Option<Observance> {
    let start = parse_date_time(&c.prop("DTSTART")?.value)?;
    Some(Observance {
        start,
        from: offset_seconds(&c.prop("TZOFFSETFROM")?.value)?,
        to: offset_seconds(&c.prop("TZOFFSETTO")?.value)?,
        rule: c.prop("RRULE").map(|p| Rule::parse(&p.value)),
        also: c
            .props("RDATE")
            .flat_map(|p| p.value.split(','))
            .filter_map(parse_date_time)
            .take(500)
            .collect(),
    })
}

/// `20260131` or the date of `20260131T…`.
pub fn parse_date(value: &str) -> Option<Date> {
    let v = value.trim().get(..8)?;
    if !v.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Date::new(
        v[..4].parse().ok()?,
        v[4..6].parse().ok()?,
        v[6..].parse().ok()?,
    )
    .ok()
    .filter(|d| (1600..=2400).contains(&d.year()))
}

/// `20260131T093000`, with or without `Z`.
pub fn parse_date_time(value: &str) -> Option<DateTime> {
    let value = value.trim().trim_end_matches('Z');
    let date = parse_date(value)?;
    let time = value.get(8..)?.strip_prefix('T')?;
    if time.len() < 4 || !time.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part = |a: usize| time.get(a..a + 2).and_then(|d| d.parse::<i8>().ok());
    let second = part(4).unwrap_or(0).min(59);
    let time = jiff::civil::Time::new(part(0)?, part(2)?, second, 0).ok()?;
    Some(date.to_datetime(time))
}

pub fn write_date(date: Date) -> String {
    format!("{:04}{:02}{:02}", date.year(), date.month(), date.day())
}

pub fn write_date_time(at: DateTime) -> String {
    format!(
        "{}T{:02}{:02}{:02}",
        write_date(at.date()),
        at.hour(),
        at.minute(),
        at.second()
    )
}

/// Seconds since the epoch of a local time read as UTC.
pub fn as_utc(at: DateTime) -> i64 {
    Offset::UTC.to_timestamp(at).map_or(0, |t| t.as_second())
}

pub fn utc_civil(at: i64) -> DateTime {
    let at = Timestamp::from_second(at.clamp(-10_000_000_000, 10_000_000_000))
        .unwrap_or(Timestamp::UNIX_EPOCH);
    Offset::UTC.to_datetime(at)
}

pub fn public_date(date: Date) -> CalendarDate {
    CalendarDate {
        year: i32::from(date.year()),
        month: date.month() as u32,
        day: date.day() as u32,
    }
}

pub fn civil_date(date: CalendarDate) -> Option<Date> {
    Date::new(
        i16::try_from(date.year).ok()?,
        i8::try_from(date.month).ok()?,
        i8::try_from(date.day).ok()?,
    )
    .ok()
    .filter(|d| (1600..=2400).contains(&d.year()))
}

impl Zone {
    /// The instant of a local time. A time skipped by a clock change moves forward; one
    /// that happens twice means the first.
    pub fn instant(&self, at: DateTime) -> i64 {
        match self {
            Zone::Named(zone) => zone
                .to_ambiguous_timestamp(at)
                .compatible()
                .map_or_else(|_| as_utc(at), |t| t.as_second()),
            Zone::Custom(observances) => {
                let offset = latest(observances, at, |o, onset| (onset <= at).then_some(o.to))
                    .unwrap_or_else(|| earliest_offset(observances));
                as_utc(at) - i64::from(offset)
            }
        }
    }

    pub fn local(&self, at: i64) -> DateTime {
        match self {
            Zone::Named(zone) => {
                let t = Timestamp::from_second(at.clamp(-10_000_000_000, 10_000_000_000))
                    .unwrap_or(Timestamp::UNIX_EPOCH);
                zone.to_datetime(t)
            }
            Zone::Custom(observances) => {
                let around = utc_civil(at.saturating_add(27 * 3600));
                let offset = latest(observances, around, |o, onset| {
                    (as_utc(onset) - i64::from(o.from) <= at).then_some(o.to)
                })
                .unwrap_or_else(|| earliest_offset(observances));
                utc_civil(at.saturating_add(i64::from(offset)))
            }
        }
    }

    /// Midnight at the start of a day.
    pub fn midnight(&self, day: Date) -> i64 {
        self.instant(day.to_datetime(jiff::civil::Time::midnight()))
    }
}

fn earliest_offset(observances: &[Observance]) -> i32 {
    observances
        .iter()
        .min_by_key(|o| o.start)
        .map_or(0, |o| o.from)
}

/// The value `accept` gives for the latest onset it accepts, up to `around`.
fn latest(
    observances: &[Observance],
    around: DateTime,
    accept: impl Fn(&Observance, DateTime) -> Option<i32>,
) -> Option<i32> {
    let mut best: Option<(DateTime, i32)> = None;
    for o in observances {
        let mut onsets = vec![o.start];
        onsets.extend_from_slice(&o.also);
        if let Some(rule) = &o.rule {
            let until = rule.until.as_deref().and_then(parse_date_time);
            let recent = around
                .checked_sub(3.years())
                .unwrap_or(o.start)
                .max(o.start);
            let mut found = rule.expand(o.start, until, recent, around, 16);
            // A rule that ended long ago.
            if found.is_empty() {
                found = rule.expand(o.start, until, o.start, around, 1000);
            }
            onsets.extend(found);
        }
        for onset in onsets {
            if best.is_none_or(|(b, _)| onset > b)
                && let Some(offset) = accept(o, onset)
            {
                best = Some((onset, offset));
            }
        }
    }
    best.map(|(_, offset)| offset)
}

/// A `VTIMEZONE` describing a named zone as it is in `year`.
pub fn definition(name: &str, zone: &TimeZone, year: i16) -> Component {
    let mut out = Component::new("VTIMEZONE");
    out.add(Prop::new("TZID", name));
    let start = Date::new(year, 1, 1)
        .ok()
        .and_then(|d| {
            zone.to_timestamp(d.to_datetime(jiff::civil::Time::midnight()))
                .ok()
        })
        .unwrap_or(Timestamp::UNIX_EPOCH);
    let offset = |seconds: i32| {
        let sign = if seconds < 0 { '-' } else { '+' };
        let s = seconds.abs();
        format!("{sign}{:02}{:02}", s / 3600, s / 60 % 60)
    };
    let mut before = zone.to_offset(start).seconds();
    let end = start.as_second() + 366 * 86400;
    let changes: Vec<(i64, i32, bool)> = zone
        .following(start)
        .take_while(|t| t.timestamp().as_second() < end)
        .take(2)
        .map(|t| {
            (
                t.timestamp().as_second(),
                t.offset().seconds(),
                t.dst().is_dst(),
            )
        })
        .collect();
    let mut part = |name: &str, from: i32, to: i32, start: String, rule: Option<String>| {
        let mut c = Component::new(name);
        c.add(Prop::new("DTSTART", start));
        c.add(Prop::new("TZOFFSETFROM", offset(from)));
        c.add(Prop::new("TZOFFSETTO", offset(to)));
        if let Some(rule) = rule {
            c.add(Prop::new("RRULE", rule));
        }
        out.items.push(super::ical::Item::Child(c));
    };
    if changes.len() < 2 {
        part("STANDARD", before, before, "19700101T000000".into(), None);
        return out;
    }
    for (at, after, summer) in changes {
        let local = utc_civil(at + i64::from(before));
        let date = local.date();
        let nth: i8 = if date.day() + 7 > date.days_in_month() {
            -1
        } else {
            (date.day() - 1) / 7 + 1
        };
        let code = DAY_NAMES[date.weekday().to_monday_zero_offset() as usize].0;
        let first = Date::new(1970, date.month(), 1)
            .ok()
            .and_then(|d| d.nth_weekday_of_month(nth, date.weekday()).ok())
            .unwrap_or(date);
        part(
            if summer { "DAYLIGHT" } else { "STANDARD" },
            before,
            after,
            write_date_time(first.to_datetime(local.time())),
            Some(format!(
                "FREQ=YEARLY;BYMONTH={};BYDAY={nth}{code}",
                date.month()
            )),
        );
        before = after;
    }
    out
}
