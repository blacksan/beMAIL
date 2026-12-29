//! Which calendar reminders ring, and which have rung already. The clock and the calendar
//! are handed in; `ui::reminding` runs it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use bemail_engine::{EventId, Reminder, Timestamp};
use jiff::tz::TimeZone;
use jiff::{ToSpan, Zoned};
use serde::{Deserialize, Serialize};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// How far back a reminder that was missed (the app was closed) is still looked for.
pub const MISSED: i64 = DAY;
/// How far ahead reminders are read. They are read again long before this runs out.
pub const AHEAD: i64 = 3 * HOUR;
/// How old the list may get. The system's time zone may have changed since, too.
pub const REREAD: i64 = HOUR;
/// How long after its start a timed event's reminder is still worth ringing.
const LATE: i64 = 15 * MINUTE;

/// Whether the event is so far gone that reminding of it would only confuse.
fn is_past(reminder: &Reminder, now: Timestamp) -> bool {
    if reminder.all_day {
        now >= (reminder.start + DAY).max(reminder.at + LATE)
    } else {
        now > reminder.start.max(reminder.at) + LATE
    }
}

/// One reminder: the event, its occurrence and the time it was due.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Key(EventId, i64, Timestamp);

fn key(reminder: &Reminder) -> Key {
    Key(reminder.event, reminder.occurrence, reminder.at)
}

/// What has rung, kept in a file so that nothing rings twice after a restart.
#[derive(Default)]
pub struct Rung {
    keys: BTreeSet<Key>,
    /// `None` keeps nothing, as in tests.
    path: Option<PathBuf>,
}

impl Rung {
    pub fn load(path: Option<PathBuf>) -> Self {
        let keys = path
            .as_deref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self { keys, path }
    }

    /// The reminders to ring now. They count as rung from here on.
    pub fn take_due(&mut self, all: &[Reminder], now: Timestamp) -> Vec<Reminder> {
        let due: Vec<Reminder> = all
            .iter()
            .filter(|r| r.at <= now && !is_past(r, now))
            .filter(|r| self.keys.insert(key(r)))
            .cloned()
            .collect();
        if !due.is_empty() {
            // Older ones are never looked for again.
            self.keys.retain(|k| k.2 > now - 2 * MISSED);
        }
        due
    }

    /// What to write, and where.
    pub fn to_save(&self) -> Option<(PathBuf, String)> {
        Some((
            self.path.clone()?,
            serde_json::to_string(&self.keys).unwrap_or_default(),
        ))
    }
}

pub fn save(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("part");
    std::fs::write(&partial, text)?;
    std::fs::rename(partial, path)
}

pub fn title(reminder: &Reminder) -> &str {
    match reminder.title.trim() {
        "" => "(no title)",
        title => title,
    }
}

/// When and where, such as "Tomorrow 14:00 · Room 4".
pub fn text(reminder: &Reminder, now: Timestamp, zone: &TimeZone) -> String {
    let zoned = |at: Timestamp| -> Zoned {
        jiff::Timestamp::from_second(at)
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
            .to_zoned(zone.clone())
    };
    let (start, today) = (zoned(reminder.start), zoned(now).date());
    let day = if start.date() == today {
        "Today".to_string()
    } else if start.date() == today.saturating_add(1.day()) {
        "Tomorrow".to_string()
    } else {
        start.strftime("%a %-d %b").to_string()
    };
    let when = if reminder.all_day {
        format!("{day}, all day")
    } else {
        format!("{day} {}", start.strftime("%H:%M"))
    };
    match reminder.location.trim() {
        "" => when,
        place => format!("{when} \u{b7} {place}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn reminder(event: EventId, at: i64, start: i64) -> Reminder {
        Reminder {
            at,
            event,
            occurrence: start,
            calendar: 1,
            title: "Review".into(),
            location: "Room 4".into(),
            start,
            all_day: false,
        }
    }

    #[test]
    fn due_ones_ring_once_and_old_ones_never() {
        let all = [
            reminder(1, NOW - 60, NOW + 600),
            // Missed while closed, and the event is still to come.
            reminder(2, NOW - 5 * HOUR, NOW + HOUR),
            // Began ten minutes ago: still worth it. Twenty: not.
            reminder(3, NOW - HOUR, NOW - 10 * MINUTE),
            reminder(4, NOW - HOUR, NOW - 20 * MINUTE),
            reminder(5, NOW + 60, NOW + 600),
        ];
        let mut rung = Rung::default();
        let ids = |due: Vec<Reminder>| due.iter().map(|r| r.event).collect::<Vec<_>>();
        assert_eq!(ids(rung.take_due(&all, NOW)), [1, 2, 3]);
        assert!(rung.take_due(&all, NOW + 30).is_empty());
        assert_eq!(ids(rung.take_due(&all, NOW + 60)), [5]);
        // Moved to another time, it rings again.
        let moved = [reminder(1, NOW + 100, NOW + 1000)];
        assert_eq!(ids(rung.take_due(&moved, NOW + 120)), [1]);
    }

    #[test]
    fn a_whole_day_can_be_reminded_of_until_it_is_over() {
        let day = Reminder {
            all_day: true,
            ..reminder(1, NOW - 12 * HOUR, NOW - 12 * HOUR)
        };
        assert!(!is_past(&day, NOW));
        assert!(is_past(&day, NOW + 12 * HOUR));
    }

    #[test]
    fn what_rang_is_remembered_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("bemail-rung-{}", std::process::id()));
        let path = dir.join("reminders.json");
        let all = [reminder(1, NOW - 60, NOW + 600)];
        let mut rung = Rung::load(Some(path.clone()));
        assert_eq!(rung.take_due(&all, NOW).len(), 1);
        let (to, text) = rung.to_save().expect("a file");
        save(&to, &text).expect("saved");
        let mut again = Rung::load(Some(path.clone()));
        assert!(again.take_due(&all, NOW).is_empty());
        // And not for ever.
        let later = NOW + 3 * DAY;
        assert_eq!(again.take_due(&[reminder(2, later, later)], later).len(), 1);
        assert_eq!(again.keys.len(), 1);
        std::fs::write(&path, "not json").expect("write");
        assert!(Rung::load(Some(path)).keys.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn says_when_and_where() {
        let zone = TimeZone::UTC;
        // 08:00 on 15 January 2027.
        let at = |hours: i64| Reminder {
            start: NOW + hours * HOUR,
            ..reminder(1, NOW, 0)
        };
        assert_eq!(text(&at(1), NOW, &zone), "Today 09:00 \u{b7} Room 4");
        assert_eq!(text(&at(24), NOW, &zone), "Tomorrow 08:00 \u{b7} Room 4");
        let day = Reminder {
            all_day: true,
            location: String::new(),
            ..at(72)
        };
        assert_eq!(text(&day, NOW, &zone), "Mon 18 Jan, all day");
    }
}
