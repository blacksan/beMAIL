//! The calendar, as Android sees it. See `bemail_engine::CalendarDate` and its
//! neighbours for what the fields mean.

use std::time::Duration;

use bemail_engine::{
    Answer, Attendee, CalendarConflict, CalendarDate, CalendarInfo, CalendarState, EditScope,
    EventDetail, EventDraft, EventTime, Occurrence, Person, Reminder, Repeat, RepeatKind,
};

use crate::{MailCore, Result};

#[uniffi::remote(Record)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

#[uniffi::remote(Record)]
pub struct CalendarInfo {
    pub id: i64,
    pub account: i64,
    pub name: String,
    pub colour: u32,
    pub writable: bool,
    pub shown: bool,
    pub default: bool,
}

#[uniffi::remote(Enum)]
pub enum CalendarState {
    Off,
    New,
    NotFound,
    UpToDate { at: i64 },
    Offline { since: i64 },
    NeedsPassword,
    Failed { text: String },
}

#[uniffi::remote(Record)]
pub struct Occurrence {
    pub event: i64,
    pub occurrence: i64,
    pub calendar: i64,
    pub start: i64,
    pub end: i64,
    pub first_day: CalendarDate,
    pub last_day: CalendarDate,
    pub all_day: bool,
    pub title: String,
    pub location: String,
    pub repeating: bool,
    pub cancelled: bool,
    pub tentative: bool,
    pub pending: bool,
}

#[uniffi::remote(Enum)]
pub enum RepeatKind {
    Never,
    Daily,
    Weekly,
    Monthly,
    Yearly,
    Custom,
}

#[uniffi::remote(Record)]
pub struct Repeat {
    pub kind: RepeatKind,
    pub interval: u32,
    pub weekdays: Vec<u32>,
    pub until: Option<CalendarDate>,
}

#[uniffi::remote(Enum)]
pub enum EventTime {
    Timed {
        start: i64,
        end: i64,
        zone: String,
    },
    AllDay {
        first: CalendarDate,
        last: CalendarDate,
    },
}

#[uniffi::remote(Record)]
pub struct EventDraft {
    pub event: Option<i64>,
    pub occurrence: i64,
    pub calendar: i64,
    pub title: String,
    pub location: String,
    pub notes: String,
    pub time: EventTime,
    pub repeat: Repeat,
    pub reminders: Vec<u32>,
}

#[uniffi::remote(Enum)]
pub enum EditScope {
    This,
    All,
}

#[uniffi::remote(Record)]
pub struct Person {
    pub name: String,
    pub email: String,
}

#[uniffi::remote(Enum)]
pub enum Answer {
    NeedsAction,
    Accepted,
    Declined,
    Tentative,
    Other,
}

#[uniffi::remote(Record)]
pub struct Attendee {
    pub person: Person,
    pub answer: Answer,
}

#[uniffi::remote(Record)]
pub struct EventDetail {
    pub row: Occurrence,
    pub draft: EventDraft,
    pub organiser: Option<Person>,
    pub attendees: Vec<Attendee>,
    pub repeat_text: String,
    pub editable: bool,
    pub deletable: bool,
    pub read_only_reason: String,
    pub invitation: bool,
    pub notifies_others: bool,
    pub related: Vec<i64>,
}

#[uniffi::remote(Record)]
pub struct Reminder {
    pub at: i64,
    pub event: i64,
    pub occurrence: i64,
    pub calendar: i64,
    pub title: String,
    pub location: String,
    pub start: i64,
    pub all_day: bool,
}

#[uniffi::remote(Record)]
pub struct CalendarConflict {
    pub id: i64,
    pub account: i64,
    pub event: Option<i64>,
    pub title: String,
    pub text: String,
    pub mine: Option<EventDraft>,
}

#[uniffi::export]
impl MailCore {
    pub fn calendars(&self) -> Result<Vec<CalendarInfo>> {
        Ok(self.engine().calendars()?)
    }

    pub fn set_calendar_shown(&self, calendar: i64, shown: bool) -> Result<()> {
        Ok(self.engine().set_calendar_shown(calendar, shown)?)
    }

    pub fn set_default_calendar(&self, calendar: i64) -> Result<()> {
        Ok(self.engine().set_default_calendar(calendar)?)
    }

    pub fn calendar_state(&self, account: i64) -> Result<CalendarState> {
        Ok(self.engine().calendar_state(account)?)
    }

    pub fn calendar_url(&self, account: i64) -> Result<Option<String>> {
        Ok(self.engine().calendar_url(account)?)
    }

    /// Syncs the calendars and waits up to `timeout_ms`; `false` if time ran out.
    pub fn refresh_calendars(&self, timeout_ms: u64) -> Result<bool> {
        Ok(self
            .engine()
            .refresh_calendars(Duration::from_millis(timeout_ms))?)
    }

    pub fn set_calendar_enabled(&self, account: i64, enabled: bool) -> Result<()> {
        Ok(self.engine().set_calendar_enabled(account, enabled)?)
    }

    pub fn set_calendar_url(&self, account: i64, url: Option<String>) -> Result<()> {
        Ok(self.engine().set_calendar_url(account, url)?)
    }

    pub fn occurrences(&self, from: i64, to: i64, zone: String) -> Result<Vec<Occurrence>> {
        Ok(self.engine().occurrences(from, to, &zone)?)
    }

    pub fn event_detail(&self, event: i64, occurrence: i64, zone: String) -> Result<EventDetail> {
        Ok(self.engine().event_detail(event, occurrence, &zone)?)
    }

    pub fn save_event(&self, draft: EventDraft, scope: EditScope) -> Result<i64> {
        Ok(self.engine().save_event(draft, scope)?)
    }

    pub fn delete_event(&self, event: i64, occurrence: i64, scope: EditScope) -> Result<()> {
        Ok(self.engine().delete_event(event, occurrence, scope)?)
    }

    pub fn delete_events(&self, events: Vec<i64>) -> Result<()> {
        Ok(self.engine().delete_events(&events)?)
    }

    pub fn reminders(&self, from: i64, to: i64, zone: String) -> Result<Vec<Reminder>> {
        Ok(self.engine().reminders(from, to, &zone)?)
    }

    pub fn calendar_conflicts(&self) -> Result<Vec<CalendarConflict>> {
        Ok(self.engine().calendar_conflicts()?)
    }

    pub fn dismiss_calendar_conflict(&self, conflict: i64) -> Result<()> {
        Ok(self.engine().dismiss_calendar_conflict(conflict)?)
    }
}
