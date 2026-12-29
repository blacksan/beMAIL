//! The made-up calendar, after `SampleCalendarRepository` of the Android app, with repeats
//! that really repeat. Enough of the engine's rules for the screens; the engine's own
//! tests cover the rest.

use std::collections::BTreeMap;
use std::time::Duration;

use bemail_engine::*;
use jiff::civil::{Date, DateTime, Time, date};
use jiff::tz::TimeZone;
use jiff::{Span, ToSpan};

use super::{DemoService, Options, State};

const DAY: i64 = 86_400;
/// How long a change stays "not yet on the server".
const SENDING: Duration = Duration::from_millis(1500);

#[derive(Clone)]
struct Entry {
    /// The first occurrence. Its `event` and `occurrence` are filled in when read.
    draft: EventDraft,
    /// Occurrences changed (or, with `None`, deleted) on their own, by key.
    changed: BTreeMap<i64, Option<EventDraft>>,
    organiser: Option<Person>,
    attendees: Vec<Attendee>,
    invitation: bool,
    cancelled: bool,
    tentative: bool,
    pending: bool,
}

#[derive(Clone)]
struct Account {
    state: CalendarState,
    url: Option<String>,
}

#[derive(Default)]
pub(super) struct Calendars {
    infos: Vec<CalendarInfo>,
    accounts: BTreeMap<AccountId, Account>,
    events: BTreeMap<EventId, Entry>,
    conflicts: Vec<CalendarConflict>,
}

fn invalid(field: &'static str, reason: &str) -> Error {
    Error::Invalid {
        field,
        reason: reason.into(),
    }
}

fn zone(name: &str) -> TimeZone {
    TimeZone::get(name).unwrap_or(TimeZone::UTC)
}

fn local_name() -> String {
    TimeZone::system().iana_name().unwrap_or("UTC").to_string()
}

fn instant(at: DateTime, zone: &TimeZone) -> i64 {
    zone.to_ambiguous_timestamp(at)
        .compatible()
        .map_or(0, |t| t.as_second())
}

fn local(at: i64, zone: &TimeZone) -> DateTime {
    let at = jiff::Timestamp::from_second(at).unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    zone.to_datetime(at)
}

fn midnight(day: Date, zone: &TimeZone) -> i64 {
    instant(day.to_datetime(Time::midnight()), zone)
}

fn public(day: Date) -> CalendarDate {
    CalendarDate {
        year: day.year().into(),
        month: day.month().unsigned_abs().into(),
        day: day.day().unsigned_abs().into(),
    }
}

fn civil(day: CalendarDate) -> Option<Date> {
    Date::new(
        day.year.try_into().ok()?,
        day.month.try_into().ok()?,
        day.day.try_into().ok()?,
    )
    .ok()
}

/// The start as the event's own zone writes it.
fn start_of(time: &EventTime) -> DateTime {
    match time {
        EventTime::Timed {
            start, zone: name, ..
        } => local(*start, &zone(name)),
        EventTime::AllDay { first, .. } => civil(*first)
            .unwrap_or(date(2026, 1, 1))
            .to_datetime(Time::midnight()),
    }
}

/// The same time with its start moved to another local time.
fn moved(time: &EventTime, to: DateTime) -> EventTime {
    match time {
        EventTime::Timed {
            start,
            end,
            zone: name,
        } => {
            let begins = instant(to, &zone(name));
            EventTime::Timed {
                start: begins,
                end: begins + (end - start),
                zone: name.clone(),
            }
        }
        EventTime::AllDay { first, last } => {
            let days = match (civil(*first), civil(*last)) {
                (Some(a), Some(b)) => days_between(a, b),
                _ => 0,
            };
            let last = to.date().saturating_add(days.days());
            EventTime::AllDay {
                first: public(to.date()),
                last: public(last),
            }
        }
    }
}

fn days_between(a: Date, b: Date) -> i64 {
    b.since(a).map_or(0, |span| i64::from(span.get_days()))
}

/// What identifies an occurrence: the local start it had by the rule, read as UTC.
fn key(at: DateTime) -> i64 {
    instant(at, &TimeZone::UTC)
}

/// The days a rule gives from `first` to `until`, at most a few thousand.
fn days(repeat: &Repeat, first: Date, until: Date) -> Vec<Date> {
    const MOST: usize = 4000;
    let until = match repeat.until.and_then(civil) {
        Some(last) => last.min(until),
        None => until,
    };
    let every = i64::from(repeat.interval.max(1));
    let mut out = Vec::new();
    match repeat.kind {
        RepeatKind::Never | RepeatKind::Custom => {
            if first <= until || repeat.until.is_none() {
                out.push(first);
            }
        }
        RepeatKind::Weekly => {
            let mut wanted: Vec<i64> = repeat.weekdays.iter().map(|d| i64::from(*d)).collect();
            if wanted.is_empty() {
                wanted.push(first.weekday().to_monday_one_offset().into());
            }
            wanted.sort_unstable();
            let back = i64::from(first.weekday().to_monday_zero_offset());
            let mut monday = first.saturating_sub(back.days());
            while monday <= until && out.len() < MOST {
                for weekday in &wanted {
                    let day = monday.saturating_add((weekday - 1).days());
                    if day >= first && day <= until {
                        out.push(day);
                    }
                }
                monday = monday.saturating_add((7 * every).days());
            }
        }
        kind => {
            let step = |n: i64| -> Span {
                match kind {
                    RepeatKind::Daily => (n * every).days(),
                    RepeatKind::Monthly => (n * every).months(),
                    _ => (n * every).years(),
                }
            };
            for n in 0..MOST as i64 {
                let day = first.saturating_add(step(n));
                if day > until {
                    break;
                }
                // The 31st is skipped in shorter months.
                if kind == RepeatKind::Daily || day.day() == first.day() {
                    out.push(day);
                }
            }
        }
    }
    out
}

fn words(repeat: &Repeat, first: Date) -> String {
    const WEEKDAYS: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    let unit = match repeat.kind {
        RepeatKind::Never => return String::new(),
        RepeatKind::Custom => return "Repeats on chosen dates".into(),
        RepeatKind::Daily => "day",
        RepeatKind::Weekly => "week",
        RepeatKind::Monthly => "month",
        RepeatKind::Yearly => "year",
    };
    let mut text = match repeat.interval {
        0 | 1 => format!("Every {unit}"),
        n => format!("Every {n} {unit}s"),
    };
    match repeat.kind {
        RepeatKind::Weekly => {
            let mut wanted = repeat.weekdays.clone();
            if wanted.is_empty() {
                wanted.push(first.weekday().to_monday_one_offset().unsigned_abs().into());
            }
            wanted.sort_unstable();
            let names: Vec<&str> = wanted
                .iter()
                .filter_map(|d| WEEKDAYS.get((*d as usize).checked_sub(1)?).copied())
                .collect();
            let names = match names.split_last() {
                Some((last, rest)) if !rest.is_empty() => {
                    format!("{} and {last}", rest.join(", "))
                }
                _ => names.concat(),
            };
            text.push_str(&format!(" on {names}"));
        }
        RepeatKind::Monthly => text.push_str(&format!(" on day {}", first.day())),
        RepeatKind::Yearly => text.push_str(&first.strftime(" on %-d %B").to_string()),
        _ => {}
    }
    if let Some(until) = repeat.until.and_then(civil) {
        text.push_str(&until.strftime(" until %-d %B %Y").to_string());
    }
    text
}

impl Entry {
    fn new(draft: EventDraft) -> Self {
        Self {
            draft,
            changed: BTreeMap::new(),
            organiser: None,
            attendees: Vec::new(),
            invitation: false,
            cancelled: false,
            tentative: false,
            pending: false,
        }
    }

    fn repeating(&self) -> bool {
        self.draft.repeat.kind != RepeatKind::Never
    }

    /// Every occurrence that starts by the rule before `to`, as a draft with its key.
    fn all(&self, to: i64) -> Vec<EventDraft> {
        let start = start_of(&self.draft.time);
        let until = local(to, &TimeZone::UTC).date().saturating_add(2.days());
        days(&self.draft.repeat, start.date(), until)
            .into_iter()
            .filter_map(|day| {
                let at = day.to_datetime(start.time());
                let key = key(at);
                match self.changed.get(&key) {
                    Some(None) => None,
                    Some(Some(own)) => Some(EventDraft {
                        occurrence: key,
                        ..own.clone()
                    }),
                    None => Some(EventDraft {
                        occurrence: key,
                        time: moved(&self.draft.time, at),
                        ..self.draft.clone()
                    }),
                }
            })
            .collect()
    }

    fn one(&self, key: i64) -> Option<EventDraft> {
        // One that was moved may start later than its key says.
        self.all(key + DAY)
            .into_iter()
            .find(|d| d.occurrence == key)
    }

    fn row(&self, event: EventId, draft: &EventDraft, viewer: &TimeZone) -> Occurrence {
        let (start, end, first, last, all_day) = match &draft.time {
            EventTime::Timed { start, end, .. } => {
                let first = local(*start, viewer).date();
                let last = local(end - 1, viewer).date().max(first);
                (*start, *end, first, last, false)
            }
            EventTime::AllDay { first, last } => {
                let first = civil(*first).unwrap_or(date(2026, 1, 1));
                let last = civil(*last).unwrap_or(first);
                let end = midnight(last.saturating_add(1.day()), viewer);
                (midnight(first, viewer), end, first, last, true)
            }
        };
        Occurrence {
            event,
            occurrence: draft.occurrence,
            calendar: draft.calendar,
            start,
            end,
            first_day: public(first),
            last_day: public(last),
            all_day,
            title: draft.title.clone(),
            location: draft.location.clone(),
            repeating: self.repeating(),
            cancelled: self.cancelled,
            tentative: self.tentative,
            pending: self.pending,
        }
    }
}

impl Calendars {
    fn on(&self, account: AccountId) -> bool {
        self.accounts
            .get(&account)
            .is_some_and(|a| a.state != CalendarState::Off)
    }

    fn visible(&self) -> impl Iterator<Item = &CalendarInfo> {
        self.infos.iter().filter(|c| self.on(c.account))
    }

    fn info(&self, id: CalendarId) -> Result<&CalendarInfo> {
        self.visible().find(|c| c.id == id).ok_or(Error::NotFound)
    }

    fn writable(&self, id: CalendarId) -> Result<()> {
        if self.info(id)?.writable {
            Ok(())
        } else {
            Err(invalid("calendar", "it can only be read"))
        }
    }

    fn shown(&self, id: CalendarId) -> bool {
        self.info(id).is_ok_and(|c| c.shown)
    }

    pub(super) fn remove_account(&mut self, id: AccountId) {
        self.accounts.remove(&id);
        let gone: Vec<CalendarId> = self
            .infos
            .iter()
            .filter(|c| c.account == id)
            .map(|c| c.id)
            .collect();
        self.infos.retain(|c| c.account != id);
        self.events.retain(|_, e| !gone.contains(&e.draft.calendar));
        self.conflicts.retain(|c| c.account != id);
    }

    fn state(&self, account: AccountId) -> CalendarState {
        self.accounts
            .get(&account)
            .map_or(CalendarState::New, |a| a.state.clone())
    }
}

fn person(name: &str, email: &str) -> Person {
    Person {
        name: name.into(),
        email: email.into(),
    }
}

fn attendee(name: &str, email: &str, answer: Answer) -> Attendee {
    Attendee {
        person: person(name, email),
        answer,
    }
}

/// Fills in calendars and events around today. `accounts` are personal, work, IMAP, POP3.
pub(super) fn fill(state: &mut State, accounts: &[AccountId; 4], options: &Options) {
    let now = crate::format::now();
    let read = if options.offline {
        CalendarState::Offline { since: now - 600 }
    } else {
        CalendarState::UpToDate { at: now }
    };
    let states = [
        read.clone(),
        read,
        CalendarState::NotFound,
        CalendarState::Off,
    ];
    for (account, found) in accounts.iter().zip(states) {
        state.calendar.accounts.insert(
            *account,
            Account {
                state: found,
                url: None,
            },
        );
    }
    let mut calendar = |account: AccountId, name: &str, colour: u32, writable: bool| {
        let id = state.id();
        let default = state.calendar.infos.is_empty();
        state.calendar.infos.push(CalendarInfo {
            id,
            account,
            name: name.into(),
            colour,
            writable,
            shown: true,
            default,
        });
        id
    };
    let work = calendar(accounts[1], "Calendar", 0x8FA2FF, true);
    let team = calendar(accounts[1], "Team calendar", 0x5BD69B, true);
    let trips = calendar(accounts[0], "Trips", 0xF4B43A, true);
    let holidays = calendar(accounts[0], "Holidays", 0xE57373, false);

    let name = local_name();
    let here = zone(&name);
    let today = local(now, &here).date();
    let on = |days: i64| today.saturating_add(days.days());
    let timed = |day: Date, from: (i8, i8), minutes: i64, title: &str, place: &str, calendar| {
        let start = instant(day.at(from.0, from.1, 0, 0), &here);
        EventDraft {
            event: None,
            occurrence: 0,
            calendar,
            title: title.into(),
            location: place.into(),
            notes: String::new(),
            time: EventTime::Timed {
                start,
                end: start + minutes * 60,
                zone: name.clone(),
            },
            repeat: Repeat::default(),
            reminders: Vec::new(),
        }
    };
    let all_day = |first: Date, last: Date, title: &str, calendar| EventDraft {
        time: EventTime::AllDay {
            first: public(first),
            last: public(last),
        },
        ..timed(first, (0, 0), 0, title, "", calendar)
    };
    let repeat = |kind| Repeat {
        kind,
        interval: 1,
        ..Repeat::default()
    };

    let mut events = Vec::new();
    // Every working day, since some weeks ago.
    let monday = on(-28 - i64::from(today.weekday().to_monday_zero_offset()));
    events.push(Entry::new(EventDraft {
        repeat: Repeat {
            weekdays: vec![1, 2, 3, 4, 5],
            ..repeat(RepeatKind::Weekly)
        },
        ..timed(monday, (9, 0), 30, "Team stand-up", "Video call", work)
    }));
    events.push(Entry {
        attendees: vec![
            attendee("Daniel Mwangi", "daniel@example.com", Answer::Accepted),
            attendee("Leila Hassan", "leila@example.com", Answer::Tentative),
            attendee("Tomás Rivera", "tomas@example.com", Answer::NeedsAction),
        ],
        organiser: Some(person("Alex Example", "work@example.com")),
        ..Entry::new(EventDraft {
            notes: "Agenda: https://example.org/agenda\n\nPlease read the summary before we meet."
                .into(),
            repeat: Repeat {
                until: Some(public(today.saturating_add(6.months()))),
                ..repeat(RepeatKind::Weekly)
            },
            reminders: vec![15],
            ..timed(on(-14), (11, 0), 90, "Rollout review", "Boardroom 2", work)
        })
    });
    events.push(Entry::new(all_day(today, today, "Aisha on leave", team)));
    events.push(Entry::new(EventDraft {
        reminders: vec![10, 60],
        ..timed(on(1), (14, 0), 60, "Budget planning", "Room 4", work)
    }));
    // From somebody else: it can be read and declined, not changed.
    events.push(Entry {
        invitation: true,
        organiser: Some(person("Ines Duarte", "ines@example.com")),
        attendees: vec![
            attendee("Alex Example", "work@example.com", Answer::NeedsAction),
            attendee("Samuel Kiprono", "samuel@example.com", Answer::Accepted),
            attendee("Wanjiru Kamau", "wanjiru@example.com", Answer::Declined),
        ],
        ..Entry::new(EventDraft {
            notes: "Bring the boards from last time.".into(),
            ..timed(
                on(1),
                (14, 30),
                90,
                "Design workshop",
                "Studio, 2nd floor",
                work,
            )
        })
    });
    events.push(Entry {
        tentative: true,
        ..Entry::new(timed(on(2), (10, 0), 60, "Vendor call", "", work))
    });
    events.push(Entry {
        cancelled: true,
        ..Entry::new(timed(on(2), (12, 30), 45, "Lunch talk", "Canteen", team))
    });
    events.push(Entry::new(all_day(
        on(4),
        on(6),
        "Trip to the coast",
        trips,
    )));
    events.push(Entry::new(all_day(
        on(9),
        on(9),
        "Public holiday",
        holidays,
    )));
    events.push(Entry::new(EventDraft {
        repeat: repeat(RepeatKind::Yearly),
        ..all_day(
            on(12).saturating_sub(1.year()),
            on(12).saturating_sub(1.year()),
            "Leila's birthday",
            trips,
        )
    }));
    // Something on other days of the months around, for the dots of the grid.
    let first = today.first_of_month();
    for month in -1..=1 {
        let first = first.saturating_add(month.months());
        for (day, calendars) in [
            (3, vec![work, team]),
            (8, vec![work]),
            (11, vec![trips]),
            (17, vec![work, team]),
            (22, vec![work, trips]),
            (25, vec![team]),
        ] {
            let day = first.saturating_add((day - 1).days());
            // Today and the days after it stay as described above.
            if (today..=on(2)).contains(&day) {
                continue;
            }
            for (ix, calendar) in calendars.into_iter().enumerate() {
                let from = (10 + ix as i8 * 3, 30);
                events.push(Entry::new(timed(
                    day,
                    from,
                    60,
                    "Site review",
                    "",
                    calendar,
                )));
            }
        }
    }
    for entry in events {
        let id = state.id();
        state.calendar.events.insert(id, entry);
    }
    if options.conflict {
        add_conflict(state);
    }
}

/// The server had a newer "Budget planning" than the one changed here.
fn add_conflict(state: &mut State) {
    let found = state
        .calendar
        .events
        .iter()
        .find(|(_, e)| e.draft.title == "Budget planning")
        .map(|(id, e)| (*id, e.clone()));
    let Some((event, entry)) = found else {
        return;
    };
    let Ok(account) = state.calendar.info(entry.draft.calendar).map(|c| c.account) else {
        return;
    };
    let mine = EventDraft {
        event: Some(event),
        occurrence: key(start_of(&entry.draft.time)),
        location: "Room 7".into(),
        ..entry.draft
    };
    let id = state.id();
    state.calendar.conflicts.push(CalendarConflict {
        id,
        account,
        event: Some(event),
        title: mine.title.clone(),
        text: "It was changed on the server at the same time. The server's version is shown."
            .into(),
        mine: Some(mine),
    });
    state.emit(Event::CalendarChanged);
}

fn check(draft: &EventDraft) -> Result<()> {
    let ordered = match &draft.time {
        EventTime::Timed { start, end, .. } => end >= start,
        EventTime::AllDay { first, last } => {
            civil(*first).is_some() && civil(*last).is_some() && last >= first
        }
    };
    if ordered {
        Ok(())
    } else {
        Err(invalid("time", "it must end after it starts"))
    }
}

/// The calendar part of `AppService`, called from there.
impl DemoService {
    /// Makes a conflict, as when the event was changed on the server too.
    #[cfg(test)]
    pub fn make_conflict(&self) {
        add_conflict(&mut self.state());
    }

    pub(super) fn cal_list(&self) -> Vec<CalendarInfo> {
        self.state().calendar.visible().cloned().collect()
    }

    pub(super) fn cal_set_shown(&self, id: CalendarId, shown: bool) -> Result<()> {
        let mut state = self.state();
        let info = state.calendar.infos.iter_mut().find(|c| c.id == id);
        info.ok_or(Error::NotFound)?.shown = shown;
        state.emit(Event::CalendarChanged);
        Ok(())
    }

    pub(super) fn cal_set_default(&self, id: CalendarId) -> Result<()> {
        let mut state = self.state();
        state.calendar.writable(id)?;
        for info in &mut state.calendar.infos {
            info.default = info.id == id;
        }
        state.emit(Event::CalendarChanged);
        Ok(())
    }

    pub(super) fn cal_state(&self, account: AccountId) -> Result<CalendarState> {
        let state = self.state();
        state.account(account)?;
        Ok(state.calendar.state(account))
    }

    pub(super) fn cal_url(&self, account: AccountId) -> Option<String> {
        let state = self.state();
        state.calendar.accounts.get(&account)?.url.clone()
    }

    fn cal_account(&self, account: AccountId, change: impl FnOnce(&mut Account)) -> Result<()> {
        let mut state = self.state();
        state.account(account)?;
        let entry = state.calendar.accounts.entry(account).or_insert(Account {
            state: CalendarState::New,
            url: None,
        });
        change(entry);
        state.emit(Event::CalendarChanged);
        Ok(())
    }

    pub(super) fn cal_set_url(&self, account: AccountId, url: Option<String>) -> Result<()> {
        if url.as_deref().is_some_and(|u| !u.starts_with("https://")) {
            return Err(invalid("url", "enter an address that starts with https://"));
        }
        self.cal_account(account, |a| {
            a.url = url;
            a.state = CalendarState::New;
        })
    }

    pub(super) fn cal_set_enabled(&self, account: AccountId, on: bool) -> Result<()> {
        self.cal_account(account, |a| {
            a.state = if on {
                CalendarState::New
            } else {
                CalendarState::Off
            }
        })
    }

    pub(super) fn cal_refresh(&self) -> bool {
        self.network();
        let mut state = self.state();
        let at = crate::format::now();
        let with: Vec<AccountId> = state.calendar.infos.iter().map(|c| c.account).collect();
        for (id, account) in &mut state.calendar.accounts {
            if account.state == CalendarState::Off {
                continue;
            }
            let odd = account.url.as_deref().filter(|u| u.contains("unreachable"));
            account.state = if self.options.offline {
                match account.state {
                    CalendarState::Offline { since } => CalendarState::Offline { since },
                    _ => CalendarState::Offline { since: at },
                }
            } else if odd.is_some() {
                CalendarState::Failed {
                    text: "Could not reach that address".into(),
                }
            } else if with.contains(id) {
                CalendarState::UpToDate { at }
            } else {
                CalendarState::NotFound
            };
        }
        state.emit(Event::CalendarChanged);
        true
    }

    pub(super) fn cal_occurrences(&self, from: i64, to: i64, viewer: &str) -> Vec<Occurrence> {
        let state = self.state();
        let viewer = zone(viewer);
        let mut out: Vec<Occurrence> = state
            .calendar
            .events
            .iter()
            .filter(|(_, e)| state.calendar.shown(e.draft.calendar))
            .flat_map(|(id, e)| {
                let rows = e.all(to).into_iter().map(|d| e.row(*id, &d, &viewer));
                rows.collect::<Vec<_>>()
            })
            .filter(|o| o.start < to && (o.end > from || (o.start == o.end && o.start >= from)))
            .collect();
        out.sort_by(|a, b| {
            (a.start, !a.all_day, &a.title, a.event).cmp(&(b.start, !b.all_day, &b.title, b.event))
        });
        out
    }

    pub(super) fn cal_detail(
        &self,
        id: EventId,
        occurrence: i64,
        zone_name: &str,
    ) -> Result<EventDetail> {
        let state = self.state();
        let entry = state.calendar.events.get(&id).ok_or(Error::NotFound)?;
        let mut draft = entry.one(occurrence).ok_or(Error::NotFound)?;
        draft.event = Some(id);
        let writable = state.calendar.info(draft.calendar)?.writable;
        let reason = if !writable {
            "This calendar can only be read"
        } else if entry.invitation {
            "Someone else organises this event"
        } else {
            ""
        };
        Ok(EventDetail {
            row: entry.row(id, &draft, &zone(zone_name)),
            repeat_text: words(&entry.draft.repeat, start_of(&entry.draft.time).date()),
            draft,
            organiser: entry.organiser.clone(),
            attendees: entry.attendees.clone(),
            editable: reason.is_empty(),
            deletable: writable,
            read_only_reason: reason.into(),
            invitation: entry.invitation,
            notifies_others: writable && !entry.attendees.is_empty(),
        })
    }

    pub(super) fn cal_save(&self, draft: EventDraft, scope: EditScope) -> Result<EventId> {
        check(&draft)?;
        let id = {
            let mut state = self.state();
            let id = match draft.event {
                None => {
                    state.calendar.writable(draft.calendar)?;
                    let id = state.id();
                    let entry = Entry::new(EventDraft {
                        occurrence: 0,
                        ..draft
                    });
                    state.calendar.events.insert(id, entry);
                    id
                }
                Some(id) => {
                    let entry = state.calendar.events.get(&id).ok_or(Error::NotFound)?;
                    let old = entry.one(draft.occurrence).ok_or(Error::NotFound)?;
                    if old.calendar != draft.calendar {
                        return Err(invalid(
                            "calendar",
                            "an event cannot be moved to another calendar yet",
                        ));
                    }
                    state.calendar.writable(old.calendar)?;
                    if entry.invitation {
                        return Err(invalid("event", "someone else organises it"));
                    }
                    let mut entry = entry.clone();
                    if entry.repeating() && scope == EditScope::This {
                        entry.changed.insert(draft.occurrence, Some(draft));
                    } else {
                        // The series moves as far as this occurrence did.
                        let (was, now) = (start_of(&old.time), start_of(&draft.time));
                        let shift = days_between(was.date(), now.date());
                        let first = start_of(&entry.draft.time).date();
                        let first = first.saturating_add(shift.days());
                        if was != now || old.repeat != draft.repeat {
                            entry.changed.clear();
                        }
                        entry.draft = EventDraft {
                            occurrence: 0,
                            time: moved(&draft.time, first.to_datetime(now.time())),
                            ..draft
                        };
                    }
                    state.calendar.events.insert(id, entry);
                    id
                }
            };
            if let Some(entry) = state.calendar.events.get_mut(&id) {
                entry.pending = true;
            }
            state.emit(Event::CalendarChanged);
            id
        };
        self.send_event(id);
        Ok(id)
    }

    /// The change reaches the "server" after a moment, unless the demo is offline.
    fn send_event(&self, id: EventId) {
        if self.options.offline {
            return;
        }
        let this = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(SENDING);
            let mut state = this.state();
            if let Some(entry) = state.calendar.events.get_mut(&id) {
                entry.pending = false;
                state.emit(Event::CalendarChanged);
            }
        });
    }

    pub(super) fn cal_delete(&self, id: EventId, occurrence: i64, scope: EditScope) -> Result<()> {
        let mut state = self.state();
        let entry = state.calendar.events.get(&id).ok_or(Error::NotFound)?;
        state.calendar.writable(entry.draft.calendar)?;
        if entry.repeating() && scope == EditScope::This {
            if entry.invitation {
                return Err(invalid(
                    "event",
                    "an invitation can only be deleted as a whole",
                ));
            }
            if let Some(entry) = state.calendar.events.get_mut(&id) {
                entry.changed.insert(occurrence, None);
            }
        } else {
            state.calendar.events.remove(&id);
        }
        state.emit(Event::CalendarChanged);
        Ok(())
    }

    pub(super) fn cal_reminders(&self, from: i64, to: i64, viewer: &str) -> Vec<Reminder> {
        let state = self.state();
        let viewer = zone(viewer);
        let mut out = Vec::new();
        for (id, entry) in &state.calendar.events {
            if entry.cancelled || !state.calendar.shown(entry.draft.calendar) {
                continue;
            }
            for draft in entry.all(to + 30 * DAY) {
                let row = entry.row(*id, &draft, &viewer);
                for minutes in &draft.reminders {
                    let at = row.start - 60 * i64::from(*minutes);
                    if (from..to).contains(&at) {
                        out.push(Reminder {
                            at,
                            event: *id,
                            occurrence: row.occurrence,
                            calendar: row.calendar,
                            title: row.title.clone(),
                            location: row.location.clone(),
                            start: row.start,
                            all_day: row.all_day,
                        });
                    }
                }
            }
        }
        out.sort_by_key(|r| (r.at, r.event));
        out
    }

    pub(super) fn cal_conflicts(&self) -> Vec<CalendarConflict> {
        self.state().calendar.conflicts.clone()
    }

    pub(super) fn cal_dismiss(&self, id: ConflictId) {
        let mut state = self.state();
        state.calendar.conflicts.retain(|c| c.id != id);
        state.emit(Event::CalendarChanged);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::AppService as _;

    const ZONE: &str = "Africa/Nairobi";

    fn demo() -> DemoService {
        DemoService::new(Options::default())
    }

    fn week(demo: &DemoService) -> Vec<Occurrence> {
        let now = crate::format::now();
        demo.occurrences(now - DAY, now + 7 * DAY, ZONE)
            .expect("occurrences")
    }

    fn at(day: Date, hour: i8) -> EventTime {
        let start = instant(day.at(hour, 0, 0, 0), &zone(ZONE));
        EventTime::Timed {
            start,
            end: start + 3600,
            zone: ZONE.into(),
        }
    }

    fn draft(calendar: CalendarId, day: Date, kind: RepeatKind) -> EventDraft {
        EventDraft {
            event: None,
            occurrence: 0,
            calendar,
            title: "Test".into(),
            location: String::new(),
            notes: String::new(),
            time: at(day, 9),
            repeat: Repeat {
                kind,
                ..Repeat::default()
            },
            reminders: vec![10],
        }
    }

    fn found(demo: &DemoService, from: Date, days: i64) -> Vec<Occurrence> {
        let from = midnight(from, &zone(ZONE));
        let mut rows = demo
            .occurrences(from, from + days * DAY, ZONE)
            .expect("occurrences");
        rows.retain(|o| o.title.starts_with("Test"));
        rows
    }

    fn starts(rows: &[Occurrence]) -> Vec<u32> {
        rows.iter().map(|o| o.first_day.day).collect()
    }

    #[test]
    fn the_sample_has_every_kind_of_event() {
        let demo = demo();
        let rows = week(&demo);
        assert!(rows.iter().any(|o| o.repeating));
        assert!(rows.iter().any(|o| o.all_day));
        assert!(rows.iter().any(|o| o.tentative));
        assert!(rows.iter().any(|o| o.cancelled));
        for row in &rows {
            let detail = demo
                .event_detail(row.event, row.occurrence, ZONE)
                .expect("detail");
            assert_eq!(&detail.row, row);
        }
        let calendars = demo.calendars().expect("calendars");
        assert_eq!(calendars.iter().filter(|c| c.default).count(), 1);
        assert!(calendars.iter().any(|c| !c.writable));
        assert!(demo.calendar_conflicts().expect("conflicts").is_empty());
        demo.make_conflict();
        assert_eq!(demo.calendar_conflicts().expect("conflicts").len(), 1);
    }

    #[test]
    fn one_or_all_of_a_series_can_be_changed_and_deleted() {
        let demo = demo();
        let calendar = demo.calendars().expect("calendars")[0].id;
        // A Monday.
        let day = date(2030, 1, 7);
        let id = demo
            .save_event(draft(calendar, day, RepeatKind::Daily), EditScope::All)
            .expect("saved");
        let rows = found(&demo, day, 4);
        assert_eq!(starts(&rows), [7, 8, 9, 10]);
        assert!(rows[0].pending);

        let mut one = demo
            .event_detail(id, rows[1].occurrence, ZONE)
            .expect("detail")
            .draft;
        one.title = "Test, moved".into();
        one.time = at(date(2030, 1, 8), 15);
        demo.save_event(one, EditScope::This).expect("saved");
        let rows = found(&demo, day, 4);
        assert_eq!(rows[1].title, "Test, moved");
        assert_eq!(rows[1].start - rows[0].start, 30 * 3600);

        demo.delete_event(id, rows[1].occurrence, EditScope::This)
            .expect("deleted");
        assert_eq!(starts(&found(&demo, day, 4)), [7, 9, 10]);

        // Moving all by a day moves the first one too.
        let mut all = demo
            .event_detail(id, rows[2].occurrence, ZONE)
            .expect("detail")
            .draft;
        all.time = at(date(2030, 1, 10), 8);
        demo.save_event(all, EditScope::All).expect("saved");
        assert_eq!(starts(&found(&demo, day, 4)), [8, 9, 10]);

        demo.delete_event(id, 0, EditScope::All).expect("deleted");
        assert!(found(&demo, day, 4).is_empty());
    }

    #[test]
    fn rules_follow_the_calendar() {
        let every = |kind, weekdays: &[u32]| Repeat {
            kind,
            weekdays: weekdays.to_vec(),
            ..Repeat::default()
        };
        // The 31st, only where there is one.
        let monthly = days(
            &every(RepeatKind::Monthly, &[]),
            date(2026, 1, 31),
            date(2026, 6, 1),
        );
        assert_eq!(
            monthly,
            [date(2026, 1, 31), date(2026, 3, 31), date(2026, 5, 31)]
        );
        let weekly = every(RepeatKind::Weekly, &[1, 3]);
        assert_eq!(
            days(&weekly, date(2026, 12, 30), date(2027, 1, 7)),
            [date(2026, 12, 30), date(2027, 1, 4), date(2027, 1, 6)]
        );
        assert_eq!(
            words(&weekly, date(2026, 12, 30)),
            "Every week on Monday and Wednesday"
        );
    }

    #[test]
    fn invitations_and_read_only_calendars_are_refused() {
        let demo = demo();
        let rows = week(&demo);
        let row = rows
            .iter()
            .find(|o| o.title == "Design workshop")
            .expect("invitation");
        let detail = demo
            .event_detail(row.event, row.occurrence, ZONE)
            .expect("detail");
        assert!(detail.invitation && !detail.editable && detail.deletable);
        assert!(demo.save_event(detail.draft, EditScope::All).is_err());
        let calendars = demo.calendars().expect("calendars");
        let holidays = calendars.iter().find(|c| !c.writable).expect("read only");
        let refused = draft(holidays.id, date(2030, 1, 7), RepeatKind::Never);
        assert!(demo.save_event(refused, EditScope::All).is_err());
        assert!(demo.set_default_calendar(holidays.id).is_err());
    }

    #[test]
    fn hidden_calendars_show_and_ring_nothing() {
        let demo = demo();
        let calendars = demo.calendars().expect("calendars");
        let day = date(2030, 1, 7);
        demo.save_event(
            draft(calendars[0].id, day, RepeatKind::Never),
            EditScope::All,
        )
        .expect("saved");
        let from = midnight(day, &zone(ZONE));
        let ring = || {
            let found = demo.event_reminders(from, from + DAY, ZONE).expect("ok");
            found.iter().filter(|r| r.title == "Test").count()
        };
        assert_eq!((found(&demo, day, 1).len(), ring()), (1, 1));
        demo.set_calendar_shown(calendars[0].id, false).expect("ok");
        assert_eq!((found(&demo, day, 1).len(), ring()), (0, 0));
        demo.set_calendar_shown(calendars[0].id, true).expect("ok");
        demo.set_calendar_enabled(calendars[0].account, false)
            .expect("ok");
        assert_eq!((found(&demo, day, 1).len(), ring()), (0, 0));
        demo.set_calendar_enabled(calendars[0].account, true)
            .expect("ok");
        assert_eq!(demo.refresh_calendars(Duration::from_secs(1)), Ok(true));
        assert!(matches!(
            demo.calendar_state(calendars[0].account),
            Ok(CalendarState::UpToDate { .. })
        ));
        assert_eq!(found(&demo, day, 1).len(), 1);
    }
}
