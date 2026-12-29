//! The calendars' own database, beside the mail's: what was last seen on the server and
//! what waits to be sent.

use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};

use super::event::Series;
use super::ical::{self, Component};
use super::zone;
use crate::api::{AccountId, Error, Result};
use crate::store::create_private_file;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS account(
  id INTEGER PRIMARY KEY, mail TEXT NOT NULL DEFAULT '', enabled INTEGER, url TEXT, home TEXT,
  addresses TEXT NOT NULL DEFAULT '', state INTEGER NOT NULL DEFAULT 0,
  state_at INTEGER NOT NULL DEFAULT 0, state_text TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS calendar(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  account INTEGER NOT NULL REFERENCES account ON DELETE CASCADE,
  href TEXT NOT NULL, name TEXT NOT NULL, colour INTEGER, writable INTEGER NOT NULL,
  shown INTEGER NOT NULL DEFAULT 1, tag TEXT NOT NULL DEFAULT '',
  listed INTEGER NOT NULL DEFAULT 0, UNIQUE(account, href));
CREATE TABLE IF NOT EXISTS resource(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  calendar INTEGER NOT NULL REFERENCES calendar ON DELETE CASCADE,
  href TEXT NOT NULL, uid TEXT NOT NULL, etag TEXT NOT NULL DEFAULT '',
  ics TEXT NOT NULL DEFAULT '', mine TEXT, pending INTEGER NOT NULL DEFAULT 0,
  attempted INTEGER NOT NULL DEFAULT 0, rev INTEGER NOT NULL DEFAULT 0,
  occurrence INTEGER NOT NULL DEFAULT 0,
  first INTEGER NOT NULL DEFAULT 0, last INTEGER NOT NULL DEFAULT 0,
  UNIQUE(calendar, href));
CREATE TABLE IF NOT EXISTS conflict(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  account INTEGER NOT NULL REFERENCES account ON DELETE CASCADE,
  calendar INTEGER NOT NULL, resource INTEGER NOT NULL, title TEXT NOT NULL,
  text TEXT NOT NULL, mine TEXT, occurrence INTEGER NOT NULL);
";

pub const CLEAN: i64 = 0;
pub const CREATE: i64 = 1;
pub const UPDATE: i64 = 2;
pub const DELETE: i64 = 3;

#[derive(Clone, Debug)]
pub struct Resource {
    pub id: i64,
    pub calendar: i64,
    pub href: String,
    pub etag: String,
    /// As the server last had it; empty if it never did.
    pub ics: String,
    /// With the changes not yet sent.
    pub mine: Option<String>,
    pub pending: i64,
    pub attempted: bool,
    pub rev: i64,
    pub occurrence: i64,
}

impl Resource {
    /// What the user sees.
    pub fn text(&self) -> &str {
        self.mine.as_deref().unwrap_or(&self.ics)
    }
}

pub const RESOURCE: &str = "SELECT r.id, r.calendar, r.href, r.etag, r.ics, r.mine, r.pending, \
                            r.attempted, r.rev, r.occurrence FROM resource r";

pub fn resource(r: &Row<'_>) -> rusqlite::Result<Resource> {
    Ok(Resource {
        id: r.get(0)?,
        calendar: r.get(1)?,
        href: r.get(2)?,
        etag: r.get(3)?,
        ics: r.get(4)?,
        mine: r.get(5)?,
        pending: r.get(6)?,
        attempted: r.get(7)?,
        rev: r.get(8)?,
        occurrence: r.get(9)?,
    })
}

pub fn resources(
    c: &Connection,
    condition: &str,
    values: impl rusqlite::Params,
) -> Result<Vec<Resource>> {
    Ok(c.prepare(&format!("{RESOURCE} WHERE {condition}"))?
        .query_map(values, resource)?
        .collect::<std::result::Result<_, _>>()?)
}

pub fn get(c: &Connection, id: i64) -> Result<Option<Resource>> {
    Ok(
        c.query_row(&format!("{RESOURCE} WHERE r.id=?1"), [id], resource)
            .optional()?,
    )
}

/// The first and last instant it can concern, to leave the rest unread.
fn bounds(calendar: &Component) -> (i64, i64) {
    let viewer = zone::viewer("UTC");
    let Some(series) = Series::of(calendar) else {
        return (0, 0);
    };
    let endless = series.master.is_some_and(|m| m.prop("RRULE").is_some());
    let all = series.instances(i64::MIN / 4, i64::MAX / 4, &viewer);
    let first = all.iter().map(|i| i.start).min();
    let last = all.iter().map(|i| i.end).max();
    match (first, last) {
        (Some(first), _) if endless => (first, i64::MAX),
        (Some(first), Some(last)) => (first, last),
        _ => (0, 0),
    }
}

/// The title, for messages about an event.
pub fn title(text: &str) -> String {
    let title = ical::parse(text)
        .and_then(|c| Series::of(&c).map(|s| s.any().text("SUMMARY")))
        .unwrap_or_default();
    if title.is_empty() {
        "(no title)".into()
    } else {
        title
    }
}

pub fn uid(calendar: &Component) -> String {
    Series::of(calendar).map_or_else(String::new, |s| s.any().text("UID"))
}

/// Recomputes what follows from the text.
pub fn index(c: &Connection, id: i64) -> Result<()> {
    let Some(resource) = get(c, id)? else {
        return Ok(());
    };
    let parsed = ical::parse(resource.text()).unwrap_or_default();
    let (first, last) = bounds(&parsed);
    c.execute(
        "UPDATE resource SET uid=?2, first=?3, last=?4 WHERE id=?1",
        params![id, uid(&parsed), first, last],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn add_conflict(
    c: &Connection,
    account: AccountId,
    calendar: i64,
    resource: i64,
    mine: Option<&str>,
    occurrence: i64,
    title: &str,
    text: &str,
) -> Result<()> {
    c.execute(
        "INSERT INTO conflict(account, calendar, resource, title, text, mine, occurrence)
         VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![account, calendar, resource, title, text, mine, occurrence],
    )?;
    Ok(())
}

/// Keeps changes that cannot be sent any more, before their calendar goes.
pub fn salvage(c: &Connection, calendar: i64, why: &str) -> Result<()> {
    let account: AccountId = c.query_row(
        "SELECT account FROM calendar WHERE id=?1",
        [calendar],
        |r| r.get(0),
    )?;
    for r in resources(c, "r.calendar=?1 AND r.pending IN (1,2)", [calendar])? {
        let text = format!("\u{201c}{}\u{201d} was not saved: {why}.", title(r.text()));
        add_conflict(
            c,
            account,
            calendar,
            0,
            r.mine.as_deref(),
            r.occurrence,
            &title(r.text()),
            &text,
        )?;
    }
    Ok(())
}

pub struct Db(Mutex<Connection>);

impl Db {
    pub fn open(dir: &Path) -> Result<Self> {
        let path = dir.join("calendar.db");
        if !path.exists() {
            // Private from the start.
            create_private_file(&path)?;
        }
        let connection = Connection::open(&path)?;
        connection.busy_timeout(Duration::from_secs(30))?;
        connection.pragma_update(None, "foreign_keys", true)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        let version: i64 = connection.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 1 {
            return Err(Error::Storage(
                "the calendar was saved by a newer version of beMAIL".into(),
            ));
        }
        connection.execute_batch(SCHEMA)?;
        connection.pragma_update(None, "user_version", 1)?;
        Ok(Self(Mutex::new(connection)))
    }

    /// Runs `work` in one transaction.
    pub fn write<T>(&self, work: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let mut connection = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value = work(&tx)?;
        tx.commit()?;
        Ok(value)
    }

    pub fn read<T>(&self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        work(&self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}
