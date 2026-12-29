//! Changing a calendar object: only what the user changed is rewritten.

use jiff::ToSpan;
use jiff::civil::{Date, DateTime, Time};

use super::api::*;
use super::event::{
    Form, Instance, Moment, Series, moment, moments, reminder_minutes, repeat_of, simple_alarm,
};
use super::ical::{Component, Item, Prop, escape};
use super::rrule::{DAY_NAMES, Freq, Rule};
use super::zone::{self, Zone};
use crate::api::{Error, Result};

fn invalid(field: &'static str, reason: &str) -> Error {
    Error::Invalid {
        field,
        reason: reason.into(),
    }
}

/// Line ends as iCalendar has them.
fn clean(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

pub fn check(draft: &EventDraft) -> Result<()> {
    match &draft.time {
        EventTime::Timed { start, end, zone } => {
            if end < start || end - start > 3660 * 86_400 {
                return Err(invalid("time", "it must end after it starts"));
            }
            if zone::named(zone).is_none() {
                return Err(invalid("time", "the time zone is not known"));
            }
            if !(-5_000_000_000..5_000_000_000).contains(start) {
                return Err(invalid("time", "that date is out of range"));
            }
        }
        EventTime::AllDay { first, last } => {
            let ok = zone::civil_date(*first).is_some() && zone::civil_date(*last).is_some();
            if !ok || last < first {
                return Err(invalid("time", "it must end after it starts"));
            }
        }
    }
    if draft.title.len() > 2000 || draft.location.len() > 2000 || draft.notes.len() > 100_000 {
        return Err(invalid("title", "it is too long"));
    }
    Ok(())
}

/// The zone's name as the draft gives it.
fn zone_name(form: &Form, viewer: &str) -> String {
    match form {
        Form::Utc => "UTC".into(),
        Form::Zoned(_, Zone::Named(z)) => z.iana_name().unwrap_or(viewer).to_owned(),
        _ => viewer.to_owned(),
    }
}

/// The values of one occurrence, as the editor gets them.
pub fn draft_of(
    series: &Series<'_>,
    instance: &Instance<'_>,
    viewer_name: &str,
    event: Option<EventId>,
    calendar: CalendarId,
) -> EventDraft {
    let viewer = zone::viewer(viewer_name);
    let c = instance.component;
    let start = moment(c, "DTSTART", series.calendar, &viewer);
    let time = if instance.all_day {
        EventTime::AllDay {
            first: zone::public_date(instance.first),
            last: zone::public_date(instance.last),
        }
    } else {
        EventTime::Timed {
            start: instance.start,
            end: instance.end,
            zone: start.as_ref().map_or_else(
                || viewer_name.to_owned(),
                |s| zone_name(&s.form, viewer_name),
            ),
        }
    };
    let master = series
        .master
        .and_then(|m| moment(m, "DTSTART", series.calendar, &viewer));
    let repeat = match (series.rule(), master) {
        (Some(rule), Some(start)) => repeat_of(&rule, start.local.date(), &start.form.zone()),
        _ if series.repeating() => Repeat {
            kind: RepeatKind::Custom,
            ..Repeat::default()
        },
        _ => Repeat::default(),
    };
    EventDraft {
        event,
        occurrence: instance.key,
        calendar,
        title: c.text("SUMMARY"),
        location: c.text("LOCATION"),
        notes: clean(&c.text("DESCRIPTION")),
        time,
        repeat,
        reminders: reminder_minutes(c),
    }
}

/// Where the times of a draft are written: as before if the zone is the one the editor
/// was given, else in the zone chosen. Returns the start and end as local times.
fn times(
    calendar: &mut Component,
    time: &EventTime,
    before: Option<(&EventTime, &Form)>,
) -> Result<(Form, DateTime, DateTime)> {
    match time {
        EventTime::AllDay { first, last } => {
            let date = |d: &CalendarDate| {
                zone::civil_date(*d).ok_or_else(|| invalid("time", "that date is not valid"))
            };
            let after = date(last)?
                .tomorrow()
                .map_err(|_| invalid("time", "that date is out of range"))?;
            let at = |d: Date| d.to_datetime(Time::midnight());
            Ok((Form::Date, at(date(first)?), at(after)))
        }
        EventTime::Timed {
            start,
            end,
            zone: name,
        } => {
            let form = match before {
                Some((EventTime::Timed { zone, .. }, form)) if zone == name => form.clone(),
                _ => {
                    let tz = zone::named(name)
                        .ok_or_else(|| invalid("time", "the time zone is not known"))?;
                    match tz.iana_name() {
                        Some(iana) if iana != "UTC" => {
                            let iana = iana.to_owned();
                            let year = Zone::Named(tz.clone()).local(*start).year();
                            if !calendar
                                .children("VTIMEZONE")
                                .any(|z| z.text("TZID") == iana)
                            {
                                let definition = zone::definition(&iana, &tz, year);
                                let at = calendar
                                    .items
                                    .iter()
                                    .position(|i| matches!(i, Item::Child(_)))
                                    .unwrap_or(calendar.items.len());
                                calendar.items.insert(at, Item::Child(definition));
                            }
                            Form::Zoned(iana, Zone::Named(tz))
                        }
                        _ => Form::Utc,
                    }
                }
            };
            let zone = form.zone();
            let (start, end) = (zone.local(*start), zone.local(*end));
            Ok((form, start, end))
        }
    }
}

fn set_times(event: &mut Component, form: &Form, start: DateTime, end: DateTime) {
    event.set(form.prop("DTSTART", start));
    event.remove("DURATION");
    let end = form.prop("DTEND", end);
    if event.prop("DTEND").is_some() {
        event.set(end);
    } else {
        let at = event
            .items
            .iter()
            .position(|i| matches!(i, Item::Prop(p) if p.name == "DTSTART"))
            .map_or(event.items.len(), |i| i + 1);
        event.items.insert(at, Item::Prop(end));
    }
}

fn alarm(minutes: u32, title: &str) -> Component {
    let mut alarm = Component::new("VALARM");
    alarm.add(Prop::new("ACTION", "DISPLAY"));
    let title = if title.is_empty() { "Reminder" } else { title };
    alarm.add(Prop::new("DESCRIPTION", escape(title)));
    alarm.add(Prop::new("TRIGGER", format!("-PT{minutes}M")));
    alarm
}

/// Replaces the reminders the editor knows; others stay.
fn set_reminders(event: &mut Component, minutes: &[u32], title: &str) {
    let mut kept = Vec::new();
    event.items.retain(|i| match i {
        Item::Child(c) if c.name == "VALARM" => match simple_alarm(c) {
            Some(m) if minutes.contains(&m) && !kept.contains(&m) => {
                kept.push(m);
                true
            }
            Some(_) => false,
            None => true,
        },
        _ => true,
    });
    for &m in minutes.iter().take(10) {
        if !kept.contains(&m) {
            kept.push(m);
            event.items.push(Item::Child(alarm(m, title)));
        }
    }
}

fn rule_value(repeat: &Repeat, form: &Form, start: DateTime) -> Option<String> {
    let freq = match repeat.kind {
        RepeatKind::Never | RepeatKind::Custom => return None,
        RepeatKind::Daily => "DAILY",
        RepeatKind::Weekly => "WEEKLY",
        RepeatKind::Monthly => "MONTHLY",
        RepeatKind::Yearly => "YEARLY",
    };
    let mut value = format!("FREQ={freq}");
    if repeat.interval > 1 {
        value += &format!(";INTERVAL={}", repeat.interval.min(1000));
    }
    if repeat.kind == RepeatKind::Weekly && !repeat.weekdays.is_empty() {
        let days: Vec<&str> = (1..=7u8)
            .filter(|d| repeat.weekdays.contains(d))
            .map(|d| DAY_NAMES[usize::from(d - 1)].0)
            .collect();
        if !days.is_empty() {
            value += &format!(";BYDAY={}", days.join(","));
        }
    }
    if let Some(until) = repeat.until.and_then(zone::civil_date) {
        let until = until.max(start.date());
        value += ";UNTIL=";
        value += &match form {
            Form::Date => zone::write_date(until),
            Form::Floating(_) => zone::write_date_time(until.at(23, 59, 59, 0)),
            _ => {
                let end = form.zone().instant(until.at(23, 59, 59, 0));
                format!("{}Z", zone::write_date_time(zone::utc_civil(end)))
            }
        };
    }
    Some(value)
}

/// The same rule after its series moved from `old` to `new`.
fn move_rule(value: &str, old: DateTime, new: DateTime) -> String {
    let rule = Rule::parse(value);
    let days = old.date().until(new.date()).map_or(0, |s| s.get_days());
    let parts: Vec<String> = value
        .split(';')
        .map(|part| {
            let Some((key, v)) = part.split_once('=') else {
                return part.to_owned();
            };
            match key.to_ascii_uppercase().as_str() {
                "BYDAY" if rule.freq == Some(Freq::Weekly) => {
                    let moved: Vec<&str> = rule
                        .by_day
                        .iter()
                        .map(|(_, d)| {
                            let at = i32::from(d.to_monday_zero_offset()) + days;
                            DAY_NAMES[at.rem_euclid(7) as usize].0
                        })
                        .collect();
                    format!("BYDAY={}", moved.join(","))
                }
                "BYMONTHDAY" if v == old.day().to_string() => format!("BYMONTHDAY={}", new.day()),
                "BYMONTH" if v == old.month().to_string() => format!("BYMONTH={}", new.month()),
                "UNTIL" => {
                    let zulu = if v.ends_with('Z') { "Z" } else { "" };
                    let shift = new.duration_since(old);
                    if v.len() == 8 {
                        let moved = zone::parse_date(v)
                            .and_then(|d| d.checked_add(i64::from(days).days()).ok());
                        moved.map_or_else(
                            || part.to_owned(),
                            |d| format!("UNTIL={}", zone::write_date(d)),
                        )
                    } else {
                        let moved =
                            zone::parse_date_time(v).and_then(|d| d.checked_add(shift).ok());
                        moved.map_or_else(
                            || part.to_owned(),
                            |d| format!("UNTIL={}{zulu}", zone::write_date_time(d)),
                        )
                    }
                }
                _ => part.to_owned(),
            }
        })
        .collect();
    parts.join(";")
}

/// Moves the dates that name occurrences along with the series.
fn move_exceptions(event: &mut Component, name: &str, old: DateTime, new: DateTime) {
    let shift = new.duration_since(old);
    let calendar = Component::new("VCALENDAR");
    let viewer = Zone::Named(jiff::tz::TimeZone::UTC);
    for item in &mut event.items {
        let Item::Prop(p) = item else { continue };
        if p.name != name {
            continue;
        }
        let zulu = p.value.ends_with('Z');
        let values: Vec<String> = moments(p, &calendar, &viewer)
            .into_iter()
            .filter_map(|m| {
                let at = m.local.checked_add(shift).ok()?;
                Some(if matches!(m.form, Form::Date) {
                    zone::write_date(at.date())
                } else {
                    let zulu = if zulu { "Z" } else { "" };
                    format!("{}{zulu}", zone::write_date_time(at))
                })
            })
            .collect();
        let mut moved = Prop::new(name, values.join(","));
        moved.params = p.params.clone();
        *p = moved;
    }
}

/// Marks an event as changed.
fn bump(event: &mut Component, now: i64) {
    let stamp = format!("{}Z", zone::write_date_time(zone::utc_civil(now)));
    let sequence: u32 = event.text("SEQUENCE").trim().parse().unwrap_or(0);
    event.set(Prop::new(
        "SEQUENCE",
        sequence.saturating_add(1).to_string(),
    ));
    event.set(Prop::new("DTSTAMP", stamp.clone()));
    event.set(Prop::new("LAST-MODIFIED", stamp));
}

/// A new calendar object for a new event.
pub fn create(draft: &EventDraft, uid: &str, now: i64) -> Result<Component> {
    check(draft)?;
    let mut calendar = Component::new("VCALENDAR");
    calendar.add(Prop::new("VERSION", "2.0"));
    calendar.add(Prop::new("PRODID", "-//beMAIL//Calendar//EN"));
    let (form, start, end) = times(&mut calendar, &draft.time, None)?;
    let mut event = Component::new("VEVENT");
    event.add(Prop::new("UID", uid));
    let stamp = format!("{}Z", zone::write_date_time(zone::utc_civil(now)));
    event.add(Prop::new("DTSTAMP", stamp.clone()));
    event.add(Prop::new("CREATED", stamp));
    event.add(Prop::new("SEQUENCE", "0"));
    event.set_text("SUMMARY", &clean(&draft.title));
    event.set_text("LOCATION", &clean(&draft.location));
    event.set_text("DESCRIPTION", &clean(&draft.notes));
    set_times(&mut event, &form, start, end);
    if let Some(rule) = rule_value(&draft.repeat, &form, start) {
        event.add(Prop::new("RRULE", rule));
    }
    set_reminders(&mut event, &draft.reminders, &draft.title);
    calendar.items.push(Item::Child(event));
    Ok(calendar)
}

/// Which `VEVENT` of the calendar is meant.
#[derive(Clone, Copy, PartialEq)]
enum Which {
    Master,
    Override(i64),
}

fn index_of(calendar: &Component, which: Which, viewer: &Zone) -> Option<usize> {
    calendar.items.iter().position(|i| match i {
        Item::Child(c) if c.name == "VEVENT" => {
            let id = moment(c, "RECURRENCE-ID", calendar, viewer);
            match which {
                Which::Master => c.prop("RECURRENCE-ID").is_none(),
                Which::Override(key) => id.is_some_and(|m| m.key() == key),
            }
        }
        _ => false,
    })
}

fn child(calendar: &mut Component, at: usize) -> &mut Component {
    match &mut calendar.items[at] {
        Item::Child(c) => c,
        Item::Prop(_) => unreachable!("`index_of` finds components"),
    }
}

struct Changes {
    title: bool,
    location: bool,
    notes: bool,
    time: bool,
    repeat: bool,
    reminders: bool,
}

/// Writes the changed texts and reminders to one event. `shown` limits it to events that
/// still say what the user saw: exceptions with their own words keep them.
fn set_fields(
    event: &mut Component,
    draft: &EventDraft,
    changes: &Changes,
    shown: Option<&EventDraft>,
) -> bool {
    let mut any = false;
    let mut text = |name: &str, new: &str, old: Option<&str>, changed: bool| {
        if changed && old.is_none_or(|old| clean(&event.text(name)) == old) {
            event.set_text(name, &clean(new));
            any = true;
        }
    };
    text(
        "SUMMARY",
        &draft.title,
        shown.map(|s| s.title.as_str()),
        changes.title,
    );
    text(
        "LOCATION",
        &draft.location,
        shown.map(|s| s.location.as_str()),
        changes.location,
    );
    text(
        "DESCRIPTION",
        &draft.notes,
        shown.map(|s| s.notes.as_str()),
        changes.notes,
    );
    if changes.reminders && shown.is_none_or(|s| reminder_minutes(event) == s.reminders) {
        set_reminders(event, &draft.reminders, &draft.title);
        any = true;
    }
    any
}

/// Applies `draft` to the occurrence it names. `false` if it changes nothing.
pub fn apply(
    calendar: &mut Component,
    draft: &EventDraft,
    scope: EditScope,
    viewer_name: &str,
    now: i64,
) -> Result<bool> {
    check(draft)?;
    let viewer = zone::viewer(viewer_name);
    let snapshot = calendar.clone();
    let series = Series::of(&snapshot).ok_or(Error::NotFound)?;
    let instance = series
        .instance(draft.occurrence, &viewer)
        .ok_or(Error::NotFound)?;
    let shown = draft_of(&series, &instance, viewer_name, draft.event, draft.calendar);
    let changes = Changes {
        title: clean(&draft.title) != shown.title,
        location: clean(&draft.location) != shown.location,
        notes: clean(&draft.notes) != shown.notes,
        time: draft.time != shown.time,
        repeat: draft.repeat != shown.repeat && draft.repeat.kind != RepeatKind::Custom,
        reminders: {
            let mut wanted = draft.reminders.clone();
            wanted.sort_unstable();
            wanted.dedup();
            wanted != shown.reminders
        },
    };
    if !(changes.title
        || changes.location
        || changes.notes
        || changes.time
        || changes.repeat
        || changes.reminders)
    {
        return Ok(false);
    }
    let repeating = series.repeating();
    let old_start = moment(instance.component, "DTSTART", &snapshot, &viewer);
    let this_only = repeating && (scope == EditScope::This || series.master.is_none());

    if this_only {
        if changes.repeat {
            return Err(invalid(
                "repeat",
                "change all the events to change how it repeats",
            ));
        }
        let key = instance.key;
        if index_of(calendar, Which::Override(key), &viewer).is_none() {
            // A copy of the series for this one day.
            let master = series.master.ok_or(Error::NotFound)?;
            let start = moment(master, "DTSTART", &snapshot, &viewer).ok_or(Error::NotFound)?;
            let local = match start.form {
                Form::Date | Form::Floating(_) => zone::utc_civil(key),
                _ => start.form.zone().local(key),
            };
            let mut copy = master.clone();
            for name in ["RRULE", "RDATE", "EXDATE", "EXRULE"] {
                copy.remove(name);
            }
            let length = if instance.all_day {
                let days = instance
                    .first
                    .until(instance.last)
                    .map_or(0, |s| s.get_days());
                jiff::SignedDuration::from_secs(i64::from(days + 1) * 86_400)
            } else {
                jiff::SignedDuration::from_secs(instance.end - instance.start)
            };
            let end = if instance.all_day {
                local.checked_add(length).map_err(|_| Error::NotFound)?
            } else {
                let zone = start.form.zone();
                zone.local(zone.instant(local) + length.as_secs())
            };
            set_times(&mut copy, &start.form, local, end);
            copy.add(start.form.prop("RECURRENCE-ID", local));
            calendar.items.push(Item::Child(copy));
        }
        if changes.time {
            let before = old_start.as_ref().map(|s| (&shown.time, &s.form));
            let (form, start, end) = times(calendar, &draft.time, before)?;
            // A zone definition may have moved it.
            let at = index_of(calendar, Which::Override(key), &viewer).ok_or(Error::NotFound)?;
            set_times(child(calendar, at), &form, start, end);
        }
        let at = index_of(calendar, Which::Override(key), &viewer).ok_or(Error::NotFound)?;
        set_fields(child(calendar, at), draft, &changes, None);
        bump(child(calendar, at), now);
        return Ok(true);
    }

    let master_at = index_of(calendar, Which::Master, &viewer).ok_or(Error::NotFound)?;
    let master = series.master.ok_or(Error::NotFound)?;
    let master_start = moment(master, "DTSTART", &snapshot, &viewer).ok_or(Error::NotFound)?;
    // Exceptions first, while they still say what the series said.
    let as_master = EventDraft {
        title: master.text("SUMMARY"),
        location: master.text("LOCATION"),
        notes: clean(&master.text("DESCRIPTION")),
        reminders: reminder_minutes(master),
        ..shown.clone()
    };
    for item in &mut calendar.items {
        if let Item::Child(c) = item
            && c.name == "VEVENT"
            && c.prop("RECURRENCE-ID").is_some()
            && set_fields(c, draft, &changes, Some(&as_master))
        {
            bump(c, now);
        }
    }
    set_fields(child(calendar, master_at), draft, &changes, None);

    // Where the series starts now.
    let mut new_start: Option<(Form, DateTime)> = None;
    if changes.time {
        let before = old_start.as_ref().map(|s| (&shown.time, &s.form));
        let (form, start, end) = times(calendar, &draft.time, before)?;
        let all_day = matches!(form, Form::Date);
        let (start, end) = if repeating {
            // The series moves by as much as this occurrence did.
            let was_all_day = matches!(master_start.form, Form::Date);
            // A date is read in the zone the event was in, a time in the one it goes to.
            let zone = match &old_start {
                Some(old) if was_all_day != all_day => old.form.zone(),
                _ => form.zone(),
            };
            let shown_start = if instance.all_day {
                instance.first.to_datetime(Time::midnight())
            } else {
                zone.local(instance.start)
            };
            let moved = if was_all_day == all_day {
                let origin = if was_all_day {
                    master_start.local
                } else {
                    form.zone().local(master_start.instant())
                };
                origin.checked_add(start.duration_since(shown_start))
            } else {
                let days = shown_start
                    .date()
                    .until(start.date())
                    .map_or(0, |s| s.get_days());
                master_start
                    .local
                    .date()
                    .checked_add(i64::from(days).days())
                    .map(|d| d.to_datetime(start.time()))
            };
            let moved = moved.map_err(|_| invalid("time", "that date is out of range"))?;
            let length = if all_day {
                end.duration_since(start)
            } else {
                let zone = form.zone();
                jiff::SignedDuration::from_secs(zone.instant(end) - zone.instant(start))
            };
            let finish = if all_day {
                moved.checked_add(length).unwrap_or(moved)
            } else {
                let zone = form.zone();
                zone.local(zone.instant(moved) + length.as_secs())
            };
            (moved, finish)
        } else {
            (start, end)
        };
        let at = index_of(calendar, Which::Master, &viewer).ok_or(Error::NotFound)?;
        set_times(child(calendar, at), &form, start, end);
        let kind_changed = matches!(master_start.form, Form::Date) != all_day;
        if repeating && kind_changed {
            drop_exceptions(calendar, &viewer);
        } else if repeating && start != master_start.local {
            let at = index_of(calendar, Which::Master, &viewer).ok_or(Error::NotFound)?;
            let event = child(calendar, at);
            if let Some(rule) = event.prop("RRULE").map(|p| p.value.clone())
                && !changes.repeat
            {
                event.set(Prop::new(
                    "RRULE",
                    move_rule(&rule, master_start.local, start),
                ));
            }
            for name in ["EXDATE", "RDATE"] {
                move_exceptions(event, name, master_start.local, start);
            }
            for item in &mut calendar.items {
                if let Item::Child(c) = item
                    && c.name == "VEVENT"
                {
                    move_exceptions(c, "RECURRENCE-ID", master_start.local, start);
                }
            }
        }
        new_start = Some((form, start));
    }

    if changes.repeat {
        let (form, start) =
            new_start.unwrap_or_else(|| (master_start.form.clone(), master_start.local));
        let same_pattern = draft.repeat.kind == shown.repeat.kind
            && draft.repeat.interval.max(1) == shown.repeat.interval.max(1)
            && draft.repeat.weekdays == shown.repeat.weekdays;
        let at = index_of(calendar, Which::Master, &viewer).ok_or(Error::NotFound)?;
        let event = child(calendar, at);
        match rule_value(&draft.repeat, &form, start) {
            Some(rule) => event.set(Prop::new("RRULE", rule)),
            None => event.remove("RRULE"),
        }
        if !same_pattern {
            drop_exceptions(calendar, &viewer);
        }
    }
    let at = index_of(calendar, Which::Master, &viewer).ok_or(Error::NotFound)?;
    bump(child(calendar, at), now);
    Ok(true)
}

/// Removes what belonged to the old pattern.
fn drop_exceptions(calendar: &mut Component, viewer: &Zone) {
    calendar.items.retain(
        |i| !matches!(i, Item::Child(c) if c.name == "VEVENT" && c.prop("RECURRENCE-ID").is_some()),
    );
    if let Some(at) = index_of(calendar, Which::Master, viewer) {
        let event = child(calendar, at);
        event.remove("EXDATE");
        event.remove("RDATE");
    }
}

/// Takes one occurrence out of a series. `false` if nothing is left of it.
pub fn remove_occurrence(calendar: &mut Component, key: i64, now: i64) -> Result<bool> {
    let viewer = Zone::Named(jiff::tz::TimeZone::UTC);
    let snapshot = calendar.clone();
    let series = Series::of(&snapshot).ok_or(Error::NotFound)?;
    series.instance(key, &viewer).ok_or(Error::NotFound)?;
    if !series.repeating() {
        return Ok(false);
    }
    if let Some(at) = index_of(calendar, Which::Override(key), &viewer) {
        calendar.items.remove(at);
    }
    let Some(master) = series.master else {
        return Ok(Series::of(calendar).is_some());
    };
    let start: Moment = moment(master, "DTSTART", &snapshot, &viewer).ok_or(Error::NotFound)?;
    let local = match start.form {
        Form::Date | Form::Floating(_) => zone::utc_civil(key),
        _ => start.form.zone().local(key),
    };
    let at = index_of(calendar, Which::Master, &viewer).ok_or(Error::NotFound)?;
    let event = child(calendar, at);
    let excluded = start.form.prop("EXDATE", local);
    event.add(excluded);
    bump(event, now);
    // Nothing left to show: the whole event goes.
    let after = calendar.clone();
    let left = Series::of(&after).ok_or(Error::NotFound)?;
    Ok(!left
        .instances(i64::MIN / 4, i64::MAX / 4, &viewer)
        .is_empty())
}
