//! The calendar's public types. The methods are on [`crate::Engine`].
//!
//! Instants are seconds since the Unix epoch (UTC). Days of all-day events are plain
//! calendar dates and never shift with a time zone. A `zone` is an IANA name such as
//! `Africa/Nairobi`; an unknown one counts as UTC.

use crate::api::{AccountId, Timestamp};

pub type CalendarId = i64;
/// One event, or one repeating series.
pub type EventId = i64;
pub type ConflictId = i64;

/// A calendar date: `month` 1 to 12, `day` 1 to 31.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarInfo {
    pub id: CalendarId,
    pub account: AccountId,
    pub name: String,
    /// 0xRRGGBB.
    pub colour: u32,
    pub writable: bool,
    pub shown: bool,
    /// Where new events go unless another is chosen. At most one.
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarState {
    /// Turned off, or a POP3 account without a calendar address.
    Off,
    /// Not looked for yet.
    New,
    /// The server has no calendar. Not an error.
    NotFound,
    UpToDate {
        at: Timestamp,
    },
    /// What was last seen is shown; changes wait.
    Offline {
        since: Timestamp,
    },
    /// The calendar did not accept the account's password.
    NeedsPassword,
    Failed {
        text: String,
    },
}

/// One row of an agenda or a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    pub event: EventId,
    /// Which occurrence of a series this is. Opaque: hand it back as it is.
    pub occurrence: i64,
    pub calendar: CalendarId,
    /// For an all-day event: midnight at the start of `first_day` in the zone asked for.
    pub start: Timestamp,
    /// Exclusive. For an all-day event: midnight after `last_day`.
    pub end: Timestamp,
    /// The day `start` falls on, in the zone asked for.
    pub first_day: CalendarDate,
    /// The last day it touches (inclusive).
    pub last_day: CalendarDate,
    pub all_day: bool,
    pub title: String,
    pub location: String,
    pub repeating: bool,
    pub cancelled: bool,
    pub tentative: bool,
    /// Changed here and not yet on the server.
    pub pending: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepeatKind {
    #[default]
    Never,
    Daily,
    Weekly,
    Monthly,
    Yearly,
    /// A rule the editor cannot express. Saving it unchanged keeps the rule.
    Custom,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repeat {
    pub kind: RepeatKind,
    /// Every how many days, weeks, months or years; 0 counts as 1.
    pub interval: u32,
    /// Weekly only: 1 = Monday to 7 = Sunday. Empty means the day it starts on.
    pub weekdays: Vec<u32>,
    /// The last day it may occur on.
    pub until: Option<CalendarDate>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventTime {
    Timed {
        start: Timestamp,
        end: Timestamp,
        /// The zone the event is kept in: it matters for repeats across clock changes.
        zone: String,
    },
    /// Both days inclusive.
    AllDay {
        first: CalendarDate,
        last: CalendarDate,
    },
}

/// What the editor saves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventDraft {
    /// `None` for a new event.
    pub event: Option<EventId>,
    /// The [`Occurrence::occurrence`] being edited; 0 for a new event.
    pub occurrence: i64,
    pub calendar: CalendarId,
    pub title: String,
    pub location: String,
    pub notes: String,
    pub time: EventTime,
    pub repeat: Repeat,
    /// Minutes before the start.
    pub reminders: Vec<u32>,
}

/// How much of a repeating event a change applies to. Ignored for a single event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditScope {
    This,
    All,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub name: String,
    pub email: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    NeedsAction,
    Accepted,
    Declined,
    Tentative,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attendee {
    pub person: Person,
    pub answer: Answer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventDetail {
    pub row: Occurrence,
    /// The current values, ready for the editor.
    pub draft: EventDraft,
    pub organiser: Option<Person>,
    pub attendees: Vec<Attendee>,
    /// The repeat rule in words, such as "Every week on Monday"; empty if it does not.
    pub repeat_text: String,
    /// `false` for read-only calendars and for invitations from somebody else.
    pub editable: bool,
    pub deletable: bool,
    /// Why it cannot be edited; empty if it can.
    pub read_only_reason: String,
    /// Organised by somebody else. Deleting one (the whole series only) takes it off this
    /// calendar, and a Zimbra server then tells the organiser you declined.
    pub invitation: bool,
    /// Saving or deleting makes the server send mail to other people: ask first.
    pub notifies_others: bool,
    /// For an invitation: other meetings not over yet with the same name and organiser.
    /// Some systems send every repeat, or each part of a series, as an event of its own.
    pub related: Vec<EventId>,
}

/// Something for the app to ring.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reminder {
    pub at: Timestamp,
    pub event: EventId,
    pub occurrence: i64,
    pub calendar: CalendarId,
    pub title: String,
    pub location: String,
    pub start: Timestamp,
    pub all_day: bool,
}

/// A change made here that the server did not take because the event had changed there.
/// The server's version is now shown; the user's is kept here until dismissed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarConflict {
    pub id: ConflictId,
    pub account: AccountId,
    /// `None` if the event is gone from the server.
    pub event: Option<EventId>,
    pub title: String,
    /// In plain words.
    pub text: String,
    /// What the user had; `None` if it was a deletion. Saving it again (with `event`
    /// as given, `None` creating it anew) applies it over the server's version.
    pub mine: Option<EventDraft>,
}
