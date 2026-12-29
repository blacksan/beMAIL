//! The calendar: CalDAV, with its own local copy in `calendar.db`. It works on its own
//! thread, so mail never waits for it.

pub mod api;
mod dav;
mod edit;
mod event;
mod http;
mod ical;
mod rrule;
mod store;
mod sync;
#[cfg(test)]
mod tests;
mod zone;

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rusqlite::{Connection, params};

use self::event::{Instance, Series};
use self::ical::Component;
use self::store::{CREATE, DELETE, Db, Resource, UPDATE};
use crate::api::Error;
use crate::api::{AccountId, Event, Result, Timestamp};
use crate::engine::{Engine, IDLE_FOREVER, Inner, Signal};
use crate::store::{now, random_hex};
pub use api::*;

const DAY: i64 = 86_400;
const MAX_OCCURRENCES: usize = 20_000;
/// Where a server names no colour.
const COLOURS: [u32; 8] = [
    0x3f6fd9, 0x2e8b57, 0xc2571a, 0x8e44ad, 0xc0392b, 0x00838f, 0x8d6e00, 0x546e7a,
];

pub(crate) struct Calendar {
    db: Db,
    pub signal: Signal,
    /// The user asked for a fresh look.
    asked: AtomicBool,
    /// Stops the account being synced now.
    current: Mutex<Option<(AccountId, Arc<AtomicBool>)>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Calendar {
    pub fn open(dir: &Path, accounts: &[AccountId]) -> Result<Self> {
        let db = Db::open(dir)?;
        // Left behind if the app died while removing an account.
        db.write(|c| {
            let known: Vec<AccountId> = c
                .prepare("SELECT id FROM account")?
                .query_map([], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            for id in known.iter().filter(|id| !accounts.contains(id)) {
                c.execute("DELETE FROM account WHERE id=?1", [id])?;
            }
            Ok(())
        })?;
        Ok(Self {
            db,
            signal: Signal::default(),
            asked: AtomicBool::new(false),
            current: Mutex::default(),
        })
    }

    pub fn cancel(&self, account: Option<AccountId>) {
        if let Some((id, cancel)) = lock(&self.current).as_ref()
            && account.is_none_or(|a| a == *id)
        {
            cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn remove_account(&self, id: AccountId) -> Result<()> {
        self.cancel(Some(id));
        self.db.write(|c| {
            c.execute("DELETE FROM account WHERE id=?1", [id])?;
            Ok(())
        })
    }

    /// After the account's settings or password changed.
    pub fn account_changed(&self, id: AccountId) -> Result<()> {
        self.cancel(Some(id));
        self.db.write(|c| {
            c.execute(
                "UPDATE account SET state=0 WHERE id=?1 AND state IN (2,5,6)",
                [id],
            )?;
            Ok(())
        })?;
        self.signal.ask();
        Ok(())
    }

    /// Whether anything waits to be sent.
    fn waiting(&self, id: AccountId) -> bool {
        self.db
            .read(|c| {
                Ok(c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM resource r JOIN calendar c ON c.id=r.calendar
                       WHERE c.account=?1 AND r.pending != 0)",
                    [id],
                    |r| r.get(0),
                )?)
            })
            .unwrap_or(false)
    }
}

fn sync_account(inner: &Inner, id: AccountId, asked: bool) -> Result<()> {
    let calendar = &inner.calendar;
    let cancel = Arc::new(AtomicBool::new(false));
    *lock(&calendar.current) = Some((id, cancel.clone()));
    if inner.stop.load(Ordering::SeqCst) {
        return Ok(());
    }
    let settings = inner.store.account_settings(id)?;
    let account = sync::ensure_account(&calendar.db, id, &settings, || {
        inner.store.account_settings(id).is_ok()
    })?;
    let mut run = sync::Run {
        db: &calendar.db,
        network: &inner.network,
        cancel,
        id,
        settings: &settings,
        asked,
        changed: false,
    };
    let result = run.run(account, inner.secret(id));
    if run.changed {
        inner.emit(Event::CalendarChanged);
    }
    result
}

/// The calendar's thread.
pub(crate) fn run(inner: &Inner) {
    let calendar = &inner.calendar;
    let mut next = Instant::now();
    while !inner.stop.load(Ordering::SeqCst) {
        calendar.signal.wake.store(false, Ordering::SeqCst);
        let (number, all) = calendar.signal.begin();
        let all = all || Instant::now() >= next;
        // Only a full round looks again, so a round for edits must not use this up.
        let asked = all && calendar.asked.swap(false, Ordering::SeqCst);
        let accounts = inner.store.all_settings().unwrap_or_default();
        for (id, _) in &accounts {
            if (all || calendar.waiting(*id)) && sync_account(inner, *id, asked).is_err() {
                log::warn!("a calendar could not be synced");
            }
        }
        *lock(&calendar.current) = None;
        calendar.signal.serve(number);
        if all {
            let shortest = accounts.iter().map(|(_, s)| inner.interval(s)).min();
            next = Instant::now() + shortest.unwrap_or(IDLE_FOREVER);
        }
        let limit = if inner.watching() {
            next.saturating_duration_since(Instant::now())
        } else {
            IDLE_FOREVER
        };
        calendar.signal.wait(limit);
    }
}

struct Place {
    account: AccountId,
    writable: bool,
    href: String,
}

fn place(c: &Connection, calendar: CalendarId) -> Result<Place> {
    Ok(c.query_row(
        "SELECT account, writable, href FROM calendar WHERE id=?1",
        [calendar],
        |r| {
            Ok(Place {
                account: r.get(0)?,
                writable: r.get(1)?,
                href: r.get(2)?,
            })
        },
    )?)
}

/// Lower-case addresses that are the user.
fn mine(c: &Connection, account: AccountId, own: &[&str]) -> Result<HashSet<String>> {
    let stored: String = c.query_row(
        "SELECT addresses FROM account WHERE id=?1",
        [account],
        |r| r.get(0),
    )?;
    Ok(stored
        .lines()
        .chain(own.iter().copied())
        .map(str::to_lowercase)
        .collect())
}

/// Calendars of accounts that are not turned off.
const SHOWN: &str = "SELECT c.id FROM calendar c JOIN account a ON a.id=c.account
                     WHERE c.shown=1 AND ifnull(a.enabled, 1)=1";

fn row(series: &Series<'_>, i: &Instance<'_>, resource: &Resource) -> Occurrence {
    Occurrence {
        event: resource.id,
        occurrence: i.key,
        calendar: resource.calendar,
        start: i.start,
        end: i.end,
        first_day: zone::public_date(i.first),
        last_day: zone::public_date(i.last),
        all_day: i.all_day,
        title: i.component.text("SUMMARY"),
        location: i.component.text("LOCATION"),
        repeating: series.repeating(),
        cancelled: event::cancelled(i.component),
        tentative: event::tentative(i.component),
        pending: resource.pending != 0,
    }
}

fn parsed(resource: &Resource) -> Result<Component> {
    ical::parse(resource.text()).ok_or(Error::NotFound)
}

fn invalid(field: &'static str, reason: &str) -> Error {
    Error::Invalid {
        field,
        reason: reason.into(),
    }
}

fn writable_place(c: &Connection, calendar: CalendarId) -> Result<Place> {
    let place = place(c, calendar)?;
    if !place.writable {
        return Err(invalid("calendar", "it can only be read"));
    }
    Ok(place)
}

fn visible(c: &Connection, event: EventId) -> Result<Resource> {
    store::get(c, event)?
        .filter(|r| r.pending != DELETE)
        .ok_or(Error::NotFound)
}

/// Who organises a series and what it is called, to tell its scattered parts by.
fn called(series: &Series<'_>) -> Option<(String, String)> {
    let event = series.any();
    let organiser = event::email_of(&event.prop("ORGANIZER")?.value).to_lowercase();
    let title = event.text("SUMMARY").trim().to_lowercase();
    (!organiser.is_empty() && !title.is_empty()).then_some((organiser, title))
}

fn related(c: &Connection, event: &Resource, series: &Series<'_>) -> Result<Vec<EventId>> {
    let Some(name) = called(series) else {
        return Ok(Vec::new());
    };
    let others = store::resources(
        c,
        "r.calendar=?1 AND r.id!=?2 AND r.pending!=3 AND r.last>=?3
         AND instr(ifnull(r.mine, r.ics), 'ORGANIZER') > 0 ORDER BY r.first",
        params![event.calendar, event.id, now()],
    )?;
    Ok(others
        .iter()
        .filter(|r| {
            ical::parse(r.text())
                .and_then(|tree| Series::of(&tree).and_then(|s| called(&s)))
                .is_some_and(|n| n == name)
        })
        .map(|r| r.id)
        .collect())
}

impl Engine {
    fn calendar(&self) -> &Calendar {
        &self.inner.calendar
    }

    /// The account's own address and user name.
    fn own_addresses(&self, account: AccountId) -> Result<(String, String)> {
        let s = self.inner.store.account_settings(account)?;
        Ok((s.email, s.username))
    }

    fn calendar_edited(&self) {
        self.inner.emit(Event::CalendarChanged);
        self.calendar().signal.notify();
    }

    /// Every calendar of every account that has one.
    pub fn calendars(&self) -> Result<Vec<CalendarInfo>> {
        self.calendar().db.read(|c| {
            let chosen: Option<i64> = c
                .query_row(
                    "SELECT CAST(value AS INTEGER) FROM meta WHERE key='default'",
                    [],
                    |r| r.get(0),
                )
                .ok();
            let mut hrefs = Vec::new();
            let mut out: Vec<CalendarInfo> = c
                .prepare(
                    "SELECT c.id, c.account, c.name, c.colour, c.writable, c.shown, c.href
                     FROM calendar c JOIN account a ON a.id=c.account
                     WHERE ifnull(a.enabled, 1)=1 ORDER BY c.account, c.id",
                )?
                .query_map([], |r| {
                    let id: i64 = r.get(0)?;
                    hrefs.push(r.get::<_, String>(6)?);
                    Ok(CalendarInfo {
                        id,
                        account: r.get(1)?,
                        name: r.get(2)?,
                        colour: r
                            .get::<_, Option<u32>>(3)?
                            .unwrap_or(COLOURS[id.unsigned_abs() as usize % COLOURS.len()]),
                        writable: r.get(4)?,
                        shown: r.get(5)?,
                        default: false,
                    })
                })?
                .collect::<std::result::Result<_, _>>()?;
            let usual = out
                .iter()
                .position(|x| x.writable && Some(x.id) == chosen)
                .or_else(|| {
                    out.iter()
                        .zip(&hrefs)
                        .position(|(x, h)| x.writable && h.ends_with("/Calendar/"))
                })
                .or_else(|| out.iter().position(|x| x.writable));
            if let Some(at) = usual {
                out[at].default = true;
            }
            Ok(out)
        })
    }

    pub fn set_calendar_shown(&self, calendar: CalendarId, shown: bool) -> Result<()> {
        self.calendar().db.write(|c| {
            match c.execute(
                "UPDATE calendar SET shown=?2 WHERE id=?1",
                params![calendar, shown],
            )? {
                0 => Err(Error::NotFound),
                _ => Ok(()),
            }
        })?;
        self.inner.emit(Event::CalendarChanged);
        Ok(())
    }

    pub fn set_default_calendar(&self, calendar: CalendarId) -> Result<()> {
        self.calendar().db.write(|c| {
            writable_place(c, calendar)?;
            c.execute(
                "INSERT OR REPLACE INTO meta VALUES('default', ?1)",
                [calendar.to_string()],
            )?;
            Ok(())
        })?;
        self.inner.emit(Event::CalendarChanged);
        Ok(())
    }

    pub fn calendar_state(&self, account: AccountId) -> Result<CalendarState> {
        let settings = self.inner.store.account_settings(account)?;
        let row = self.calendar().db.read(|c| sync::account(c, account))?;
        let pop = settings.kind == crate::api::AccountKind::Pop3;
        Ok(match row {
            Some(a) if a.enabled == Some(false) => CalendarState::Off,
            Some(a) => a.state,
            None if pop => CalendarState::Off,
            None => CalendarState::New,
        })
    }

    /// The address given by hand, if any.
    pub fn calendar_url(&self, account: AccountId) -> Result<Option<String>> {
        let row = self.calendar().db.read(|c| sync::account(c, account))?;
        Ok(row.and_then(|a| a.url))
    }

    /// *Network.* Syncs every calendar, waiting up to `limit`; also looks again for
    /// calendars not found before. `false` if time ran out.
    pub fn refresh_calendars(&self, limit: Duration) -> Result<bool> {
        let calendar = self.calendar();
        calendar.asked.store(true, Ordering::SeqCst);
        let number = calendar.signal.ask();
        Ok(calendar.signal.wait_served(number, limit))
    }

    fn change_account(
        &self,
        account: AccountId,
        work: impl FnOnce(&Connection) -> Result<()>,
    ) -> Result<()> {
        let settings = self.inner.store.account_settings(account)?;
        let calendar = self.calendar();
        calendar.cancel(Some(account));
        sync::ensure_account(&calendar.db, account, &settings, || true)?;
        calendar.db.write(|c| {
            work(c)?;
            c.execute("UPDATE account SET state=0 WHERE id=?1", [account])?;
            Ok(())
        })?;
        // Again: a sync may have begun in between, with what was there before.
        calendar.cancel(Some(account));
        self.inner.emit(Event::CalendarChanged);
        calendar.asked.store(true, Ordering::SeqCst);
        calendar.signal.ask();
        Ok(())
    }

    /// Off keeps the local copy and anything unsent, but shows and sends nothing.
    pub fn set_calendar_enabled(&self, account: AccountId, enabled: bool) -> Result<()> {
        self.change_account(account, |c| {
            c.execute(
                "UPDATE account SET enabled=?2 WHERE id=?1",
                params![account, enabled],
            )?;
            Ok(())
        })
    }

    /// An `https` address to use instead of looking for one; `None` to look again. The
    /// account's password is sent there.
    pub fn set_calendar_url(&self, account: AccountId, url: Option<String>) -> Result<()> {
        let url = url.map(|u| u.trim().to_owned()).filter(|u| !u.is_empty());
        if url
            .as_deref()
            .is_some_and(|u| http::Url::parse(u).is_none())
        {
            return Err(invalid("url", "enter an address that starts with https://"));
        }
        self.change_account(account, |c| {
            let ids: Vec<i64> = c
                .prepare("SELECT id FROM calendar WHERE account=?1")?
                .query_map([account], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            for id in ids {
                store::salvage(c, id, "the calendar's address was changed")?;
            }
            c.execute("DELETE FROM calendar WHERE account=?1", [account])?;
            c.execute(
                "UPDATE account SET url=?2, home=NULL, addresses='',
                   enabled = CASE WHEN ?2 IS NULL THEN enabled ELSE 1 END WHERE id=?1",
                params![account, url],
            )?;
            Ok(())
        })
    }

    /// Occurrences in shown calendars that touch `from..to`, by start.
    pub fn occurrences(
        &self,
        from: Timestamp,
        to: Timestamp,
        zone: &str,
    ) -> Result<Vec<Occurrence>> {
        let viewer = zone::viewer(zone);
        let found = self.calendar().db.read(|c| {
            store::resources(
                c,
                &format!(
                    "r.pending != 3 AND r.first < ?2 AND r.last >= ?1 AND r.calendar IN ({SHOWN})"
                ),
                [from.saturating_sub(2 * DAY), to.saturating_add(2 * DAY)],
            )
        })?;
        let mut out = Vec::new();
        for resource in &found {
            let Ok(calendar) = parsed(resource) else {
                continue;
            };
            let Some(series) = Series::of(&calendar) else {
                continue;
            };
            for instance in series.instances(from, to, &viewer) {
                out.push(row(&series, &instance, resource));
            }
            if out.len() >= MAX_OCCURRENCES {
                break;
            }
        }
        out.sort_by(|a, b| {
            (a.start, !a.all_day, &a.title, a.event).cmp(&(b.start, !b.all_day, &b.title, b.event))
        });
        Ok(out)
    }

    pub fn event_detail(&self, event: EventId, occurrence: i64, zone: &str) -> Result<EventDetail> {
        let viewer = zone::viewer(zone);
        let (resource, place) = self.calendar().db.read(|c| {
            let resource = visible(c, event)?;
            let place = place(c, resource.calendar)?;
            Ok((resource, place))
        })?;
        let (email, username) = self.own_addresses(place.account)?;
        let me = self
            .calendar()
            .db
            .read(|c| mine(c, place.account, &[&email, &username]))?;
        let calendar = parsed(&resource)?;
        let series = Series::of(&calendar).ok_or(Error::NotFound)?;
        let instance = series
            .instance(occurrence, &viewer)
            .ok_or(Error::NotFound)?;
        let people = event::people(&series, instance.component, &me);
        let repeat_text = match (
            series.rule(),
            series
                .master
                .and_then(|m| event::moment(m, "DTSTART", &calendar, &viewer)),
        ) {
            (Some(rule), Some(start)) => {
                event::rule_words(&rule, start.local.date(), &start.form.zone())
            }
            _ if series.repeating() => "Repeats on chosen dates".into(),
            _ => String::new(),
        };
        let read_only_reason = if !place.writable {
            "This calendar can only be read"
        } else if people.invitation {
            "Someone else organises this event"
        } else {
            ""
        };
        Ok(EventDetail {
            row: row(&series, &instance, &resource),
            draft: edit::draft_of(&series, &instance, zone, Some(event), resource.calendar),
            organiser: people.organiser,
            attendees: people.attendees,
            repeat_text,
            editable: read_only_reason.is_empty(),
            deletable: place.writable,
            read_only_reason: read_only_reason.into(),
            invitation: people.invitation,
            related: if people.invitation {
                self.calendar()
                    .db
                    .read(|c| related(c, &resource, &series))?
            } else {
                Vec::new()
            },
            // Zimbra mails the organiser a refusal, or the guests the change.
            notifies_others: place.writable && (people.invitation || people.others),
        })
    }

    /// Whether others than the user organise it.
    fn is_invitation(&self, account: AccountId, calendar: &Component) -> Result<bool> {
        let (email, username) = self.own_addresses(account)?;
        let me = self
            .calendar()
            .db
            .read(|c| mine(c, account, &[&email, &username]))?;
        let series = Series::of(calendar).ok_or(Error::NotFound)?;
        Ok(event::people(&series, series.any(), &me).invitation)
    }

    /// Saves at once here and sends in the background. Returns the event. Only what
    /// differs from the occurrence's current values is changed. A new time zone name is
    /// only used if the times or zone differ from those given in the detail.
    pub fn save_event(&self, draft: EventDraft, scope: EditScope) -> Result<EventId> {
        edit::check(&draft)?;
        let db = &self.calendar().db;
        let viewer = match &draft.time {
            EventTime::Timed { zone, .. } => zone.clone(),
            EventTime::AllDay { .. } => "UTC".into(),
        };
        let Some(event) = draft.event else {
            let uid = random_hex();
            let text = edit::create(&draft, &uid, now())?.write();
            let id = db.write(|c| {
                let place = writable_place(c, draft.calendar)?;
                c.execute(
                    "INSERT INTO resource(calendar, href, uid, mine, pending)
                     VALUES(?1,?2,?3,?4,?5)",
                    params![
                        draft.calendar,
                        format!("{}{uid}.ics", place.href),
                        uid,
                        text,
                        CREATE
                    ],
                )?;
                let id = c.last_insert_rowid();
                store::index(c, id)?;
                Ok(id)
            })?;
            self.calendar_edited();
            return Ok(id);
        };
        let resource = db.read(|c| visible(c, event))?;
        if resource.calendar != draft.calendar {
            return Err(invalid(
                "calendar",
                "an event cannot be moved to another calendar yet",
            ));
        }
        let place = db.read(|c| writable_place(c, resource.calendar))?;
        let mut calendar = parsed(&resource)?;
        if self.is_invitation(place.account, &calendar)? {
            return Err(invalid("event", "someone else organises it"));
        }
        // The draft's times were shown in the zone the detail was read with; for an event
        // that has its own zone, that is what `draft_of` reports whatever the viewer's.
        if !edit::apply(&mut calendar, &draft, scope, &viewer, now())? {
            return Ok(event);
        }
        self.replace(&resource, &calendar, draft.occurrence)?;
        Ok(event)
    }

    /// Stores a changed event, unless it changed under our feet.
    fn replace(&self, old: &Resource, calendar: &Component, occurrence: i64) -> Result<()> {
        let text = calendar.write();
        self.calendar().db.write(|c| {
            let changed = c.execute(
                "UPDATE resource SET mine=?2, rev=rev+1, occurrence=?3,
                   pending = CASE WHEN pending=1 THEN 1 ELSE ?4 END
                 WHERE id=?1 AND rev=?5 AND etag=?6",
                params![old.id, text, occurrence, UPDATE, old.rev, old.etag],
            )?;
            if changed == 0 {
                return Err(Error::Server(
                    "the event was just updated; open it again".into(),
                ));
            }
            store::index(c, old.id)
        })?;
        self.calendar_edited();
        Ok(())
    }

    /// An invitation can only be deleted whole; a Zimbra server then declines it.
    pub fn delete_event(&self, event: EventId, occurrence: i64, scope: EditScope) -> Result<()> {
        let db = &self.calendar().db;
        let resource = db.read(|c| visible(c, event))?;
        let place = db.read(|c| writable_place(c, resource.calendar))?;
        let mut calendar = parsed(&resource)?;
        let repeating = Series::of(&calendar).ok_or(Error::NotFound)?.repeating();
        if repeating && scope == EditScope::This {
            if self.is_invitation(place.account, &calendar)? {
                return Err(invalid(
                    "event",
                    "an invitation can only be deleted as a whole",
                ));
            }
            if edit::remove_occurrence(&mut calendar, occurrence, now())? {
                return self.replace(&resource, &calendar, occurrence);
            }
        }
        db.write(|c| {
            let now = store::get(c, event)?.ok_or(Error::NotFound)?;
            if now.pending == CREATE && !now.attempted {
                // It never left this device.
                c.execute("DELETE FROM resource WHERE id=?1", [event])?;
            } else {
                c.execute(
                    "UPDATE resource SET pending=3, rev=rev+1 WHERE id=?1",
                    [event],
                )?;
            }
            Ok(())
        })?;
        self.calendar_edited();
        Ok(())
    }

    /// Deletes several events whole. One that is gone already is no error.
    pub fn delete_events(&self, events: &[EventId]) -> Result<()> {
        for &event in events {
            match self.delete_event(event, 0, EditScope::All) {
                Ok(()) | Err(Error::NotFound) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Reminders of shown calendars that are due in `from..to`, by time. `zone` places
    /// all-day events.
    pub fn reminders(&self, from: Timestamp, to: Timestamp, zone: &str) -> Result<Vec<Reminder>> {
        let viewer = zone::viewer(zone);
        let found = self.calendar().db.read(|c| {
            store::resources(
                c,
                &format!(
                    "r.pending != 3 AND r.first < ?2 AND r.last >= ?1
                     AND instr(ifnull(r.mine, r.ics), 'BEGIN:VALARM') > 0
                     AND r.calendar IN ({SHOWN})"
                ),
                [from.saturating_sub(370 * DAY), to.saturating_add(370 * DAY)],
            )
        })?;
        let mut out = Vec::new();
        for resource in &found {
            let Ok(calendar) = parsed(resource) else {
                continue;
            };
            let Some(series) = Series::of(&calendar) else {
                continue;
            };
            out.extend(
                series
                    .alarms(from, to, &viewer)
                    .into_iter()
                    .map(|(at, i)| Reminder {
                        at,
                        event: resource.id,
                        occurrence: i.key,
                        calendar: resource.calendar,
                        title: i.component.text("SUMMARY"),
                        location: i.component.text("LOCATION"),
                        start: i.start,
                        all_day: i.all_day,
                    }),
            );
            if out.len() >= MAX_OCCURRENCES {
                break;
            }
        }
        out.sort_by_key(|r| (r.at, r.event));
        Ok(out)
    }

    pub fn calendar_conflicts(&self) -> Result<Vec<CalendarConflict>> {
        self.calendar().db.read(|c| {
            type Row = (i64, i64, i64, i64, String, String, Option<String>, i64);
            let rows: Vec<Row> = c
                .prepare(
                    "SELECT id, account, calendar, resource, title, text, mine, occurrence
                     FROM conflict ORDER BY id",
                )?
                .query_map([], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                })?
                .collect::<std::result::Result<_, _>>()?;
            rows.into_iter()
                .map(
                    |(id, account, calendar, resource, title, text, mine, occurrence)| {
                        let event = store::get(c, resource)?.map(|r| r.id);
                        let mine = mine.and_then(|m| {
                            let tree = ical::parse(&m)?;
                            let series = Series::of(&tree)?;
                            let viewer = zone::viewer("UTC");
                            let instance = series
                                .instance(occurrence, &viewer)
                                .or_else(|| series.instance(series_key(&series)?, &viewer))?;
                            let mut draft =
                                edit::draft_of(&series, &instance, "UTC", event, calendar);
                            if event.is_none() {
                                draft.occurrence = 0;
                            }
                            Some(draft)
                        });
                        Ok(CalendarConflict {
                            id,
                            account,
                            event,
                            title,
                            text,
                            mine,
                        })
                    },
                )
                .collect()
        })
    }

    pub fn dismiss_calendar_conflict(&self, conflict: ConflictId) -> Result<()> {
        self.calendar().db.write(|c| {
            c.execute("DELETE FROM conflict WHERE id=?1", [conflict])?;
            Ok(())
        })?;
        self.inner.emit(Event::CalendarChanged);
        Ok(())
    }
}

/// Some occurrence of a series, for one never edited by occurrence.
fn series_key(series: &Series<'_>) -> Option<i64> {
    let viewer = zone::viewer("UTC");
    series
        .instances(i64::MIN / 4, i64::MAX / 4, &viewer)
        .first()
        .map(|i| i.key)
}
