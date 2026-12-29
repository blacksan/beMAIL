//! One account's turn: find the calendars, fetch what changed, send what waits.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rusqlite::{Connection, OptionalExtension, params};

use super::api::CalendarState;
use super::dav::{self, Put};
use super::event::fingerprint;
use super::http::{Http, Url};
use super::ical;
use super::store::{self, CLEAN, CREATE, DELETE, Db, Resource, UPDATE};
use super::zone;
use crate::api::{AccountId, AccountKind, AccountSettings, Error, Result, Secret};
use crate::net::{self, Network};
use crate::store::now;

const DAY: i64 = 86_400;
/// The window moves, so an unchanged calendar is still listed now and then.
const RELIST: i64 = 7 * DAY;
/// How long "no calendar here" is believed.
const LOOK_AGAIN: i64 = 7 * DAY;
const MAX_OBJECT: usize = 1024 * 1024;

/// `state` in the database.
pub fn state_code(state: &CalendarState) -> (i64, i64, String) {
    match state {
        CalendarState::New => (0, 0, String::new()),
        CalendarState::Off => (1, 0, String::new()),
        CalendarState::NotFound => (2, now(), String::new()),
        CalendarState::UpToDate { at } => (3, *at, String::new()),
        CalendarState::Offline { since } => (4, *since, String::new()),
        CalendarState::NeedsPassword => (5, 0, String::new()),
        CalendarState::Failed { text } => (6, 0, text.clone()),
    }
}

pub fn state_of(code: i64, at: i64, text: String) -> CalendarState {
    match code {
        1 => CalendarState::Off,
        2 => CalendarState::NotFound,
        3 => CalendarState::UpToDate { at },
        4 => CalendarState::Offline { since: at },
        5 => CalendarState::NeedsPassword,
        6 => CalendarState::Failed { text },
        _ => CalendarState::New,
    }
}

/// What a sync needs of the account row.
pub struct Account {
    pub enabled: Option<bool>,
    pub url: Option<String>,
    home: Option<String>,
    pub state: CalendarState,
}

pub fn account(c: &Connection, id: AccountId) -> Result<Option<Account>> {
    Ok(c.query_row(
        "SELECT enabled, url, home, state, state_at, state_text FROM account WHERE id=?1",
        [id],
        |r| {
            Ok(Account {
                enabled: r.get(0)?,
                url: r.get(1)?,
                home: r.get(2)?,
                state: state_of(r.get(3)?, r.get(4)?, r.get(5)?),
            })
        },
    )
    .optional()?)
}

/// The account's row, started afresh if it now belongs to another mailbox. `alive` is
/// asked under the lock, so a removed account does not come back.
pub fn ensure_account(
    db: &Db,
    id: AccountId,
    settings: &AccountSettings,
    alive: impl FnOnce() -> bool,
) -> Result<Account> {
    let mail = format!("{}\n{}", settings.incoming.host, settings.username);
    db.write(|c| {
        if !alive() {
            return Err(Error::NotFound);
        }
        c.execute(
            "INSERT OR IGNORE INTO account(id, mail) VALUES(?1, ?2)",
            params![id, mail],
        )?;
        let old: String =
            c.query_row("SELECT mail FROM account WHERE id=?1", [id], |r| r.get(0))?;
        if old != mail {
            if !old.is_empty() {
                c.execute("DELETE FROM calendar WHERE account=?1", [id])?;
                c.execute("DELETE FROM conflict WHERE account=?1", [id])?;
                c.execute(
                    "UPDATE account SET home=NULL, url=NULL, state=0, addresses='' WHERE id=?1",
                    [id],
                )?;
            }
            c.execute("UPDATE account SET mail=?2 WHERE id=?1", params![id, mail])?;
        }
        account(c, id)?.ok_or(Error::NotFound)
    })
}

pub struct Run<'a> {
    pub db: &'a Db,
    pub network: &'a Network,
    pub cancel: Arc<AtomicBool>,
    pub id: AccountId,
    pub settings: &'a AccountSettings,
    /// The user asked: look again for calendars, try the password again.
    pub asked: bool,
    /// Set when something the user sees has changed.
    pub changed: bool,
}

impl Run<'_> {
    pub fn set_state(&mut self, state: CalendarState) -> Result<()> {
        let id = self.id;
        let changed = self.db.write(|c| {
            let Some(old) = account(c, id)? else {
                return Ok(false);
            };
            // "Offline since" keeps its first time.
            let state = match (&old.state, state) {
                (CalendarState::Offline { since }, CalendarState::Offline { .. }) => {
                    CalendarState::Offline { since: *since }
                }
                (_, state) => state,
            };
            let (code, at, text) = state_code(&state);
            c.execute(
                "UPDATE account SET state=?2, state_at=?3, state_text=?4 WHERE id=?1",
                params![id, code, at, text],
            )?;
            Ok(old.state != state)
        })?;
        self.changed |= changed;
        Ok(())
    }

    /// Syncs, and records how it went.
    pub fn run(&mut self, account: Account, secret: Result<Option<Secret>>) -> Result<()> {
        let enabled = account
            .enabled
            .unwrap_or(self.settings.kind == AccountKind::Imap || account.url.is_some());
        if !enabled {
            return self.set_state(CalendarState::Off);
        }
        let resting = match account.state {
            CalendarState::NeedsPassword => true,
            CalendarState::NotFound => {
                let looked: i64 = self.db.read(|c| {
                    Ok(
                        c.query_row("SELECT state_at FROM account WHERE id=?1", [self.id], |r| {
                            r.get(0)
                        })?,
                    )
                })?;
                now() - looked < LOOK_AGAIN
            }
            _ => false,
        };
        if resting && !self.asked {
            return Ok(());
        }
        let manual = account.url.is_some();
        let known = account.home.is_some();
        let cancel = self.cancel.clone();
        let result = secret
            .and_then(|s| s.ok_or(Error::Auth))
            .and_then(|secret| {
                // Everything here is safe to do again.
                net::persist(&cancel, || self.sync(&account, &secret))
            });
        let state = match result {
            Ok(true) => CalendarState::UpToDate { at: now() },
            Ok(false) => CalendarState::NotFound,
            Err(_) if self.cancel.load(Ordering::SeqCst) => return Ok(()),
            Err(Error::Auth) => CalendarState::NeedsPassword,
            // Looking by ourselves, a host that serves no such thing is a quiet "no".
            Err(Error::Tls { .. }) if !manual && !known => CalendarState::NotFound,
            Err(Error::Connect { reason, .. })
                if !manual
                    && !known
                    && (reason.contains("refused") || reason.contains("not a web server")) =>
            {
                CalendarState::NotFound
            }
            Err(Error::Connect { .. }) => CalendarState::Offline { since: now() },
            Err(e) => {
                log::warn!("a calendar could not be synced");
                CalendarState::Failed {
                    text: e.to_string(),
                }
            }
        };
        self.set_state(state)
    }

    /// `false` if there is no calendar.
    fn sync(&mut self, account: &Account, secret: &Secret) -> Result<bool> {
        let manual = account.url.as_deref().and_then(Url::parse);
        let origin = match &manual {
            Some(url) => url.clone(),
            None => Url {
                host: self.settings.incoming.host.to_ascii_lowercase(),
                port: 443,
                path: "/".into(),
            },
        };
        let mut http = Http::new(
            self.network,
            self.cancel.clone(),
            &self.settings.username,
            secret,
            &origin.host,
        )?;
        let id = self.id;
        let home = match account.home.as_deref().and_then(dav::url_of) {
            Some(home) => home,
            None => {
                let found =
                    dav::discover(&mut http, &origin, &self.settings.email, manual.is_some())?;
                let Some(found) = found else {
                    return Ok(false);
                };
                let stored = dav::canonical(&found.url, &found.url.path).ok_or(Error::NotFound)?;
                self.db.write(|c| {
                    self.go_on()?;
                    c.execute(
                        "UPDATE account SET home=?2, addresses=?3 WHERE id=?1",
                        params![id, stored, found.addresses.join("\n")],
                    )?;
                    Ok(())
                })?;
                found.url
            }
        };
        let calendars = match dav::calendars(&mut http, &home) {
            Err(Error::NotFound) => {
                // Moved: look again next time.
                self.db.write(|c| {
                    c.execute("UPDATE account SET home=NULL WHERE id=?1", [id])?;
                    Ok(())
                })?;
                return Err(Error::Server(
                    "the calendar is no longer where it was".into(),
                ));
            }
            other => other?,
        };
        let tags = self.keep_calendars(&calendars)?;
        if calendars.is_empty() {
            // Look for the calendar's place again next time.
            self.db.write(|c| {
                c.execute("UPDATE account SET home=NULL WHERE id=?1", [id])?;
                Ok(())
            })?;
        }
        let mut failed = 0;
        let mut why = None;
        for (calendar, href, tag) in &tags {
            match self.pull(&mut http, *calendar, href, tag) {
                Ok(()) => {}
                // One calendar the server will not open must not stop the others.
                Err(e @ (Error::Server(_) | Error::NotFound)) => {
                    log::warn!("a calendar could not be read");
                    failed += 1;
                    why = Some(e);
                }
                Err(e) => return Err(e),
            }
        }
        if let Some(e) = why.filter(|_| failed == tags.len()) {
            return Err(e);
        }
        self.push(&mut http)?;
        Ok(!calendars.is_empty())
    }

    /// Asked under the database's lock: a run that was stopped writes no settings.
    fn go_on(&self) -> Result<()> {
        if self.cancel.load(Ordering::SeqCst) {
            Err(Error::Server("stopped".into()))
        } else {
            Ok(())
        }
    }

    /// Records the list of calendars. Returns `(id, href, tag)` of each.
    fn keep_calendars(&mut self, found: &[dav::Collection]) -> Result<Vec<(i64, String, String)>> {
        let id = self.id;
        let (out, changed) = self.db.write(|c| {
            self.go_on()?;
            let mut changed = false;
            let mut out = Vec::new();
            for f in found {
                let old: Option<(i64, String, Option<u32>, bool)> = c
                    .query_row(
                        "SELECT id, name, colour, writable FROM calendar
                         WHERE account=?1 AND href=?2",
                        params![id, f.href],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()?;
                let calendar = match old {
                    Some((calendar, name, colour, writable)) => {
                        if (name, colour, writable) != (f.name.clone(), f.colour, f.writable) {
                            changed = true;
                            c.execute(
                                "UPDATE calendar SET name=?2, colour=?3, writable=?4 WHERE id=?1",
                                params![calendar, f.name, f.colour, f.writable],
                            )?;
                        }
                        calendar
                    }
                    None => {
                        changed = true;
                        c.execute(
                            "INSERT INTO calendar(account, href, name, colour, writable)
                             VALUES(?1,?2,?3,?4,?5)",
                            params![id, f.href, f.name, f.colour, f.writable],
                        )?;
                        c.last_insert_rowid()
                    }
                };
                out.push((calendar, f.href.clone(), f.tag.clone()));
            }
            let keep: HashSet<i64> = out.iter().map(|o| o.0).collect();
            let all: Vec<i64> = c
                .prepare("SELECT id FROM calendar WHERE account=?1")?
                .query_map([id], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            for gone in all.into_iter().filter(|a| !keep.contains(a)) {
                store::salvage(c, gone, "its calendar is no longer on the server")?;
                c.execute("DELETE FROM calendar WHERE id=?1", [gone])?;
                changed = true;
            }
            Ok((out, changed))
        })?;
        self.changed |= changed;
        Ok(out)
    }

    fn pull(&mut self, http: &mut Http<'_>, calendar: i64, href: &str, tag: &str) -> Result<()> {
        let url = dav::url_of(href).ok_or(Error::NotFound)?;
        let (old_tag, listed, stale): (String, i64, bool) = self.db.read(|c| {
            Ok(c.query_row(
                "SELECT tag, listed, EXISTS(SELECT 1 FROM resource WHERE calendar=?1
                   AND (pending != 0 OR etag = '')) FROM calendar WHERE id=?1",
                [calendar],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?)
        })?;
        if !tag.is_empty() && tag == old_tag && now() - listed < RELIST && !stale {
            return Ok(());
        }
        let stamp = |at: i64| format!("{}Z", zone::write_date_time(zone::utc_civil(at)));
        let (from, to) = (now() - 365 * DAY, now() + 731 * DAY);
        let listing = dav::list(http, &url, &stamp(from), &stamp(to))?;
        let local = self
            .db
            .read(|c| store::resources(c, "r.calendar=?1", [calendar]))?;
        let have: HashMap<&str, &Resource> = local.iter().map(|r| (r.href.as_str(), r)).collect();
        let listed: HashSet<&str> = listing.iter().map(|(h, _)| h.as_str()).collect();
        let mut wanted: Vec<String> = listing
            .iter()
            .filter(|(h, tag)| have.get(h.as_str()).is_none_or(|r| r.etag != *tag))
            .map(|(h, _)| h.clone())
            .collect();
        // Not listed: deleted, or outside the window. Asking tells which.
        let missing: Vec<String> = local
            .iter()
            .filter(|r| r.pending != CREATE && !listed.contains(r.href.as_str()))
            .map(|r| r.href.clone())
            .collect();
        // Asked for several at once, Zimbra also gives what lies in its trash, as if it were
        // still here. So those that should have been listed are asked for by themselves.
        let expected: HashSet<String> = self.db.read(|c| {
            Ok(c.prepare(
                "SELECT href FROM resource WHERE calendar=?1 AND first < ?3 AND last > ?2",
            )?
            .query_map([calendar, from + 2 * DAY, to - 2 * DAY], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?)
        })?;
        let mut fetched = Vec::new();
        for href in &missing {
            if !expected.contains(href) {
                wanted.push(href.clone());
            } else if let Some(at) = dav::url_of(href) {
                self.go_on()?;
                if let Some((data, etag)) = dav::get(http, &at)? {
                    fetched.push(dav::Fetched {
                        href: href.clone(),
                        etag,
                        data: Some(data),
                    });
                }
            }
        }
        fetched.extend(dav::multiget(http, &url, &wanted)?);
        let answered: HashSet<String> = fetched.iter().map(|f| f.href.clone()).collect();
        fetched.extend(
            missing
                .into_iter()
                .filter(|h| !answered.contains(h))
                .map(|href| dav::Fetched {
                    href,
                    etag: String::new(),
                    data: None,
                }),
        );
        let changed = self.db.write(|c| {
            let mut changed = false;
            for f in &fetched {
                changed |= merge(c, calendar, f)?;
            }
            c.execute(
                "UPDATE calendar SET tag=?2, listed=?3 WHERE id=?1",
                params![calendar, tag, now()],
            )?;
            Ok(changed)
        })?;
        self.changed |= changed;
        Ok(())
    }

    fn push(&mut self, http: &mut Http<'_>) -> Result<()> {
        let id = self.id;
        let waiting = self.db.read(|c| {
            store::resources(
                c,
                "r.pending != 0 AND r.calendar IN (SELECT id FROM calendar WHERE account=?1)
                 ORDER BY r.id",
                [id],
            )
        })?;
        let mut failed = None;
        for resource in waiting {
            self.go_on()?;
            match self.send(http, &resource) {
                Ok(()) => self.changed = true,
                // The others may still go.
                Err(e @ (Error::Server(_) | Error::NotFound)) => failed = Some(e),
                Err(e) => return Err(e),
            }
        }
        failed.map_or(Ok(()), Err)
    }

    /// Sends one change, once: an answer that was lost is noticed by what the server has.
    fn send(&mut self, http: &mut Http<'_>, r: &Resource) -> Result<()> {
        let url = dav::url_of(&r.href).ok_or(Error::NotFound)?;
        self.db.write(|c| {
            c.execute("UPDATE resource SET attempted=1 WHERE id=?1", [r.id])?;
            Ok(())
        })?;
        let mine = r.mine.clone().unwrap_or_else(|| r.ics.clone());
        let print = |text: &str| {
            ical::parse(text)
                .map(|c| fingerprint(&c))
                .unwrap_or_default()
        };
        let mut base = (!r.etag.is_empty()).then(|| r.etag.clone());
        // Twice: the server may have re-tagged the version the change was made to.
        for _ in 0..2 {
            let answer = match (r.pending, &base) {
                (CREATE, _) => dav::put(http, &url, &mine, None)?,
                (UPDATE, Some(tag)) => dav::put(http, &url, &mine, Some(tag))?,
                (DELETE, Some(tag)) => dav::delete(http, &url, tag)?,
                _ => Put::Changed,
            };
            match answer {
                Put::Done(_) if r.pending == DELETE => return self.remove(r),
                Put::Done(tag) => {
                    let (text, tag) = match tag {
                        Some(tag) => (mine, tag),
                        None => match dav::get(http, &url)? {
                            Some(found) => found,
                            None => (mine, String::new()),
                        },
                    };
                    return self.sent(r, &text, &tag);
                }
                Put::Refused(error) => {
                    let server = dav::get(http, &url).unwrap_or_default();
                    return self.conflict(r, server, &format!("the server refused it: {error}"));
                }
                Put::Changed => {}
            }
            let server = dav::get(http, &url)?;
            match (&server, r.pending) {
                (None, DELETE) => return self.remove(r),
                (None, _) => return self.conflict(r, None, "it was deleted on the server"),
                (Some((text, tag)), pending) => {
                    if pending != DELETE && print(text) == print(&mine) {
                        return self.sent(r, text, tag);
                    }
                    // What is to be deleted may hold an earlier change of ours.
                    let ours = pending == DELETE && print(text) == print(&mine);
                    let unchanged = pending != CREATE && print(text) == print(&r.ics);
                    if (ours || unchanged) && !tag.is_empty() {
                        base = Some(tag.clone());
                        continue;
                    }
                    return self.conflict(r, server, "it had been changed on the server");
                }
            }
        }
        Err(Error::Server(
            "the calendar kept changing; try again".into(),
        ))
    }

    fn remove(&mut self, r: &Resource) -> Result<()> {
        self.db.write(|c| {
            c.execute("DELETE FROM resource WHERE id=?1", [r.id])?;
            Ok(())
        })
    }

    fn sent(&mut self, r: &Resource, text: &str, tag: &str) -> Result<()> {
        self.db.write(|c| {
            // Changed again while it was on its way: that goes next, on top of this.
            c.execute(
                "UPDATE resource SET ics=?2, etag=?3, attempted=0,
                   mine = CASE WHEN rev=?4 THEN NULL ELSE mine END,
                   pending = CASE WHEN rev=?4 THEN 0 WHEN pending=1 THEN 2 ELSE pending END
                 WHERE id=?1",
                params![r.id, text, tag, r.rev],
            )?;
            store::index(c, r.id)
        })
    }

    /// The server's version wins here; the user's is kept aside.
    fn conflict(
        &mut self,
        r: &Resource,
        server: Option<(String, String)>,
        why: &str,
    ) -> Result<()> {
        let account = self.id;
        self.db.write(|c| {
            // Changed again while on its way: the newest is the one to keep.
            let newest = store::get(c, r.id)?;
            let r = newest.as_ref().unwrap_or(r);
            let title = store::title(r.text());
            let verb = if r.pending == DELETE {
                "deleted"
            } else {
                "saved"
            };
            let text = format!("\u{201c}{title}\u{201d} was not {verb}: {why}.");
            let resource = if server.is_some() { r.id } else { 0 };
            let mine = if r.pending == DELETE {
                None
            } else {
                r.mine.as_deref()
            };
            store::add_conflict(
                c,
                account,
                r.calendar,
                resource,
                mine,
                r.occurrence,
                &title,
                &text,
            )?;
            match &server {
                Some((ics, etag)) => {
                    c.execute(
                        "UPDATE resource SET ics=?2, etag=?3, mine=NULL, pending=0, attempted=0
                         WHERE id=?1",
                        params![r.id, ics, etag],
                    )?;
                    store::index(c, r.id)
                }
                None => {
                    c.execute("DELETE FROM resource WHERE id=?1", [r.id])?;
                    Ok(())
                }
            }
        })
    }
}

/// Takes in one event as the server has it. `true` if what the user sees changed.
fn merge(c: &Connection, calendar: i64, f: &dav::Fetched) -> Result<bool> {
    let print = |text: &str| {
        ical::parse(text)
            .map(|c| fingerprint(&c))
            .unwrap_or_default()
    };
    let mut local = store::resources(c, "r.calendar=?1 AND r.href=?2", params![calendar, f.href])?
        .into_iter()
        .next();
    let Some(data) = &f.data else {
        // Gone. A change to it stays, to be reported when it is sent.
        return match local {
            Some(r) if r.pending == CLEAN || r.pending == DELETE => {
                c.execute("DELETE FROM resource WHERE id=?1", [r.id])?;
                Ok(true)
            }
            _ => Ok(false),
        };
    };
    if data.len() > MAX_OBJECT {
        return Ok(false);
    }
    let uid = ical::parse(data)
        .map(|p| store::uid(&p))
        .unwrap_or_default();
    if local.is_none() && !uid.is_empty() {
        // Our own new event, saved by the server under another name.
        local = store::resources(
            c,
            "r.calendar=?1 AND r.uid=?2 AND r.pending=1 AND r.attempted=1",
            params![calendar, uid],
        )?
        .into_iter()
        .next();
        if let Some(r) = &local {
            c.execute(
                "UPDATE resource SET href=?2 WHERE id=?1",
                params![r.id, f.href],
            )?;
        }
    }
    let Some(r) = local else {
        c.execute(
            "INSERT INTO resource(calendar, href, uid, etag, ics) VALUES(?1,?2,?3,?4,?5)",
            params![calendar, f.href, uid, f.etag, data],
        )?;
        store::index(c, c.last_insert_rowid())?;
        return Ok(true);
    };
    let mine = r.mine.as_deref().map(print);
    if r.pending == CLEAN || (r.pending != DELETE && mine == Some(print(data))) {
        // Either nothing waits, or what waits has arrived.
        c.execute(
            "UPDATE resource SET ics=?2, etag=?3, mine=NULL, pending=0, attempted=0 WHERE id=?1",
            params![r.id, data, f.etag],
        )?;
        store::index(c, r.id)?;
        return Ok(true);
    }
    // Only the tag changed: the waiting change still applies. Otherwise the old tag
    // stays, and sending will find the conflict.
    if r.pending != CREATE && print(data) == print(&r.ics) {
        c.execute(
            "UPDATE resource SET ics=?2, etag=?3 WHERE id=?1",
            params![r.id, data, f.etag],
        )?;
    }
    Ok(false)
}
