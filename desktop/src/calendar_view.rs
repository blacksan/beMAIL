//! What the calendar screen shows, worked out without any drawing: which days a grid has,
//! where events go in it, the words of the agenda, and reading it all from the service.

use std::collections::{BTreeMap, HashMap};

use bemail_engine::*;
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{Timestamp as Instant, ToSpan, Zoned};

use crate::service::AppService;

/// Days of agenda shown at a time, and how far it can be read on.
pub const SPAN: i64 = 31;
pub const MAX_SPAN: i64 = SPAN * 24;
/// Read beyond what is visible on either side, so stepping to the next month waits for nothing.
const MARGIN: i64 = 38;

const DOTS: usize = 3;
const NO_COLOUR: u32 = 0x808080;
const DAY_MINUTES: u32 = 24 * 60;
/// The shortest an event is drawn among the hours.
const SHORTEST: u32 = 30;

pub fn date(day: CalendarDate) -> Date {
    Date::new(day.year as i16, day.month as i8, day.day as i8).unwrap_or(Date::ZERO)
}

pub fn calendar_date(day: Date) -> CalendarDate {
    CalendarDate {
        year: day.year().into(),
        month: day.month() as u32,
        day: day.day() as u32,
    }
}

pub fn plus(day: Date, days: i64) -> Date {
    day.saturating_add(days.days())
}

fn days_between(from: Date, to: Date) -> i64 {
    from.until(to).map_or(0, |span| span.get_days().into())
}

pub fn zoned(at: Timestamp, zone: &TimeZone) -> Zoned {
    Instant::from_second(at)
        .unwrap_or(Instant::UNIX_EPOCH)
        .to_zoned(zone.clone())
}

/// The first instant of a day.
fn midnight(day: Date, zone: &TimeZone) -> Timestamp {
    day.to_zoned(zone.clone())
        .map_or(0, |at| at.timestamp().as_second())
}

// ---- weeks and months ----

/// The day weeks start on where the system says the user is.
pub fn first_weekday() -> Weekday {
    let set = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
    let named = if cfg!(any(target_os = "macos", windows)) {
        None
    } else {
        set("LC_ALL").or_else(|| set("LC_TIME"))
    };
    named
        .or_else(sys_locale::get_locale)
        .map_or(Weekday::Monday, |locale| first_weekday_of(&locale))
}

/// From a locale such as `en-US` or `en_US.UTF-8`; the lists are Unicode's.
fn first_weekday_of(locale: &str) -> Weekday {
    const SUNDAY: &str = "AG AS BD BR BS BT BW BZ CA CO DM DO ET GT GU HK HN ID IL IN IS JM JP \
        KE KH KR LA MH MM MO MT MX MZ NI NP PA PE PH PK PR PT PY SA SV TH TT TW UM US VE VI WS \
        YE ZA ZW";
    const SATURDAY: &str = "AE AF BH DJ DZ EG IQ IR JO KW LY OM QA SD SY";
    let plain = locale.split(['.', '@']).next().unwrap_or_default();
    let region = plain
        .split(['-', '_'])
        .skip(1)
        .find(|part| part.len() == 2)
        .unwrap_or_default()
        .to_ascii_uppercase();
    let within = |list: &str| list.split_whitespace().any(|r| r == region);
    if within(SUNDAY) {
        Weekday::Sunday
    } else if within(SATURDAY) {
        Weekday::Saturday
    } else if region == "MV" {
        Weekday::Friday
    } else {
        Weekday::Monday
    }
}

pub fn week_start(day: Date, first: Weekday) -> Date {
    plus(day, -i64::from(day.weekday().since(first)))
}

/// The first days of the whole weeks that show the month of `day`.
pub fn month_weeks(day: Date, first: Weekday) -> Vec<Date> {
    let from = week_start(day.first_of_month(), first);
    let last = day.last_of_month();
    (0..6)
        .map(|week| plus(from, week * 7))
        .take_while(|start| *start <= last)
        .collect()
}

pub fn same_month(a: Date, b: Date) -> bool {
    (a.year(), a.month()) == (b.year(), b.month())
}

/// The day chosen on going to another month: today if it is in it, otherwise its first day.
pub fn step_month(chosen: Date, by: i32, today: Date) -> Date {
    let first = chosen.first_of_month().saturating_add(by.months());
    if same_month(first, today) {
        today
    } else {
        first
    }
}

// ---- words ----

pub fn month_title(day: Date) -> String {
    day.strftime("%B %Y").to_string()
}

pub fn chosen_subtitle(day: Date) -> String {
    day.strftime("%A %-d").to_string()
}

pub fn full_date(day: Date) -> String {
    day.strftime("%-d %B %Y").to_string()
}

fn short_date(day: Date, today: Date) -> String {
    let format = if day.year() == today.year() {
        "%a %-d %b"
    } else {
        "%-d %b %Y"
    };
    day.strftime(format).to_string()
}

pub fn day_heading(day: Date, today: Date) -> String {
    let year = if day.year() == today.year() {
        ""
    } else {
        " %Y"
    };
    let short = day.strftime(&format!("%-d %B{year}")).to_string();
    match days_between(today, day) {
        0 => format!("Today, {short}"),
        1 => format!("Tomorrow, {short}"),
        -1 => format!("Yesterday, {short}"),
        _ => format!("{} {short}", day.strftime("%A")),
    }
}

pub fn title(o: &Occurrence) -> &str {
    if o.title.trim().is_empty() {
        "(no title)"
    } else {
        o.title.trim()
    }
}

/// "09:00 Team stand-up", or only the title of an event that takes the whole day.
pub fn brief(o: &Occurrence, zone: &TimeZone) -> String {
    if o.all_day {
        title(o).to_string()
    } else {
        format!("{} {}", crate::format::clock(o.start, zone), title(o))
    }
}

/// The two lines of the time column, for one of the days an event is on.
pub fn time_lines(o: &Occurrence, day: Date, zone: &TimeZone) -> (String, String) {
    let starts = date(o.first_day) == day;
    let ends = date(o.last_day) == day;
    let clock = |at| crate::format::clock(at, zone);
    let (a, b) = match (starts, ends) {
        _ if o.all_day => ("All".into(), "day".into()),
        (false, false) => ("All".into(), "day".into()),
        (false, true) => ("Until".into(), clock(o.end)),
        (true, false) => ("From".into(), clock(o.start)),
        (true, true) => (clock(o.start), clock(o.end)),
    };
    (a, b)
}

/// Where it is, or else its calendar, and anything unusual about it.
pub fn subtitle(o: &Occurrence, calendar: Option<&CalendarInfo>) -> String {
    let place = match o.location.trim() {
        "" => calendar.map_or("", |c| c.name.as_str()),
        place => place,
    };
    [
        (true, place),
        (o.cancelled, "Cancelled"),
        (o.tentative, "Tentative"),
        (o.pending, "Not yet sent"),
    ]
    .into_iter()
    .filter(|(on, text)| *on && !text.is_empty())
    .map(|(_, text)| text)
    .collect::<Vec<_>>()
    .join(" \u{b7} ")
}

/// When the user's version of a conflict was.
pub fn mine_text(conflict: &CalendarConflict, today: Date, zone: &TimeZone) -> String {
    let Some(mine) = &conflict.mine else {
        return "You had deleted it.".into();
    };
    let time = match &mine.time {
        EventTime::AllDay { first, .. } => short_date(date(*first), today),
        EventTime::Timed { start, .. } => format!(
            "{}, {}",
            short_date(zoned(*start, zone).date(), today),
            crate::format::clock(*start, zone)
        ),
    };
    format!("Yours: {}, {time}", mine.title)
}

/// Whether putting the user's version back needs to be told how much of a series it is for.
pub fn asks_scope(conflict: &CalendarConflict) -> bool {
    conflict.event.is_some()
        && (conflict.mine.as_ref()).is_some_and(|m| m.repeat.kind != RepeatKind::Never)
}

// ---- what the screen is ----

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Events,
    Looking,
    NoneFound,
    TurnedOff,
    Offline,
    NeedsPassword(AccountId),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Status {
    pub account: AccountId,
    pub name: String,
    pub state: CalendarState,
}

pub fn content(has_calendars: bool, statuses: &[Status]) -> Content {
    use CalendarState as S;
    if has_calendars {
        return Content::Events;
    }
    let find = |wanted: fn(&S) -> bool| statuses.iter().find(|s| wanted(&s.state));
    if let Some(status) = find(|s| matches!(s, S::NeedsPassword)) {
        Content::NeedsPassword(status.account)
    } else if let Some(S::Failed { text }) =
        find(|s| matches!(s, S::Failed { .. })).map(|s| &s.state)
    {
        Content::Failed(text.clone())
    } else if find(|s| matches!(s, S::New)).is_some() {
        Content::Looking
    } else if find(|s| matches!(s, S::Offline { .. })).is_some() {
        Content::Offline
    } else if !statuses.is_empty() && find(|s| !matches!(s, S::Off)).is_none() {
        Content::TurnedOff
    } else {
        Content::NoneFound
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub account: AccountId,
    pub title: String,
    pub text: String,
    pub needs_password: bool,
}

/// What to say beside the events when an account has trouble.
pub fn notices(statuses: &[Status]) -> Vec<Notice> {
    let notice = |s: &Status| {
        let (title, text) = match &s.state {
            CalendarState::NeedsPassword => (
                format!("{} needs attention", s.name),
                "The calendar did not accept the password.".into(),
            ),
            CalendarState::Offline { .. } => (
                format!("{} is offline", s.name),
                "Showing the events on this computer.".into(),
            ),
            CalendarState::Failed { text } => {
                (format!("{}: calendar problem", s.name), text.clone())
            }
            _ => return None,
        };
        Some(Notice {
            account: s.account,
            title,
            text,
            needs_password: s.state == CalendarState::NeedsPassword,
        })
    };
    statuses.iter().filter_map(notice).collect()
}

// ---- reading ----

/// The days from `from` to before `until`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub from: Date,
    pub until: Date,
}

impl Range {
    /// What the screen needs with this day chosen: its month's grid and the agenda after it.
    pub fn needed(chosen: Date, span: i64, first: Weekday) -> Self {
        let from = week_start(chosen.first_of_month(), first);
        // A week view can reach into the next month, never past the last week of this one.
        let grid = plus(week_start(chosen.last_of_month(), first), 7);
        Self {
            from,
            until: grid.max(plus(chosen, span)),
        }
    }

    pub fn holds(&self, other: Self) -> bool {
        self.from <= other.from && other.until <= self.until
    }

    pub fn widened(self) -> Self {
        Self {
            from: plus(self.from, -MARGIN),
            until: plus(self.until, MARGIN),
        }
    }
}

pub struct Loaded {
    pub range: Range,
    pub occurrences: Vec<Occurrence>,
    by_day: BTreeMap<Date, Vec<usize>>,
    pub calendars: HashMap<CalendarId, CalendarInfo>,
    pub statuses: Vec<Status>,
    pub conflicts: Vec<CalendarConflict>,
}

impl Loaded {
    /// Touches only the disk.
    pub fn read(
        service: &dyn AppService,
        range: Range,
        zone_name: &str,
        zone: &TimeZone,
    ) -> Result<Self> {
        let statuses = service
            .accounts()?
            .into_iter()
            .map(|a| {
                Ok(Status {
                    account: a.id,
                    state: service.calendar_state(a.id)?,
                    name: a.settings.name,
                })
            })
            .collect::<Result<_>>()?;
        let occurrences = service.occurrences(
            midnight(range.from, zone),
            midnight(range.until, zone),
            zone_name,
        )?;
        Ok(Self {
            range,
            by_day: by_day(&occurrences, range),
            occurrences,
            calendars: service
                .calendars()?
                .into_iter()
                .map(|c| (c.id, c))
                .collect(),
            statuses,
            conflicts: service.calendar_conflicts()?,
        })
    }

    pub fn content(&self) -> Content {
        content(!self.calendars.is_empty(), &self.statuses)
    }

    pub fn can_create(&self) -> bool {
        self.calendars.values().any(|c| c.writable)
    }

    pub fn calendar(&self, o: &Occurrence) -> Option<&CalendarInfo> {
        self.calendars.get(&o.calendar)
    }

    pub fn colour(&self, o: &Occurrence) -> u32 {
        self.calendar(o).map_or(NO_COLOUR, |c| c.colour)
    }

    /// The events of a day, in the order of its agenda.
    pub fn on(&self, day: Date) -> &[usize] {
        self.by_day.get(&day).map_or(&[], Vec::as_slice)
    }

    /// The colours of a day's first events.
    pub fn dots(&self, day: Date) -> Vec<u32> {
        self.on(day)
            .iter()
            .take(DOTS)
            .map(|ix| self.colour(&self.occurrences[*ix]))
            .collect()
    }

    /// The chosen day, even if empty, and the later days that have events.
    pub fn agenda(&self, chosen: Date, span: i64) -> Vec<(Date, &[usize])> {
        let later = self
            .by_day
            .range(plus(chosen, 1)..plus(chosen, span.max(1)))
            .map(|(day, list)| (*day, list.as_slice()));
        std::iter::once((chosen, self.on(chosen)))
            .chain(later)
            .collect()
    }
}

/// All-day events and those that go on through the day first, then by start.
fn by_day(occurrences: &[Occurrence], range: Range) -> BTreeMap<Date, Vec<usize>> {
    let mut days: BTreeMap<Date, Vec<usize>> = BTreeMap::new();
    for (ix, o) in occurrences.iter().enumerate() {
        let mut day = date(o.first_day).max(range.from);
        let last = date(o.last_day).min(plus(range.until, -1));
        while day <= last {
            days.entry(day).or_default().push(ix);
            day = plus(day, 1);
        }
    }
    for (day, list) in &mut days {
        list.sort_by_key(|ix| {
            let o = &occurrences[*ix];
            let whole = o.all_day || (date(o.first_day) < *day && *day < date(o.last_day));
            (!whole, o.start, &o.title)
        });
    }
    days
}

// ---- placing events in a week ----

/// An event across one or more days of a week.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub occurrence: usize,
    /// Columns 0 to 6, both inclusive.
    pub first: usize,
    pub last: usize,
    pub lane: usize,
    /// Whether it begins and ends within this week.
    pub starts: bool,
    pub ends: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Bars {
    pub shown: Vec<Bar>,
    /// For each day, how many did not fit.
    pub hidden: [usize; 7],
}

/// Puts the events of the week from `start` in `lines` lines. An event keeps its line over
/// all its days; where a day has too many, its last line is left free for "+N more".
pub fn bars(
    occurrences: &[Occurrence],
    start: Date,
    lines: usize,
    include: impl Fn(&Occurrence) -> bool,
) -> Bars {
    let end = plus(start, 6);
    let mut found: Vec<(usize, &Occurrence)> = occurrences
        .iter()
        .enumerate()
        .filter(|(_, o)| date(o.first_day) <= end && date(o.last_day) >= start && include(o))
        .collect();
    found.sort_by_key(|(_, o)| {
        let several = o.first_day < o.last_day;
        let length = days_between(date(o.first_day), date(o.last_day));
        let from = date(o.first_day).max(start);
        (!several, from, -length, !o.all_day, o.start, &o.title)
    });
    let mut lanes: Vec<[bool; 7]> = Vec::new();
    let mut placed = Vec::new();
    for (ix, o) in found {
        let column = |day: Date| days_between(start, day).clamp(0, 6) as usize;
        let (first, last) = (column(date(o.first_day)), column(date(o.last_day)));
        let free = |lane: &[bool; 7]| !lane[first..=last].contains(&true);
        let lane = lanes.iter().position(free).unwrap_or_else(|| {
            lanes.push([false; 7]);
            lanes.len() - 1
        });
        lanes[lane][first..=last].fill(true);
        placed.push(Bar {
            occurrence: ix,
            first,
            last,
            lane,
            starts: date(o.first_day) >= start,
            ends: date(o.last_day) <= end,
        });
    }
    let mut crowded = [false; 7];
    for bar in placed.iter().filter(|b| b.lane >= lines) {
        crowded[bar.first..=bar.last].fill(true);
    }
    let mut result = Bars::default();
    for bar in placed {
        let days = bar.first..=bar.last;
        let room = if crowded[days.clone()].contains(&true) {
            lines.saturating_sub(1)
        } else {
            lines
        };
        if bar.lane < room {
            result.shown.push(bar);
        } else {
            days.for_each(|day| result.hidden[day] += 1);
        }
    }
    result
}

/// Whether a week view shows it above the hours: it takes whole days.
pub fn above_hours(o: &Occurrence) -> bool {
    o.all_day || o.end - o.start >= 24 * 3600
}

/// An event among the hours of one day, in minutes after midnight on the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub occurrence: usize,
    pub from: u32,
    pub to: u32,
    /// Events at the same time stand beside each other.
    pub column: usize,
    pub columns: usize,
}

pub fn minute_of_day(at: Timestamp, zone: &TimeZone) -> u32 {
    let at = zoned(at, zone);
    at.hour() as u32 * 60 + at.minute() as u32
}

pub fn slots(loaded: &Loaded, day: Date, zone: &TimeZone) -> Vec<Slot> {
    let mut slots: Vec<Slot> = loaded
        .on(day)
        .iter()
        .map(|ix| (*ix, &loaded.occurrences[*ix]))
        .filter(|(_, o)| !above_hours(o))
        .map(|(occurrence, o)| {
            let from = if date(o.first_day) == day {
                minute_of_day(o.start, zone)
            } else {
                0
            };
            let to = if zoned(o.end, zone).date() > day {
                DAY_MINUTES
            } else {
                minute_of_day(o.end, zone)
            };
            let from = from.min(DAY_MINUTES - SHORTEST);
            Slot {
                occurrence,
                from,
                // The clock can go back during an event.
                to: to.max(from + SHORTEST),
                column: 0,
                columns: 1,
            }
        })
        .collect();
    slots.sort_by_key(|s| (s.from, std::cmp::Reverse(s.to)));
    let mut group = 0;
    while group < slots.len() {
        // A group is what hangs together through overlaps; its events are equally wide.
        let mut ends: Vec<u32> = Vec::new();
        let mut next = group;
        while next < slots.len()
            && (next == group || ends.iter().any(|end| slots[next].from < *end))
        {
            let slot = &mut slots[next];
            slot.column = ends
                .iter()
                .position(|end| *end <= slot.from)
                .unwrap_or_else(|| {
                    ends.push(0);
                    ends.len() - 1
                });
            ends[slot.column] = slot.to;
            next += 1;
        }
        for slot in &mut slots[group..next] {
            slot.columns = ends.len();
        }
        group = next;
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date as day;

    const HOUR: i64 = 3600;

    fn nairobi() -> TimeZone {
        TimeZone::get("Africa/Nairobi").expect("zone")
    }

    /// As the engine would give it for this zone.
    fn event(title: &str, from: Zoned, to: Zoned) -> Occurrence {
        let last = if to > from && to.time() == jiff::civil::Time::midnight() {
            plus(to.date(), -1)
        } else {
            to.date()
        };
        Occurrence {
            event: 1,
            occurrence: 0,
            calendar: 1,
            start: from.timestamp().as_second(),
            end: to.timestamp().as_second(),
            first_day: calendar_date(from.date()),
            last_day: calendar_date(last),
            all_day: false,
            title: title.into(),
            location: String::new(),
            repeating: false,
            cancelled: false,
            tentative: false,
            pending: false,
        }
    }

    fn at(day: Date, hour: i8, minute: i8, zone: &TimeZone) -> Zoned {
        day.at(hour, minute, 0, 0)
            .to_zoned(zone.clone())
            .expect("time")
    }

    fn timed(title: &str, on: Date, from: (i8, i8), to: (i8, i8)) -> Occurrence {
        let zone = nairobi();
        event(
            title,
            at(on, from.0, from.1, &zone),
            at(on, to.0, to.1, &zone),
        )
    }

    fn all_day(title: &str, first: Date, last: Date) -> Occurrence {
        let zone = nairobi();
        Occurrence {
            all_day: true,
            ..event(
                title,
                at(first, 0, 0, &zone),
                at(plus(last, 1), 0, 0, &zone),
            )
        }
    }

    fn loaded(occurrences: Vec<Occurrence>) -> Loaded {
        let range = Range {
            from: day(2026, 11, 1),
            until: day(2027, 3, 1),
        };
        Loaded {
            range,
            by_day: by_day(&occurrences, range),
            occurrences,
            calendars: HashMap::new(),
            statuses: Vec::new(),
            conflicts: Vec::new(),
        }
    }

    #[test]
    fn months_are_shown_in_whole_weeks() {
        let december = day(2026, 12, 29);
        let weeks = month_weeks(december, Weekday::Monday);
        assert_eq!(weeks.len(), 5);
        assert_eq!(weeks[0], day(2026, 11, 30));
        assert_eq!(month_weeks(december, Weekday::Sunday)[0], day(2026, 11, 29));
        // Four weeks exactly, and six.
        assert_eq!(month_weeks(day(2027, 2, 9), Weekday::Monday).len(), 4);
        assert_eq!(month_weeks(day(2026, 8, 9), Weekday::Monday).len(), 6);
    }

    #[test]
    fn stepping_months_lands_on_today_or_the_first() {
        let today = day(2026, 12, 29);
        assert_eq!(step_month(today, 1, today), day(2027, 1, 1));
        assert_eq!(step_month(day(2027, 1, 31), -1, today), today);
        assert_eq!(step_month(day(2027, 1, 31), 1, today), day(2027, 2, 1));
    }

    #[test]
    fn weeks_start_where_the_locale_says() {
        for (locale, first) in [
            ("en-US", Weekday::Sunday),
            ("en_US.UTF-8", Weekday::Sunday),
            ("en-GB", Weekday::Monday),
            ("de_DE@euro", Weekday::Monday),
            ("ar-EG", Weekday::Saturday),
            ("zh-Hant-TW", Weekday::Sunday),
            ("C.UTF-8", Weekday::Monday),
            ("en", Weekday::Monday),
        ] {
            assert_eq!(first_weekday_of(locale), first, "{locale}");
        }
    }

    #[test]
    fn headings_name_the_days_near_today() {
        let today = day(2026, 12, 31);
        assert_eq!(day_heading(today, today), "Today, 31 December");
        assert_eq!(
            day_heading(day(2027, 1, 1), today),
            "Tomorrow, 1 January 2027"
        );
        assert_eq!(
            day_heading(day(2026, 12, 30), today),
            "Yesterday, 30 December"
        );
        assert_eq!(day_heading(day(2026, 12, 7), today), "Monday 7 December");
    }

    #[test]
    fn an_event_over_midnight_is_on_both_days() {
        let zone = nairobi();
        let (first, second) = (day(2026, 12, 29), day(2026, 12, 30));
        let party = event("Party", at(first, 22, 0, &zone), at(second, 2, 0, &zone));
        let lines = |d| time_lines(&party, d, &zone);
        assert_eq!(lines(first), ("From".into(), "22:00".into()));
        assert_eq!(lines(second), ("Until".into(), "02:00".into()));
        let loaded = loaded(vec![party]);
        assert_eq!(loaded.on(first), [0]);
        assert_eq!(loaded.on(second), [0]);
        assert!(loaded.on(day(2026, 12, 31)).is_empty());
        let slot = |d| slots(&loaded, d, &zone)[0];
        assert_eq!((slot(first).from, slot(first).to), (22 * 60, 24 * 60));
        assert_eq!((slot(second).from, slot(second).to), (0, 120));
    }

    #[test]
    fn whole_days_come_first_and_ending_at_midnight_is_not_the_next_day() {
        let zone = nairobi();
        let on = day(2026, 12, 29);
        let late = event("Late", at(on, 20, 0, &zone), at(plus(on, 1), 0, 0, &zone));
        let loaded = loaded(vec![
            late,
            timed("Early", on, (8, 0), (9, 0)),
            all_day("Leave", plus(on, -1), plus(on, 2)),
        ]);
        assert_eq!(loaded.on(on), [2, 1, 0]);
        assert_eq!(loaded.on(plus(on, 1)), [2]);
        assert_eq!(slots(&loaded, on, &zone)[1].to, 24 * 60);
        // The agenda has the chosen day even when empty.
        let agenda = loaded.agenda(plus(on, -5), 30);
        assert_eq!(agenda[0], (plus(on, -5), &[] as &[usize]));
        assert_eq!(agenda.len(), 5);
    }

    #[test]
    fn long_events_keep_their_line_and_the_rest_is_counted() {
        let monday = day(2026, 12, 28);
        let list = vec![
            timed("a", monday, (8, 0), (9, 0)),
            all_day("long", plus(monday, -3), plus(monday, 1)),
            timed("b", monday, (10, 0), (11, 0)),
            timed("c", monday, (12, 0), (13, 0)),
            all_day("over the end", plus(monday, 5), plus(monday, 9)),
        ];
        let all = bars(&list, monday, 4, |_| true);
        assert_eq!(all.hidden, [0; 7]);
        let long = all.shown[0];
        assert_eq!((long.occurrence, long.lane), (1, 0));
        assert_eq!((long.first, long.last), (0, 1));
        assert!(!long.starts && long.ends);
        let over = all.shown.iter().find(|b| b.occurrence == 4).expect("bar");
        assert_eq!((over.first, over.last, over.ends), (5, 6, false));
        // Three lines for four events: two and "+2 more".
        let few = bars(&list, monday, 3, |_| true);
        assert_eq!(few.hidden, [2, 0, 0, 0, 0, 0, 0]);
        assert_eq!(few.shown.len(), 3);
        assert_eq!(bars(&list, monday, 0, |_| true).hidden[0], 4);
    }

    #[test]
    fn events_at_the_same_time_share_the_width() {
        let on = day(2026, 12, 29);
        let loaded = loaded(vec![
            timed("a", on, (9, 0), (11, 0)),
            timed("b", on, (9, 30), (10, 0)),
            timed("c", on, (10, 0), (10, 30)),
            timed("d", on, (11, 0), (12, 0)),
            timed("blink", on, (23, 55), (23, 55)),
        ]);
        let slots = slots(&loaded, on, &nairobi());
        let columns: Vec<_> = slots.iter().map(|s| (s.column, s.columns)).collect();
        assert_eq!(columns, [(0, 2), (1, 2), (1, 2), (0, 1), (0, 1)]);
        assert_eq!((slots[4].from, slots[4].to), (23 * 60 + 30, 24 * 60));
    }

    #[test]
    fn a_clock_change_keeps_events_at_their_time_on_the_clock() {
        // The clock goes back from 03:00 to 02:00 on this day.
        let berlin = TimeZone::get("Europe/Berlin").expect("zone");
        let on = day(2026, 10, 25);
        let start = midnight(on, &berlin) + 9 * HOUR;
        assert_eq!(minute_of_day(start, &berlin), 8 * 60);
        assert_eq!(
            midnight(plus(on, 1), &berlin) - midnight(on, &berlin),
            25 * HOUR
        );
    }

    #[test]
    fn without_calendars_the_worst_trouble_is_told() {
        let status = |account, state| Status {
            account,
            name: "Work".into(),
            state,
        };
        let offline = || status(1, CalendarState::Offline { since: 0 });
        let failed = CalendarState::Failed {
            text: "Bad answer".into(),
        };
        assert_eq!(content(true, &[offline()]), Content::Events);
        assert_eq!(content(false, &[]), Content::NoneFound);
        assert_eq!(content(false, &[offline()]), Content::Offline);
        assert_eq!(
            content(false, &[offline(), status(2, CalendarState::New)]),
            Content::Looking
        );
        assert_eq!(
            content(false, &[offline(), status(2, failed)]),
            Content::Failed("Bad answer".into())
        );
        assert_eq!(
            content(false, &[offline(), status(2, CalendarState::NeedsPassword)]),
            Content::NeedsPassword(2)
        );
        let off = || status(3, CalendarState::Off);
        assert_eq!(content(false, &[off(), off()]), Content::TurnedOff);
        assert_eq!(
            content(false, &[off(), status(4, CalendarState::NotFound)]),
            Content::NoneFound
        );
        assert_eq!(notices(&[offline(), off()])[0].title, "Work is offline");
    }

    #[test]
    fn what_is_read_covers_the_grid_and_the_agenda() {
        let chosen = day(2026, 12, 29);
        let needed = Range::needed(chosen, SPAN, Weekday::Monday);
        assert_eq!(needed.from, day(2026, 11, 30));
        assert_eq!(needed.until, day(2027, 1, 29));
        // The neighbouring months are there already.
        let read = needed.widened();
        assert!(read.holds(Range::needed(day(2026, 12, 1), SPAN, Weekday::Monday)));
        assert!(read.holds(Range::needed(day(2027, 1, 1), SPAN, Weekday::Monday)));
        assert!(!read.holds(Range::needed(day(2027, 3, 1), SPAN, Weekday::Monday)));
    }
}
