//! What a calendar object says: its occurrences, repeat rule, people and reminders.

use std::collections::{BTreeSet, HashMap, HashSet};

use jiff::civil::{Date, DateTime, Time, Weekday};

use super::api::*;
use super::ical::{Component, Prop};
use super::rrule::{Freq, Rule};
use super::zone::{self, Zone};

/// Occurrences of one series in one query, at most.
const MAX_INSTANCES: usize = 2000;
const DAY: i64 = 86_400;

/// How a time is written.
#[derive(Clone, Debug)]
pub enum Form {
    Date,
    Utc,
    /// No zone: the same clock time wherever the user is.
    Floating(Zone),
    Zoned(String, Zone),
}

impl Form {
    pub fn zone(&self) -> Zone {
        match self {
            Form::Date | Form::Utc => Zone::Named(jiff::tz::TimeZone::UTC),
            Form::Floating(z) | Form::Zoned(_, z) => z.clone(),
        }
    }

    pub fn prop(&self, name: &str, local: DateTime) -> Prop {
        match self {
            Form::Date => Prop::new(name, zone::write_date(local.date())).with("VALUE", "DATE"),
            Form::Utc => Prop::new(name, format!("{}Z", zone::write_date_time(local))),
            Form::Floating(_) => Prop::new(name, zone::write_date_time(local)),
            Form::Zoned(tzid, _) => {
                Prop::new(name, zone::write_date_time(local)).with("TZID", tzid)
            }
        }
    }
}

/// A time as read from a property.
#[derive(Clone, Debug)]
pub struct Moment {
    pub form: Form,
    /// In the form's zone; midnight for a date.
    pub local: DateTime,
}

impl Moment {
    pub fn instant(&self) -> i64 {
        self.form.zone().instant(self.local)
    }

    /// What identifies an occurrence: it does not depend on where the user is.
    pub fn key(&self) -> i64 {
        match self.form {
            Form::Date | Form::Floating(_) => zone::as_utc(self.local),
            _ => self.instant(),
        }
    }
}

/// The values of one property (`EXDATE` and `RDATE` hold lists).
pub fn moments(prop: &Prop, calendar: &Component, viewer: &Zone) -> Vec<Moment> {
    let tzid = prop.param("TZID");
    let zoned = tzid.and_then(|t| zone::of(t, calendar).map(|z| (t.to_owned(), z)));
    prop.value
        .split(',')
        .take(2000)
        .filter_map(|value| {
            // A PERIOD starts with its start.
            let value = value.split('/').next().unwrap_or(value).trim();
            if value.len() == 8 {
                let date = zone::parse_date(value)?;
                return Some(Moment {
                    form: Form::Date,
                    local: date.to_datetime(Time::midnight()),
                });
            }
            let local = zone::parse_date_time(value)?;
            let form = if value.ends_with('Z') {
                Form::Utc
            } else if let Some((tzid, zone)) = &zoned {
                Form::Zoned(tzid.clone(), zone.clone())
            } else {
                Form::Floating(viewer.clone())
            };
            Some(Moment { form, local })
        })
        .collect()
}

pub fn moment(c: &Component, name: &str, calendar: &Component, viewer: &Zone) -> Option<Moment> {
    moments(c.prop(name)?, calendar, viewer).into_iter().next()
}

/// `-P1DT2H` in seconds.
pub fn duration_seconds(value: &str) -> Option<i64> {
    let value = value.trim();
    let sign = if value.starts_with('-') { -1 } else { 1 };
    let rest = value.trim_start_matches(['+', '-']).strip_prefix('P')?;
    let mut total = 0i64;
    let mut number = 0i64;
    for c in rest.chars() {
        let unit = match c {
            '0'..='9' => {
                number = (number * 10 + i64::from(c as u8 - b'0')).min(1_000_000);
                continue;
            }
            'W' => 7 * DAY,
            'D' => DAY,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            'T' => continue,
            _ => return None,
        };
        total = total.saturating_add(number * unit);
        number = 0;
    }
    Some(sign * total.min(3660 * DAY))
}

/// How long it lasts: days for an all-day event, else seconds.
fn length(c: &Component, start: &Moment, calendar: &Component, viewer: &Zone) -> i64 {
    let all_day = matches!(start.form, Form::Date);
    let end = moment(c, "DTEND", calendar, viewer);
    let duration = c.prop("DURATION").and_then(|p| duration_seconds(&p.value));
    if all_day {
        let days = match (end, duration) {
            (Some(end), _) => (zone::as_utc(end.local) - zone::as_utc(start.local)) / DAY,
            (None, Some(d)) => d / DAY,
            _ => 1,
        };
        days.clamp(1, 3660)
    } else {
        let seconds = match (end, duration) {
            (Some(end), _) => end.instant() - start.instant(),
            (None, Some(d)) => d,
            _ => 0,
        };
        seconds.clamp(0, 3660 * DAY)
    }
}

#[derive(Clone)]
pub struct Instance<'a> {
    pub key: i64,
    pub all_day: bool,
    pub start: i64,
    /// Exclusive.
    pub end: i64,
    pub first: Date,
    pub last: Date,
    /// The component that describes it: the series or its exception.
    pub component: &'a Component,
}

pub struct Series<'a> {
    pub calendar: &'a Component,
    pub master: Option<&'a Component>,
    pub overrides: Vec<&'a Component>,
}

impl<'a> Series<'a> {
    pub fn of(calendar: &'a Component) -> Option<Self> {
        let mut master = None;
        let mut overrides = Vec::new();
        for event in calendar.children("VEVENT") {
            if event.prop("RECURRENCE-ID").is_some() {
                if overrides.len() < 1000 {
                    overrides.push(event);
                }
            } else if master.is_none() {
                master = Some(event);
            }
        }
        (master.is_some() || !overrides.is_empty()).then_some(Self {
            calendar,
            master,
            overrides,
        })
    }

    pub fn any(&self) -> &'a Component {
        self.master.unwrap_or_else(|| self.overrides[0])
    }

    pub fn repeating(&self) -> bool {
        !self.overrides.is_empty()
            || self
                .master
                .is_some_and(|m| m.prop("RRULE").is_some() || m.prop("RDATE").is_some())
    }

    pub fn rule(&self) -> Option<Rule> {
        self.master?.prop("RRULE").map(|p| Rule::parse(&p.value))
    }

    /// The rule's end in the local time of `start`.
    fn until(rule: &Rule, start: &Moment) -> Option<DateTime> {
        let value = rule.until.as_deref()?;
        if value.len() == 8 {
            return Some(zone::parse_date(value)?.at(23, 59, 59, 0));
        }
        let at = zone::parse_date_time(value)?;
        Some(if value.ends_with('Z') {
            start.form.zone().local(zone::as_utc(at))
        } else {
            at
        })
    }

    fn instance_at(
        component: &'a Component,
        key: i64,
        start: &Moment,
        length: i64,
        viewer: &Zone,
    ) -> Option<Instance<'a>> {
        let all_day = matches!(start.form, Form::Date);
        let (begin, end, first, last) = if all_day {
            let first = start.local.date();
            let after = first
                .checked_add(jiff::Span::new().try_days(length).ok()?)
                .ok()?;
            let last = after.yesterday().ok()?;
            (viewer.midnight(first), viewer.midnight(after), first, last)
        } else {
            let begin = start.instant();
            let end = begin + length;
            let first = viewer.local(begin).date();
            let last = viewer.local((end - 1).max(begin)).date();
            (begin, end, first, last)
        };
        Some(Instance {
            key,
            all_day,
            start: begin,
            end,
            first,
            last,
            component,
        })
    }

    /// Occurrences that touch `from..to`, unsorted.
    pub fn instances(&self, from: i64, to: i64, viewer: &Zone) -> Vec<Instance<'a>> {
        let calendar = self.calendar;
        let touches = |i: &Instance<'_>| i.start < to && (i.end > from || i.start >= from);
        let mut out = Vec::new();
        let mut replaced = HashSet::new();
        for &o in &self.overrides {
            let Some(id) = moment(o, "RECURRENCE-ID", calendar, viewer) else {
                continue;
            };
            let key = id.key();
            replaced.insert(key);
            let start = moment(o, "DTSTART", calendar, viewer).unwrap_or(id);
            let length = length(o, &start, calendar, viewer);
            out.extend(Self::instance_at(o, key, &start, length, viewer).filter(touches));
        }
        let Some(master) = self.master else {
            return out;
        };
        let Some(start) = moment(master, "DTSTART", calendar, viewer) else {
            return out;
        };
        let length = length(master, &start, calendar, viewer);
        let span = if matches!(start.form, Form::Date) {
            length * DAY
        } else {
            length
        };
        // A margin for zones; `touches` decides.
        let low = zone::utc_civil(from.saturating_sub(span + 2 * DAY));
        let high = zone::utc_civil(to.saturating_add(2 * DAY));
        let mut locals: BTreeSet<DateTime> = BTreeSet::new();
        match self.rule() {
            Some(rule) => locals.extend(rule.expand(
                start.local,
                Self::until(&rule, &start),
                low,
                high,
                MAX_INSTANCES,
            )),
            None => {
                locals.insert(start.local);
            }
        }
        for prop in master.props("RDATE").take(100) {
            for extra in moments(prop, calendar, viewer) {
                if locals.len() < MAX_INSTANCES && extra.local >= low && extra.local <= high {
                    locals.insert(extra.local);
                }
            }
        }
        let mut excluded = HashSet::new();
        let mut excluded_days = HashSet::new();
        for prop in master.props("EXDATE").take(1000) {
            for gone in moments(prop, calendar, viewer) {
                if matches!(gone.form, Form::Date) {
                    excluded_days.insert(gone.local.date());
                } else {
                    excluded.insert(gone.key());
                }
            }
        }
        for local in locals {
            let at = Moment {
                form: start.form.clone(),
                local,
            };
            let key = at.key();
            if replaced.contains(&key)
                || excluded.contains(&key)
                || excluded_days.contains(&local.date())
            {
                continue;
            }
            out.extend(Self::instance_at(master, key, &at, length, viewer).filter(touches));
        }
        out
    }

    /// The occurrence with that key; a single event answers to any.
    pub fn instance(&self, key: i64, viewer: &Zone) -> Option<Instance<'a>> {
        if !self.repeating() {
            return self
                .instances(i64::MIN / 4, i64::MAX / 4, viewer)
                .into_iter()
                .next();
        }
        // An exception may have moved far from its place.
        for &o in &self.overrides {
            if moment(o, "RECURRENCE-ID", self.calendar, viewer).is_some_and(|m| m.key() == key) {
                return self
                    .instances(i64::MIN / 4, i64::MAX / 4, viewer)
                    .into_iter()
                    .find(|i| i.key == key);
            }
        }
        self.instances(key - 3 * DAY, key + 3 * DAY, viewer)
            .into_iter()
            .find(|i| i.key == key)
    }

    /// Reminders of the occurrences, due in `from..to`.
    pub fn alarms(&self, from: i64, to: i64, viewer: &Zone) -> Vec<(i64, Instance<'a>)> {
        // How far a reminder is from its occurrence, at most.
        let mut reach = 0;
        let mut any = false;
        for event in self.master.iter().chain(&self.overrides) {
            for alarm in event.children("VALARM") {
                any = true;
                let Some(trigger) = alarm.prop("TRIGGER") else {
                    continue;
                };
                let distance = duration_seconds(&trigger.value).or_else(|| {
                    let at = zone::parse_date_time(&trigger.value).map(zone::as_utc)?;
                    let start = moment(event, "DTSTART", self.calendar, viewer)?;
                    Some(at - start.instant())
                });
                reach = reach.max(distance.map_or(0, i64::saturating_abs));
            }
        }
        if !any {
            return Vec::new();
        }
        let mut out = Vec::new();
        let reach = reach.min(370 * DAY) + DAY;
        for instance in self.instances(from - reach, to + reach, viewer) {
            if cancelled(instance.component) {
                continue;
            }
            let mut times = BTreeSet::new();
            for alarm in instance.component.children("VALARM").take(20) {
                let action = alarm.text("ACTION");
                if action.eq_ignore_ascii_case("EMAIL") || action.eq_ignore_ascii_case("NONE") {
                    continue;
                }
                let Some(trigger) = alarm.prop("TRIGGER") else {
                    continue;
                };
                let at = if let Some(offset) = duration_seconds(&trigger.value) {
                    let end = trigger
                        .param("RELATED")
                        .is_some_and(|r| r.eq_ignore_ascii_case("END"));
                    Some(if end { instance.end } else { instance.start } + offset)
                } else {
                    zone::parse_date_time(&trigger.value).map(zone::as_utc)
                };
                if let Some(at) = at.filter(|at| (from..to).contains(at)) {
                    times.insert(at);
                }
            }
            out.extend(times.into_iter().map(|at| (at, instance.clone())));
        }
        // A reminder at a fixed time is one, however often the event repeats.
        out.sort_by_key(|(at, i)| (*at, i.start));
        out.dedup_by_key(|(at, _)| *at);
        out
    }
}

pub fn cancelled(c: &Component) -> bool {
    c.text("STATUS").eq_ignore_ascii_case("CANCELLED")
}

pub fn tentative(c: &Component) -> bool {
    c.text("STATUS").eq_ignore_ascii_case("TENTATIVE")
}

/// Minutes before the start of the reminders the editor knows.
pub fn reminder_minutes(c: &Component) -> Vec<u32> {
    let mut out: Vec<u32> = c
        .children("VALARM")
        .filter_map(simple_alarm)
        .take(20)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

pub fn simple_alarm(alarm: &Component) -> Option<u32> {
    let action = alarm.text("ACTION");
    if !(action.eq_ignore_ascii_case("DISPLAY") || action.eq_ignore_ascii_case("AUDIO")) {
        return None;
    }
    let trigger = alarm.prop("TRIGGER")?;
    if trigger
        .param("RELATED")
        .is_some_and(|r| r.eq_ignore_ascii_case("END"))
    {
        return None;
    }
    let seconds = duration_seconds(&trigger.value)?;
    (seconds <= 0).then_some((-seconds / 60) as u32)
}

pub fn email_of(value: &str) -> String {
    let value = value.trim();
    match value.split_once(':') {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("mailto") => rest.to_owned(),
        _ => String::new(),
    }
}

pub fn person(prop: &Prop) -> Person {
    Person {
        name: prop.param("CN").unwrap_or_default().to_owned(),
        email: email_of(&prop.value),
    }
}

pub fn answer(prop: &Prop) -> Answer {
    let status = prop.param("PARTSTAT").unwrap_or("NEEDS-ACTION");
    match status.to_ascii_uppercase().as_str() {
        "NEEDS-ACTION" => Answer::NeedsAction,
        "ACCEPTED" => Answer::Accepted,
        "DECLINED" => Answer::Declined,
        "TENTATIVE" => Answer::Tentative,
        _ => Answer::Other,
    }
}

/// Who organises it and who is asked, as they concern `mine` (lower-case addresses).
pub struct People {
    pub organiser: Option<Person>,
    pub attendees: Vec<Attendee>,
    /// Somebody else organises it.
    pub invitation: bool,
    /// Others are asked.
    pub others: bool,
}

pub fn people(series: &Series<'_>, component: &Component, mine: &HashSet<String>) -> People {
    let me = |email: &str| mine.contains(&email.to_lowercase());
    let events: Vec<&Component> = series
        .master
        .iter()
        .chain(&series.overrides)
        .copied()
        .collect();
    let organiser = component.prop("ORGANIZER").map(person);
    let attendees = component
        .props("ATTENDEE")
        .take(500)
        .map(|p| Attendee {
            person: person(p),
            answer: answer(p),
        })
        .collect();
    // Any part of the series counts: deleting it all reaches all of them.
    let invitation = events
        .iter()
        .filter_map(|e| e.prop("ORGANIZER"))
        .any(|o| !me(&email_of(&o.value)));
    let others = events
        .iter()
        .flat_map(|e| e.props("ATTENDEE"))
        .any(|a| !me(&email_of(&a.value)));
    People {
        organiser,
        attendees,
        invitation,
        others,
    }
}

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn day_number(day: Weekday) -> u32 {
    day.to_monday_one_offset() as u32
}

/// The rule as the editor can show it. `start` is the first day of the series, `zone`
/// the zone it is kept in.
pub fn repeat_of(rule: &Rule, start: Date, zone: &Zone) -> Repeat {
    let until = rule.until.as_deref().and_then(|value| {
        let date = if value.ends_with('Z') {
            let at = zone::parse_date_time(value)?;
            zone.local(zone::as_utc(at)).date()
        } else {
            zone::parse_date(value)?
        };
        Some(zone::public_date(date))
    });
    let plain_months = rule.by_month.is_empty() || rule.by_month == [start.month()];
    let plain_days = rule.by_month_day.is_empty() || rule.by_month_day == [start.day()];
    let kind = match rule.freq {
        _ if rule.count.is_some() || !rule.by_set_pos.is_empty() => RepeatKind::Custom,
        Some(Freq::Daily)
            if rule.by_day.is_empty()
                && rule.by_month.is_empty()
                && rule.by_month_day.is_empty() =>
        {
            RepeatKind::Daily
        }
        Some(Freq::Weekly)
            if rule.by_day.iter().all(|(n, _)| *n == 0)
                && rule.by_month.is_empty()
                && rule.by_month_day.is_empty() =>
        {
            RepeatKind::Weekly
        }
        Some(Freq::Monthly) if rule.by_day.is_empty() && rule.by_month.is_empty() && plain_days => {
            RepeatKind::Monthly
        }
        Some(Freq::Yearly) if rule.by_day.is_empty() && plain_months && plain_days => {
            RepeatKind::Yearly
        }
        _ => RepeatKind::Custom,
    };
    let mut weekdays: Vec<u32> = Vec::new();
    if kind == RepeatKind::Weekly {
        weekdays = rule.by_day.iter().map(|(_, d)| day_number(*d)).collect();
        if weekdays.is_empty() {
            weekdays.push(day_number(start.weekday()));
        }
        weekdays.sort_unstable();
        weekdays.dedup();
    }
    Repeat {
        kind,
        interval: rule.interval,
        weekdays,
        until,
    }
}

fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn nth(n: i8) -> &'static str {
    match n {
        1 => "first",
        2 => "second",
        3 => "third",
        4 => "fourth",
        5 => "fifth",
        -1 => "last",
        -2 => "second to last",
        _ => "chosen",
    }
}

fn date_words(date: Date) -> String {
    format!(
        "{} {} {}",
        date.day(),
        MONTHS[date.month() as usize - 1],
        date.year()
    )
}

/// The rule in words.
pub fn rule_words(rule: &Rule, start: Date, zone: &Zone) -> String {
    let Some(freq) = rule.freq else {
        return "Repeats".into();
    };
    let unit = match freq {
        Freq::Daily => "day",
        Freq::Weekly => "week",
        Freq::Monthly => "month",
        Freq::Yearly => "year",
    };
    let mut text = match rule.interval {
        1 => format!("Every {unit}"),
        n => format!("Every {n} {unit}s"),
    };
    let days: Vec<String> = rule
        .by_day
        .iter()
        .take(14)
        .map(|&(n, d)| {
            let name = WEEKDAYS[d.to_monday_zero_offset() as usize];
            if n == 0 {
                name.to_owned()
            } else {
                format!("the {} {name}", nth(n))
            }
        })
        .collect();
    let month_days: Vec<String> = rule
        .by_month_day
        .iter()
        .take(31)
        .map(|&d| {
            if d > 0 {
                format!("day {d}")
            } else {
                format!("the {} day", nth(d))
            }
        })
        .collect();
    let months: Vec<String> = rule
        .by_month
        .iter()
        .take(12)
        .filter_map(|&m| MONTHS.get(usize::try_from(m - 1).ok()?))
        .map(|m| (*m).to_owned())
        .collect();
    if let [position] = rule.by_set_pos[..] {
        let plain: Vec<String> = rule
            .by_day
            .iter()
            .map(|(_, d)| WEEKDAYS[d.to_monday_zero_offset() as usize].to_owned())
            .collect();
        let which = nth(i8::try_from(position).unwrap_or(0));
        text += &format!(" on the {which} of {}", list(&plain));
    } else if !days.is_empty() {
        text += &format!(" on {}", list(&days));
    } else if !month_days.is_empty() {
        text += &format!(" on {}", list(&month_days));
    } else if freq == Freq::Weekly {
        text += &format!(
            " on {}",
            WEEKDAYS[start.weekday().to_monday_zero_offset() as usize]
        );
    } else if freq == Freq::Monthly {
        text += &format!(" on day {}", start.day());
    } else if freq == Freq::Yearly && months.is_empty() {
        text += &format!(" on {} {}", start.day(), MONTHS[start.month() as usize - 1]);
    }
    if !months.is_empty() {
        text += &format!(" in {}", list(&months));
    }
    if let Some(count) = rule.count {
        text += &format!(", {count} times");
    }
    if let Some(until) = repeat_of(rule, start, zone)
        .until
        .and_then(zone::civil_date)
    {
        text += &format!(", until {}", date_words(until));
    }
    text
}

/// What the event says, to tell whether the server has what was sent. Servers rewrite the
/// text, so this compares meaning.
pub fn fingerprint(calendar: &Component) -> String {
    let viewer = Zone::Named(jiff::tz::TimeZone::UTC);
    let Some(series) = Series::of(calendar) else {
        return String::new();
    };
    let mut parts: HashMap<i64, String> = HashMap::new();
    for event in series.master.iter().chain(&series.overrides) {
        let key = |name| moment(event, name, calendar, &viewer).map_or(0, |m| m.key());
        let start = moment(event, "DTSTART", calendar, &viewer);
        let length = start
            .as_ref()
            .map_or(0, |s| length(event, s, calendar, &viewer));
        let mut excluded: Vec<i64> = event
            .props("EXDATE")
            .flat_map(|p| moments(p, calendar, &viewer))
            .map(|m| m.key())
            .collect();
        excluded.sort_unstable();
        let rule = event.prop("RRULE").map(|p| {
            let mut r = Rule::parse(&p.value);
            // Written in several ways.
            r.until = r.until.map(|u| u.trim_end_matches('Z').to_owned());
            r
        });
        parts.insert(
            key("RECURRENCE-ID"),
            format!(
                "{}|{}|{length}|{}|{}|{}|{}|{rule:?}|{excluded:?}|{:?}",
                event.text("UID"),
                key("DTSTART"),
                event.text("SUMMARY").trim(),
                event.text("LOCATION").trim(),
                event.text("DESCRIPTION").replace('\r', "").trim(),
                cancelled(event),
                reminder_minutes(event),
            ),
        );
    }
    let mut keys: Vec<i64> = parts.keys().copied().collect();
    keys.sort_unstable();
    keys.iter().map(|k| parts[k].as_str()).collect()
}
