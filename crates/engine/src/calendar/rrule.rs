//! Repeat rules. Expansion is bounded however odd the rule: a fixed number of periods,
//! candidates and results.

use jiff::ToSpan;
use jiff::civil::{Date, DateTime, Weekday};

/// Days, weeks, months or years stepped through at most.
const MAX_PERIODS: i64 = 40_000;
/// Days looked at, at most.
const MAX_CANDIDATES: usize = 200_000;
const MAX_YEAR: i16 = 2200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// `None`: a frequency or part that is not supported; only the start is shown.
    pub freq: Option<Freq>,
    pub interval: u32,
    pub count: Option<u32>,
    /// As written: a date, a local time, or with `Z` a UTC time.
    pub until: Option<String>,
    pub by_day: Vec<(i8, Weekday)>,
    pub by_month_day: Vec<i8>,
    pub by_month: Vec<i8>,
    pub by_set_pos: Vec<i16>,
    pub week_start: Weekday,
}

pub const DAY_NAMES: [(&str, Weekday); 7] = [
    ("MO", Weekday::Monday),
    ("TU", Weekday::Tuesday),
    ("WE", Weekday::Wednesday),
    ("TH", Weekday::Thursday),
    ("FR", Weekday::Friday),
    ("SA", Weekday::Saturday),
    ("SU", Weekday::Sunday),
];

fn weekday(code: &str) -> Option<Weekday> {
    DAY_NAMES
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(code))
        .map(|(_, d)| *d)
}

fn numbers<T: std::str::FromStr>(value: &str) -> Vec<T> {
    value
        .split(',')
        .take(400)
        .filter_map(|n| n.trim_start_matches('+').parse().ok())
        .collect()
}

impl Rule {
    pub fn parse(value: &str) -> Rule {
        let mut rule = Rule {
            freq: None,
            interval: 1,
            count: None,
            until: None,
            by_day: Vec::new(),
            by_month_day: Vec::new(),
            by_month: Vec::new(),
            by_set_pos: Vec::new(),
            week_start: Weekday::Monday,
        };
        let mut unsupported = false;
        for part in value.split(';') {
            let Some((key, value)) = part.split_once('=') else {
                continue;
            };
            match key.trim().to_ascii_uppercase().as_str() {
                "FREQ" => {
                    rule.freq = match value.to_ascii_uppercase().as_str() {
                        "DAILY" => Some(Freq::Daily),
                        "WEEKLY" => Some(Freq::Weekly),
                        "MONTHLY" => Some(Freq::Monthly),
                        "YEARLY" => Some(Freq::Yearly),
                        _ => None,
                    }
                }
                "INTERVAL" => rule.interval = value.parse().unwrap_or(1).clamp(1, 1000),
                "COUNT" => rule.count = value.parse().ok(),
                "UNTIL" => rule.until = Some(value.to_owned()),
                "BYDAY" => {
                    rule.by_day = value
                        .split(',')
                        .take(400)
                        .filter_map(|d| {
                            let at = d.len().checked_sub(2)?;
                            let (n, day) = d.split_at_checked(at)?;
                            let n = n.trim_start_matches('+');
                            let n = if n.is_empty() { 0 } else { n.parse().ok()? };
                            Some((n, weekday(day)?))
                        })
                        .collect()
                }
                "BYMONTHDAY" => rule.by_month_day = numbers(value),
                "BYMONTH" => rule.by_month = numbers(value),
                "BYSETPOS" => rule.by_set_pos = numbers(value),
                "WKST" => rule.week_start = weekday(value).unwrap_or(Weekday::Monday),
                "BYSECOND" | "BYMINUTE" | "BYHOUR" | "BYYEARDAY" | "BYWEEKNO" => unsupported = true,
                _ => {}
            }
        }
        if unsupported {
            rule.freq = None;
        }
        rule
    }

    /// The starts within `from..=to`, in order. `start` is always the first of the series.
    /// `until` is the rule's end in the same local time as `start`.
    pub fn expand(
        &self,
        start: DateTime,
        until: Option<DateTime>,
        from: DateTime,
        to: DateTime,
        max: usize,
    ) -> Vec<DateTime> {
        let mut out = Vec::new();
        if start >= from && start <= to {
            out.push(start);
        }
        let Some(freq) = self.freq else { return out };
        let to = until.map_or(to, |u| u.min(to));
        let count = self.count.map(|c| c as usize);
        let mut seen = 1usize;
        let mut looked = 0usize;
        // Without a count the past can be jumped over.
        let first = if count.is_none() && from > start {
            let days = i64::from(start.date().until(from.date()).map_or(0, |s| s.get_days()));
            let length = match freq {
                Freq::Daily => 1,
                Freq::Weekly => 7,
                Freq::Monthly => 31,
                Freq::Yearly => 366,
            };
            (days / (length * i64::from(self.interval)) - 1).max(0)
        } else {
            0
        };
        for n in first..first + MAX_PERIODS {
            if count.is_some_and(|c| seen >= c) || out.len() >= max || looked > MAX_CANDIDATES {
                break;
            }
            let Some((begins, mut days)) = self.period(freq, start.date(), n) else {
                break;
            };
            if begins.to_datetime(jiff::civil::Time::midnight()) > to {
                break;
            }
            looked += days.len() + 1;
            days.sort_unstable();
            days.dedup();
            if !self.by_set_pos.is_empty() {
                let len = days.len() as i32;
                let mut chosen: Vec<Date> = self
                    .by_set_pos
                    .iter()
                    .filter_map(|&p| {
                        let p = i32::from(p);
                        let i = if p > 0 { p - 1 } else { len + p };
                        (p != 0 && i >= 0).then(|| days.get(i as usize).copied())?
                    })
                    .collect();
                chosen.sort_unstable();
                chosen.dedup();
                days = chosen;
            }
            for day in days {
                let at = day.to_datetime(start.time());
                if at <= start {
                    continue;
                }
                if at > to || count.is_some_and(|c| seen >= c) || out.len() >= max {
                    return out;
                }
                seen += 1;
                if at >= from {
                    out.push(at);
                }
            }
        }
        out
    }

    /// The first day of the `n`th period after the start's, and the days chosen in it.
    fn period(&self, freq: Freq, start: Date, n: i64) -> Option<(Date, Vec<Date>)> {
        let step = n.checked_mul(i64::from(self.interval))?;
        let month_ok = |d: &Date| self.by_month.is_empty() || self.by_month.contains(&d.month());
        let (begins, days) = match freq {
            Freq::Daily => {
                let day = start
                    .checked_add(jiff::Span::new().try_days(step).ok()?)
                    .ok()?;
                let ok = month_ok(&day)
                    && (self.by_month_day.is_empty() || self.month_day_ok(day))
                    && (self.by_day.is_empty()
                        || self.by_day.iter().any(|(_, w)| *w == day.weekday()));
                (day, if ok { vec![day] } else { Vec::new() })
            }
            Freq::Weekly => {
                let back = start.weekday().since(self.week_start);
                let monday = start
                    .checked_sub(i64::from(back).days())
                    .ok()?
                    .checked_add(jiff::Span::new().try_weeks(step).ok()?)
                    .ok()?;
                let mut days = Vec::new();
                for i in 0..7i64 {
                    let day = monday.checked_add(i.days()).ok()?;
                    let wanted = if self.by_day.is_empty() {
                        day.weekday() == start.weekday()
                    } else {
                        self.by_day.iter().any(|(_, w)| *w == day.weekday())
                    };
                    if wanted && month_ok(&day) {
                        days.push(day);
                    }
                }
                (monday, days)
            }
            Freq::Monthly => {
                let month = start
                    .first_of_month()
                    .checked_add(jiff::Span::new().try_months(step).ok()?)
                    .ok()?;
                let days = if month_ok(&month) {
                    self.in_month(month, start.day())
                } else {
                    Vec::new()
                };
                (month, days)
            }
            Freq::Yearly => {
                let year = i64::from(start.year()).checked_add(step)?;
                let year = i16::try_from(year).ok().filter(|y| *y <= MAX_YEAR)?;
                let january = Date::new(year, 1, 1).ok()?;
                let days = if !self.by_day.is_empty()
                    && self.by_month.is_empty()
                    && self.by_month_day.is_empty()
                {
                    // The nth weekday of the year.
                    weekdays_of(january, january.days_in_year(), &self.by_day)
                } else {
                    let months: Vec<i8> = if !self.by_month.is_empty() {
                        self.by_month.clone()
                    } else if self.by_month_day.is_empty() {
                        vec![start.month()]
                    } else {
                        (1..=12).collect()
                    };
                    months
                        .iter()
                        .take(12)
                        .filter_map(|&m| Date::new(year, m, 1).ok())
                        .flat_map(|m| self.in_month(m, start.day()))
                        .collect()
                };
                (january, days)
            }
        };
        (begins.year() <= MAX_YEAR).then_some((begins, days))
    }

    fn month_day_ok(&self, day: Date) -> bool {
        let length = day.days_in_month();
        self.by_month_day.iter().any(|&d| {
            if d > 0 {
                day.day() == d
            } else {
                i16::from(day.day()) == i16::from(length) + 1 + i16::from(d)
            }
        })
    }

    fn in_month(&self, first: Date, start_day: i8) -> Vec<Date> {
        let length = first.days_in_month();
        let day = |d: i8| Date::new(first.year(), first.month(), d).ok();
        if !self.by_month_day.is_empty() {
            (1..=length)
                .filter_map(day)
                .filter(|&d| {
                    self.month_day_ok(d)
                        && (self.by_day.is_empty()
                            || self.by_day.iter().any(|(_, w)| *w == d.weekday()))
                })
                .collect()
        } else if !self.by_day.is_empty() {
            weekdays_of(first, i16::from(length), &self.by_day)
        } else {
            day(start_day).into_iter().collect()
        }
    }
}

/// The days among `length` days from `first` that `wanted` names: every such weekday, or
/// with a number the nth from the start or, negative, from the end.
fn weekdays_of(first: Date, length: i16, wanted: &[(i8, Weekday)]) -> Vec<Date> {
    let days: Vec<Date> = (0..i64::from(length))
        .filter_map(|i| first.checked_add(i.days()).ok())
        .collect();
    let mut out = Vec::new();
    for &(n, weekday) in wanted.iter().take(60) {
        let matching = days.iter().filter(|d| d.weekday() == weekday).copied();
        match n {
            0 => out.extend(matching),
            n if n > 0 => out.extend(matching.skip(n as usize - 1).take(1)),
            n => out.extend(
                matching
                    .rev()
                    .skip(usize::from(n.unsigned_abs()) - 1)
                    .take(1),
            ),
        }
    }
    out
}
