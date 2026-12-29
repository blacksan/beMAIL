//! The calendar: CalDAV, with its own local copy in `calendar.db`.

pub mod api;

use std::time::Duration;

use crate::api::{AccountId, Error, Result, Timestamp};
use crate::engine::Engine;
pub use api::*;

fn todo<T>() -> Result<T> {
    Err(Error::Unsupported("The calendar"))
}

impl Engine {
    /// Every calendar of every account that has one.
    pub fn calendars(&self) -> Result<Vec<CalendarInfo>> {
        Ok(Vec::new())
    }

    pub fn set_calendar_shown(&self, _calendar: CalendarId, _shown: bool) -> Result<()> {
        todo()
    }

    pub fn set_default_calendar(&self, _calendar: CalendarId) -> Result<()> {
        todo()
    }

    pub fn calendar_state(&self, _account: AccountId) -> Result<CalendarState> {
        Ok(CalendarState::New)
    }

    /// The address given by hand, if any.
    pub fn calendar_url(&self, _account: AccountId) -> Result<Option<String>> {
        Ok(None)
    }

    /// *Network.* Syncs every calendar, waiting up to `limit`; also looks again for
    /// calendars not found before. `false` if time ran out.
    pub fn refresh_calendars(&self, _limit: Duration) -> Result<bool> {
        Ok(true)
    }

    pub fn set_calendar_enabled(&self, _account: AccountId, _enabled: bool) -> Result<()> {
        todo()
    }

    /// An `https` address to use instead of looking for one; `None` to look again.
    pub fn set_calendar_url(&self, _account: AccountId, _url: Option<String>) -> Result<()> {
        todo()
    }

    /// Occurrences in shown calendars that touch `from..to`, by start.
    pub fn occurrences(
        &self,
        _from: Timestamp,
        _to: Timestamp,
        _zone: &str,
    ) -> Result<Vec<Occurrence>> {
        Ok(Vec::new())
    }

    pub fn event_detail(
        &self,
        _event: EventId,
        _occurrence: i64,
        _zone: &str,
    ) -> Result<EventDetail> {
        todo()
    }

    /// Saves at once here and sends in the background. Returns the event.
    pub fn save_event(&self, _draft: EventDraft, _scope: EditScope) -> Result<EventId> {
        todo()
    }

    pub fn delete_event(&self, _event: EventId, _occurrence: i64, _scope: EditScope) -> Result<()> {
        todo()
    }

    /// Reminders of shown calendars that are due in `from..to`, by time. `zone` places
    /// all-day events.
    pub fn reminders(
        &self,
        _from: Timestamp,
        _to: Timestamp,
        _zone: &str,
    ) -> Result<Vec<Reminder>> {
        Ok(Vec::new())
    }

    pub fn calendar_conflicts(&self) -> Result<Vec<CalendarConflict>> {
        Ok(Vec::new())
    }

    pub fn dismiss_calendar_conflict(&self, _conflict: ConflictId) -> Result<()> {
        todo()
    }
}
