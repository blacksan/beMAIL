//! The calendar against a real CalDAV server (Radicale) and against a small server that
//! answers the way Zimbra does. No real Zimbra was tried. The account itself is on
//! Dovecot.

mod common;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bemail_engine::*;
use common::*;
use jiff::ToSpan;

const LIMIT: Duration = Duration::from_secs(60);
const ZONE: &str = "Europe/London";

// ---- times ----

/// A Monday at least two weeks ahead, so that the dates stay inside the synced window.
fn monday() -> jiff::civil::Date {
    let today = jiff::ZonedDateTime::now().date();
    let ahead = 14 - i64::from(today.weekday().to_monday_zero_offset());
    today
        .checked_add(ahead.days())
        .unwrap()
        .checked_add(7.days())
        .unwrap()
}

fn date(days: i64) -> jiff::civil::Date {
    monday().checked_add(days.days()).unwrap()
}

fn at(days: i64, hour: i8) -> i64 {
    date(days)
        .at(hour, 0, 0, 0)
        .in_tz(ZONE)
        .unwrap()
        .timestamp()
        .as_second()
}

fn stamp(days: i64, hour: i8) -> String {
    format!("{}T{hour:02}0000", date(days).strftime("%Y%m%d"))
}

fn day(days: i64) -> String {
    date(days).strftime("%Y%m%d").to_string()
}

fn event(uid: &str, lines: &[&str]) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//test//EN\r\nBEGIN:VEVENT\r\nUID:{uid}\r\n\
         DTSTAMP:20260101T000000Z\r\n{}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        lines.join("\r\n")
    )
}

fn timed(uid: &str, title: &str, days: i64, extra: &[&str]) -> String {
    let start = format!("DTSTART;TZID={ZONE}:{}", stamp(days, 9));
    let end = format!("DTEND;TZID={ZONE}:{}", stamp(days, 10));
    let summary = format!("SUMMARY:{title}");
    let mut lines = vec![start.as_str(), end.as_str(), summary.as_str()];
    lines.extend_from_slice(extra);
    event(uid, &lines)
}

fn draft(calendar: i64, title: &str, days: i64) -> EventDraft {
    EventDraft {
        event: None,
        occurrence: 0,
        calendar,
        title: title.into(),
        location: "Upper Hill".into(),
        notes: "Line one\nsemi; colon, \u{e9}".into(),
        time: EventTime::Timed {
            start: at(days, 9),
            end: at(days, 10),
            zone: ZONE.into(),
        },
        repeat: Repeat::default(),
        reminders: vec![15],
    }
}

// ---- Radicale ----

struct Radicale {
    dir: TempDir,
    port: u16,
    child: Option<Child>,
}

impl Radicale {
    fn start(password: &str) -> Option<Self> {
        let found = Command::new("python3")
            .args(["-c", "import radicale"])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !found {
            assert!(
                std::env::var_os("BEMAIL_REQUIRE_RADICALE").is_none(),
                "Radicale is required but not installed"
            );
            eprintln!("SKIPPED: pip install radicale to run this test");
            return None;
        }
        let dir = TempDir::new("radicale");
        let d = dir.0.display().to_string();
        std::fs::write(dir.0.join("cert.pem"), &pki().cert_pem).unwrap();
        std::fs::write(dir.0.join("key.pem"), &pki().key_pem).unwrap();
        std::fs::write(dir.0.join("users"), format!("{USER}:{password}\n")).unwrap();
        std::fs::write(
            dir.0.join("rights"),
            "[root]\nuser: .+\ncollection:\npermissions: R\n\
             [principal]\nuser: .+\ncollection: {user}\npermissions: RW\n\
             [holidays]\nuser: .+\ncollection: {user}/holidays\npermissions: r\n\
             [own]\nuser: .+\ncollection: {user}/[^/]+\npermissions: rw\n",
        )
        .unwrap();
        let port = free_port();
        std::fs::write(
            dir.0.join("config"),
            format!(
                "[server]\nhosts = 127.0.0.1:{port}\nssl = True\ncertificate = {d}/cert.pem\n\
                 key = {d}/key.pem\n[auth]\ntype = htpasswd\nhtpasswd_filename = {d}/users\n\
                 htpasswd_encryption = plain\ndelay = 0\n[rights]\ntype = from_file\n\
                 file = {d}/rights\n[storage]\nfilesystem_folder = {d}/data\n"
            ),
        )
        .unwrap();
        let mut server = Self {
            dir,
            port,
            child: None,
        };
        server.collection("Calendar", "Calendar", "VEVENT");
        server.up();
        Some(server)
    }

    fn up(&mut self) {
        let log = std::fs::File::create(self.dir.0.join("log")).unwrap();
        self.child = Some(
            Command::new("python3")
                .args(["-m", "radicale", "--config"])
                .arg(self.dir.0.join("config"))
                .stderr(log)
                .spawn()
                .unwrap(),
        );
        wait("Radicale", || {
            TcpStream::connect(("127.0.0.1", self.port)).is_ok()
        });
    }

    fn down(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn path(&self, calendar: &str) -> std::path::PathBuf {
        self.dir
            .0
            .join("data/collection-root")
            .join(USER)
            .join(calendar)
    }

    fn collection(&self, name: &str, title: &str, holds: &str) {
        let path = self.path(name);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(
            path.join(".Radicale.props"),
            format!(
                "{{\"tag\": \"VCALENDAR\", \"D:displayname\": \"{title}\", \
                 \"C:supported-calendar-component-set\": \"{holds}\"}}"
            ),
        )
        .unwrap();
    }

    fn write(&self, calendar: &str, name: &str, text: &str) {
        std::fs::write(self.path(calendar).join(name), text).unwrap();
    }

    fn files(&self, calendar: &str) -> Vec<String> {
        std::fs::read_dir(self.path(calendar))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "ics"))
            .map(|p| std::fs::read_to_string(p).unwrap())
            .collect()
    }

    fn file_with(&self, text: &str) -> Option<String> {
        self.files("Calendar")
            .into_iter()
            .find(|f| f.contains(text))
    }
}

impl Drop for Radicale {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let log = std::fs::read_to_string(self.dir.0.join("log")).unwrap_or_default();
            eprintln!("--- radicale log ---\n{log}");
        }
        self.down();
    }
}

// ---- the account ----

struct Setup {
    engine: Engine,
    data: TempDir,
    account: AccountId,
    _smtp: Smtp,
}

fn setup(dovecot: &Dovecot, calendar_port: u16, more: &[(&str, u16)]) -> Setup {
    let data = TempDir::new("data");
    let secrets = Arc::new(MemorySecrets::default());
    let smtp = Smtp::start();
    let address = |port| SocketAddr::from(([127, 0, 0, 1], port));
    let mut options = options();
    options.resolve = vec![("localhost:443".into(), address(calendar_port))];
    for (name, port) in more {
        options.resolve.push(((*name).into(), address(*port)));
    }
    let engine = open(&data.0, &secrets, options);
    let account = engine
        .add_account(dovecot.settings(smtp.port), secret())
        .unwrap();
    Setup {
        engine,
        data,
        account,
        _smtp: smtp,
    }
}

impl Setup {
    fn refresh(&self) {
        assert!(self.engine.refresh_calendars(LIMIT).unwrap());
    }

    fn state(&self) -> CalendarState {
        self.engine.calendar_state(self.account).unwrap()
    }

    fn synced(&self) {
        self.refresh();
        assert!(
            matches!(self.state(), CalendarState::UpToDate { .. }),
            "{:?}",
            self.state()
        );
    }

    fn calendar(&self, name: &str) -> CalendarInfo {
        let all = self.engine.calendars().unwrap();
        all.iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no calendar {name} in {all:?}"))
            .clone()
    }

    fn occurrences(&self) -> Vec<Occurrence> {
        self.engine.occurrences(at(-7, 0), at(60, 0), ZONE).unwrap()
    }

    fn titled(&self, title: &str) -> Vec<Occurrence> {
        let mut all = self.occurrences();
        all.retain(|o| o.title == title);
        all
    }

    fn one(&self, title: &str) -> Occurrence {
        let found = self.titled(title);
        assert_eq!(found.len(), 1, "{title}: {found:?}");
        found[0].clone()
    }

    fn detail(&self, title: &str) -> EventDetail {
        let o = self.one(title);
        self.engine
            .event_detail(o.event, o.occurrence, ZONE)
            .unwrap()
    }
}

#[test]
fn radicale_find_read_add_edit_delete() {
    let Some(dovecot) = dovecot() else { return };
    let Some(server) = Radicale::start(PASSWORD) else {
        return;
    };
    server.collection("tasks", "Tasks", "VTODO");
    server.collection("holidays", "Holidays", "VEVENT");
    let all_day = format!("DTSTART;VALUE=DATE:{}", day(2));
    server.write(
        "holidays",
        "h.ics",
        &event("h", &[&all_day, "SUMMARY:Holiday"]),
    );
    server.write(
        "Calendar",
        "boss.ics",
        &timed(
            "boss",
            "Review",
            1,
            &[
                "ORGANIZER;CN=Boss:mailto:boss@example.test",
                "ATTENDEE;PARTSTAT=ACCEPTED:mailto:alice@example.test",
            ],
        ),
    );
    let mine = format!("ORGANIZER:mailto:{USER}");
    server.write(
        "Calendar",
        "team.ics",
        &timed(
            "team",
            "Team",
            3,
            &[
                &mine,
                "ATTENDEE;CN=Bob;PARTSTAT=DECLINED:mailto:bob@example.test",
                "X-KEEP;A=b:untouched",
            ],
        ),
    );
    let s = setup(&dovecot, server.port, &[]);
    s.synced();

    let calendar = s.calendar("Calendar");
    assert!(calendar.writable && calendar.default && calendar.shown);
    let holidays = s.calendar("Holidays");
    assert!(!holidays.writable);
    assert_eq!(s.engine.calendars().unwrap().len(), 2, "no task lists");
    let holiday = s.one("Holiday");
    assert!(holiday.all_day);
    assert_eq!(holiday.first_day, holiday.last_day);
    assert_eq!(holiday.start, at(2, 0));
    assert_eq!(s.one("Review").start, at(1, 9));

    // Somebody else's event can only be taken off; one's own with guests is asked about.
    let review = s.detail("Review");
    assert!(review.invitation && !review.editable && review.deletable && review.notifies_others);
    let mut changed = review.draft.clone();
    changed.title = "Moved".into();
    assert!(matches!(
        s.engine.save_event(changed, EditScope::All),
        Err(Error::Invalid { .. })
    ));
    let team = s.detail("Team");
    assert!(team.editable && team.notifies_others && !team.invitation);
    assert_eq!(team.attendees[0].answer, Answer::Declined);
    let holiday = s.detail("Holiday");
    assert!(!holiday.editable && !holiday.deletable);
    assert!(matches!(
        s.engine
            .save_event(draft(holidays.id, "No", 4), EditScope::All),
        Err(Error::Invalid { .. })
    ));

    // Add.
    let id = s
        .engine
        .save_event(draft(calendar.id, "Lunch", 4), EditScope::All)
        .unwrap();
    s.synced();
    assert!(!s.one("Lunch").pending);
    let file = server.file_with("SUMMARY:Lunch").expect("on the server");
    assert!(file.contains("TZID:Europe/London") && file.contains("TRIGGER:-PT15M"));
    let ring = s.engine.reminders(at(4, 0), at(5, 0), ZONE).unwrap();
    assert_eq!((ring.len(), ring[0].at), (1, at(4, 9) - 900));
    assert_eq!(
        s.detail("Lunch").draft.notes,
        "Line one\nsemi; colon, \u{e9}"
    );

    // Edit, keeping what is not understood.
    let mut edit = s.detail("Team").draft;
    edit.location = "Room 2".into();
    s.engine.save_event(edit, EditScope::All).unwrap();
    let mut edit = s.detail("Lunch").draft;
    assert_eq!(edit.event, Some(id));
    edit.time = EventTime::Timed {
        start: at(4, 13),
        end: at(4, 14),
        zone: ZONE.into(),
    };
    s.engine.save_event(edit, EditScope::All).unwrap();
    s.synced();
    let file = server.file_with("SUMMARY:Team").unwrap();
    for kept in [
        "X-KEEP;A=b:untouched",
        "PARTSTAT=DECLINED",
        "LOCATION:Room 2",
        "SEQUENCE:1",
    ] {
        assert!(file.contains(kept), "{kept} in {file}");
    }
    assert_eq!(s.one("Lunch").start, at(4, 13));
    assert!(server.file_with(&stamp(4, 13)).is_some());

    // Delete.
    s.engine.delete_event(id, 0, EditScope::All).unwrap();
    assert!(s.titled("Lunch").is_empty());
    s.synced();
    assert!(server.file_with("SUMMARY:Lunch").is_none());

    // Deleted there, gone here.
    std::fs::remove_file(server.path("Calendar").join("team.ics")).unwrap();
    s.synced();
    assert!(s.titled("Team").is_empty());

    // Shown, off, on.
    s.engine.set_calendar_shown(holidays.id, false).unwrap();
    assert!(s.titled("Holiday").is_empty());
    s.engine.set_calendar_enabled(s.account, false).unwrap();
    s.refresh();
    assert_eq!(s.state(), CalendarState::Off);
    assert!(s.engine.calendars().unwrap().is_empty() && s.occurrences().is_empty());
    s.engine.set_calendar_enabled(s.account, true).unwrap();
    s.synced();
    assert_eq!(s.titled("Review").len(), 1);

    // Removing the account removes its rows.
    s.engine.remove_account(s.account).unwrap();
    assert!(s.engine.calendars().unwrap().is_empty() && s.occurrences().is_empty());
    let db = rusqlite::Connection::open(s.data.0.join("calendar.db")).unwrap();
    for table in ["account", "calendar", "resource", "conflict"] {
        let n: i64 = db
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
}

#[test]
fn radicale_repeating_events() {
    let Some(dovecot) = dovecot() else { return };
    let Some(server) = Radicale::start(PASSWORD) else {
        return;
    };
    let s = setup(&dovecot, server.port, &[]);
    s.synced();
    let calendar = s.calendar("Calendar").id;
    let mut weekly = draft(calendar, "Standup", 0);
    weekly.repeat = Repeat {
        kind: RepeatKind::Weekly,
        interval: 1,
        weekdays: vec![1, 3],
        until: None,
    };
    let id = s.engine.save_event(weekly, EditScope::All).unwrap();
    let starts = |title: &str| {
        s.engine
            .occurrences(at(0, 0), at(14, 0), ZONE)
            .unwrap()
            .into_iter()
            .filter(|o| o.title == title)
            .map(|o| o.start)
            .collect::<Vec<_>>()
    };
    assert_eq!(starts("Standup"), [at(0, 9), at(2, 9), at(7, 9), at(9, 9)]);
    s.synced();
    let all = s.engine.occurrences(at(0, 0), at(14, 0), ZONE).unwrap();
    let detail = s.engine.event_detail(id, all[1].occurrence, ZONE).unwrap();
    assert_eq!(detail.repeat_text, "Every week on Monday and Wednesday");

    // Only this one: deleted, and another moved.
    s.engine
        .delete_event(id, all[1].occurrence, EditScope::This)
        .unwrap();
    let mut moved = s
        .engine
        .event_detail(id, all[2].occurrence, ZONE)
        .unwrap()
        .draft;
    moved.time = EventTime::Timed {
        start: at(8, 11),
        end: at(8, 12),
        zone: ZONE.into(),
    };
    moved.title = "Standup (late)".into();
    s.engine.save_event(moved, EditScope::This).unwrap();
    s.synced();
    assert_eq!(starts("Standup"), [at(0, 9), at(9, 9)]);
    assert_eq!(starts("Standup (late)"), [at(8, 11)]);
    let file = server.file_with("SUMMARY:Standup").unwrap();
    assert!(file.contains("EXDATE;TZID=Europe/London:") && file.contains("RECURRENCE-ID"));

    // All of them: an hour later with a new name; the exception keeps its own.
    let mut every = s
        .engine
        .event_detail(id, all[0].occurrence, ZONE)
        .unwrap()
        .draft;
    every.title = "Daily".into();
    every.time = EventTime::Timed {
        start: at(0, 10),
        end: at(0, 11),
        zone: ZONE.into(),
    };
    s.engine.save_event(every, EditScope::All).unwrap();
    s.synced();
    assert_eq!(starts("Daily"), [at(0, 10), at(9, 10)]);
    assert_eq!(starts("Standup (late)"), [at(8, 11)]);

    s.engine
        .delete_event(id, all[0].occurrence, EditScope::All)
        .unwrap();
    s.synced();
    assert!(s.occurrences().is_empty() && server.files("Calendar").is_empty());
}

#[test]
fn radicale_offline_changes_and_conflicts() {
    let Some(dovecot) = dovecot() else { return };
    let Some(mut server) = Radicale::start(PASSWORD) else {
        return;
    };
    server.write("Calendar", "a.ics", &timed("a", "Alpha", 1, &[]));
    server.write("Calendar", "b.ics", &timed("b", "Beta", 2, &[]));
    let s = setup(&dovecot, server.port, &[]);
    s.synced();
    let calendar = s.calendar("Calendar").id;

    server.down();
    s.refresh();
    assert!(matches!(s.state(), CalendarState::Offline { .. }));
    let new = s
        .engine
        .save_event(draft(calendar, "Gamma", 3), EditScope::All)
        .unwrap();
    let mut again = s.detail("Gamma").draft;
    again.title = "Gamma 2".into();
    s.engine.save_event(again, EditScope::All).unwrap();
    let mut alpha = s.detail("Alpha").draft;
    alpha.title = "Alpha 2".into();
    s.engine.save_event(alpha, EditScope::All).unwrap();
    s.engine
        .delete_event(s.one("Beta").event, 0, EditScope::All)
        .unwrap();
    let dropped = s
        .engine
        .save_event(draft(calendar, "Never", 3), EditScope::All)
        .unwrap();
    assert!(s.one("Gamma 2").pending && s.one("Alpha 2").pending);
    s.refresh();
    s.engine.delete_event(dropped, 0, EditScope::All).unwrap();

    server.up();
    s.synced();
    s.synced();
    let mut titles: Vec<String> = server
        .files("Calendar")
        .iter()
        .filter_map(|f| f.lines().find_map(|l| l.strip_prefix("SUMMARY:")))
        .map(str::to_owned)
        .collect();
    titles.sort();
    assert_eq!(titles, ["Alpha 2", "Gamma 2"], "once each");
    assert!(!s.one("Gamma 2").pending);
    assert_eq!(s.one("Gamma 2").event, new);
    assert!(s.engine.calendar_conflicts().unwrap().is_empty());

    // Changed on both sides: the server's stays, mine is kept aside.
    let file = server.path("Calendar").join("a.ics");
    let theirs = std::fs::read_to_string(&file)
        .unwrap()
        .replace("Alpha 2", "Theirs");
    std::fs::write(&file, theirs).unwrap();
    let mut mine = s.detail("Alpha 2").draft;
    mine.title = "Mine".into();
    s.engine.save_event(mine, EditScope::All).unwrap();
    s.synced();
    assert_eq!(s.titled("Theirs").len(), 1);
    assert!(s.titled("Mine").is_empty());
    assert!(server.file_with("SUMMARY:Theirs").is_some());
    let conflicts = s.engine.calendar_conflicts().unwrap();
    assert_eq!(conflicts.len(), 1);
    assert!(conflicts[0].text.contains("changed on the server"));
    let kept = conflicts[0].mine.clone().expect("my version");
    assert_eq!(kept.title, "Mine");
    // Saving it again is the user's choice to overwrite.
    s.engine.save_event(kept, EditScope::All).unwrap();
    s.engine.dismiss_calendar_conflict(conflicts[0].id).unwrap();
    s.synced();
    assert!(server.file_with("SUMMARY:Mine").is_some());
    assert!(s.engine.calendar_conflicts().unwrap().is_empty());

    // Deleting what was changed there does not delete it.
    let text = std::fs::read_to_string(&file)
        .unwrap()
        .replace("Mine", "Changed again");
    std::fs::write(&file, text).unwrap();
    s.engine
        .delete_event(s.one("Mine").event, 0, EditScope::All)
        .unwrap();
    s.synced();
    assert_eq!(s.titled("Changed again").len(), 1);
    let conflicts = s.engine.calendar_conflicts().unwrap();
    assert!(conflicts[0].mine.is_none() && conflicts[0].text.contains("not deleted"));
}

#[test]
fn radicale_wrong_password_and_no_calendar() {
    let Some(dovecot) = dovecot() else { return };
    let Some(server) = Radicale::start("another password") else {
        return;
    };
    let s = setup(&dovecot, server.port, &[]);
    s.refresh();
    assert_eq!(s.state(), CalendarState::NeedsPassword);

    // Nothing on port 443 at all: quietly no calendar.
    let s = setup(&dovecot, free_port(), &[]);
    s.refresh();
    assert_eq!(s.state(), CalendarState::NotFound);
    assert!(s.engine.calendars().unwrap().is_empty());
    assert!(
        s.engine
            .set_calendar_url(s.account, Some("http://localhost/".into()))
            .is_err()
    );
}

// ---- a server that answers like Zimbra ----

#[derive(Default)]
struct Zimbra {
    /// name -> (text, etag)
    events: BTreeMap<String, (String, u32)>,
    /// Deleted ones, which it still gives when several are asked for at once.
    trash: BTreeMap<String, (String, u32)>,
    ctag: u32,
    /// `(method, path, had a password)`.
    requests: Vec<(String, String, bool)>,
    /// Where `/.well-known/caldav` points.
    well_known: Option<String>,
    /// The password its search service takes; `None` if it has none.
    soap: Option<&'static str>,
    /// What was asked there, and the token that is good now.
    asked: Vec<String>,
    token: u32,
    /// Apply the next change and hang up without answering.
    lose_answer: bool,
}

impl Zimbra {
    fn put(&mut self, name: &str, text: &str) {
        self.ctag += 1;
        let tag = self.ctag;
        self.events.insert(name.into(), (text.into(), tag));
    }

    fn throw_away(&mut self, name: &str) {
        self.ctag += 1;
        let event = self.events.remove(name).unwrap();
        self.trash.insert(name.into(), event);
    }
}

const HOME: &str = "/dav/alice%40example.test/";

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;")
}

fn multistatus(responses: &str) -> (u16, String, String) {
    (
        207,
        "Content-Type: text/xml\r\n".into(),
        format!(
            "<?xml version=\"1.0\"?><D:multistatus xmlns:D=\"DAV:\" \
             xmlns:C=\"urn:ietf:params:xml:ns:caldav\" \
             xmlns:CS=\"http://calendarserver.org/ns/\">{responses}</D:multistatus>"
        ),
    )
}

fn response(href: &str, props: &str) -> String {
    format!(
        "<D:response><D:href>{href}</D:href><D:propstat><D:prop>{props}</D:prop>\
         <D:status>HTTP/1.1 200 OK</D:status></D:propstat><D:propstat><D:prop>\
         <D:sync-token/></D:prop><D:status>HTTP/1.1 404 Not Found</D:status></D:propstat>\
         </D:response>"
    )
}

fn collection(name: &str, title: &str, holds: &str, privilege: &str, ctag: u32) -> String {
    response(
        &format!("{HOME}{name}/"),
        &format!(
            "<D:displayname>{title}</D:displayname>\
             <D:resourcetype><D:collection/><C:calendar/></D:resourcetype>\
             <C:supported-calendar-component-set><C:comp name=\"{holds}\"/>\
             </C:supported-calendar-component-set><D:current-user-privilege-set>\
             <D:privilege><D:{privilege}/></D:privilege></D:current-user-privilege-set>\
             <CS:getctag>{ctag}</CS:getctag>"
        ),
    )
}

impl Zimbra {
    /// The search service behind the webmail.
    fn soap(&mut self, body: &str) -> (u16, String, String) {
        let answer = |status, body: String| {
            let text = format!(
                "<soap:Envelope xmlns:soap=\"http://www.w3.org/2003/05/soap-envelope\">\
                 <soap:Header><context xmlns=\"urn:zimbra\"/></soap:Header>\
                 <soap:Body>{body}</soap:Body></soap:Envelope>"
            );
            (status, "Content-Type: text/xml\r\n".into(), text)
        };
        let fault = |code: &str| {
            let text = format!(
                "<soap:Fault><soap:Detail><Error xmlns=\"urn:zimbra\"><Code>{code}</Code>\
                 </Error></soap:Detail></soap:Fault>"
            );
            answer(500, text)
        };
        let Some(password) = self.soap else {
            return (404, String::new(), String::new());
        };
        if body.contains("<AuthRequest") {
            self.asked.push("sign in".into());
            assert!(body.contains(">alice@example.test</account>"), "{body}");
            let password = password.replace('"', "&quot;");
            if !body.contains(&format!("<password>{password}</password>")) {
                return fault("account.AUTH_FAILED");
            }
            self.token += 1;
            return answer(
                200,
                format!(
                    "<AuthResponse xmlns=\"urn:zimbraAccount\"><authToken>t{}</authToken>\
                     </AuthResponse>",
                    self.token
                ),
            );
        }
        if !body.contains(&format!("<authToken>t{}</authToken>", self.token)) || self.token == 0 {
            self.asked.push("no token".into());
            return fault("service.AUTH_REQUIRED");
        }
        let name = body.split(" name=\"").nth(1).unwrap();
        let name = name.split('"').next().unwrap();
        self.asked.push(name.into());
        let people = [
            "Brian Kariuki &lt;brian@icta.test&gt;",
            "&lt;brenda@icta.test&gt;",
        ];
        let found: String = people
            .iter()
            .filter(|p| p.to_lowercase().contains(name))
            .map(|p| format!("<match type=\"gal\" email=\"{p}\"/>"))
            .collect();
        let text = format!(
            "<AutoCompleteResponse xmlns=\"urn:zimbraMail\">{found}</AutoCompleteResponse>"
        );
        answer(200, text)
    }

    /// `(status, headers, body)`
    fn answer(
        &mut self,
        method: &str,
        path: &str,
        headers: &BTreeMap<String, String>,
        body: &str,
    ) -> (u16, String, String) {
        let none = (404, String::new(), String::new());
        if path == "/.well-known/caldav" {
            return match &self.well_known {
                Some(to) => (301, format!("Location: {to}\r\n"), String::new()),
                None => none,
            };
        }
        let plain = path.replace("%40", "@").replace("%20", " ");
        let Some(rest) = plain.strip_prefix("/dav/alice@example.test/") else {
            return none;
        };
        match (method, rest) {
            ("PROPFIND", "") if headers.get("depth").is_some_and(|d| d == "0") => {
                multistatus(&response(
                    HOME,
                    &format!(
                        "<D:current-user-principal><D:href>{HOME}</D:href>\
                         </D:current-user-principal><C:calendar-home-set><D:href>{HOME}</D:href>\
                         </C:calendar-home-set>"
                    ),
                ))
            }
            ("PROPFIND", "") => multistatus(&format!(
                "{}{}{}{}",
                response(HOME, "<D:resourcetype><D:collection/></D:resourcetype>"),
                collection("Calendar", "Alice's Calendar", "VEVENT", "write", self.ctag),
                collection("Tasks", "Tasks", "VTODO", "write", 1),
                collection("Shared%20diary", "Shared diary", "VEVENT", "read", 1),
            )),
            // A share the server will not open must not stop the rest.
            ("REPORT" | "PROPFIND", "Shared diary/") => (403, String::new(), String::new()),
            ("REPORT", "Calendar/") if body.contains("calendar-query") => multistatus(
                &self
                    .events
                    .iter()
                    .map(|(n, (_, t))| {
                        response(
                            &format!("{HOME}Calendar/{n}"),
                            &format!("<D:getetag>\"{t}\"</D:getetag>"),
                        )
                    })
                    .collect::<String>(),
            ),
            ("REPORT", "Calendar/") if body.contains("calendar-multiget") => multistatus(
                &body
                    .split("<d:href>")
                    .skip(1)
                    .filter_map(|p| p.split("</d:href>").next())
                    .map(|href| {
                        let name = href.rsplit('/').next().unwrap();
                        match self.events.get(name).or_else(|| self.trash.get(name)) {
                            // An absolute href, encoded another way.
                            Some((text, tag)) => response(
                                &format!(
                                    "https://localhost/dav/alice@example.test/Calendar/{name}"
                                ),
                                &format!(
                                    "<D:getetag>\"{tag}\"</D:getetag><C:calendar-data>{}\
                                     </C:calendar-data>",
                                    xml(text)
                                ),
                            ),
                            None => format!(
                                "<D:response><D:href>{href}</D:href>\
                                 <D:status>HTTP/1.1 404 Not Found</D:status></D:response>"
                            ),
                        }
                    })
                    .collect::<String>(),
            ),
            ("REPORT", _) => (400, String::new(), String::new()),
            (_, file) => {
                let Some(name) = file.strip_prefix("Calendar/") else {
                    return none;
                };
                let have = self.events.get(name).map(|e| format!("\"{}\"", e.1));
                match method {
                    "GET" => match self.events.get(name) {
                        Some((text, tag)) => (200, format!("ETag: \"{tag}\"\r\n"), text.clone()),
                        None => none,
                    },
                    "PUT" => {
                        let creating = headers.contains_key("if-none-match");
                        if (creating && have.is_some())
                            || (!creating && headers.get("if-match") != have.as_ref())
                        {
                            return (412, String::new(), String::new());
                        }
                        // Rewritten on the way in, and no tag given back.
                        let text = body.replace(
                            "END:VEVENT",
                            "X-ZIMBRA-DISCARD-EXCEPTIONS:FALSE\r\nEND:VEVENT",
                        );
                        self.put(name, &text);
                        (201, String::new(), String::new())
                    }
                    "DELETE" if have.is_none() => none,
                    "DELETE" => {
                        self.throw_away(name);
                        (204, String::new(), String::new())
                    }
                    _ => (405, String::new(), String::new()),
                }
            }
        }
    }
}

fn serve(state: Arc<Mutex<Zimbra>>) -> u16 {
    listen(move |tcp| {
        let connection = rustls::ServerConnection::new(tls_config()).unwrap();
        let mut peer = BufReader::new(rustls::StreamOwned::new(connection, tcp));
        loop {
            let mut line = String::new();
            if peer.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let mut words = line.split(' ');
            let method = words.next().unwrap_or_default().to_owned();
            let path = words.next().unwrap_or_default().to_owned();
            let mut headers = BTreeMap::new();
            loop {
                let mut line = String::new();
                if peer.read_line(&mut line).unwrap_or(0) == 0 {
                    return;
                }
                let Some((k, v)) = line.trim_end().split_once(": ") else {
                    break;
                };
                headers.insert(k.to_ascii_lowercase(), v.to_owned());
            }
            let length = headers.get("content-length").and_then(|l| l.parse().ok());
            let mut body = vec![0; length.unwrap_or(0)];
            if peer.read_exact(&mut body).is_err() {
                return;
            }
            let body = String::from_utf8_lossy(&body).into_owned();
            let signed_in = headers.contains_key("authorization");
            let (status, extra, answer) = {
                let mut state = state.lock().unwrap();
                state
                    .requests
                    .push((method.clone(), path.clone(), signed_in));
                if path == "/service/soap" {
                    assert!(!signed_in);
                    state.soap(&body)
                } else if signed_in {
                    let answer = state.answer(&method, &path, &headers, &body);
                    if method == "PUT" && std::mem::take(&mut state.lose_answer) {
                        return;
                    }
                    answer
                } else {
                    (
                        401,
                        "WWW-Authenticate: Basic realm=\"Zimbra\"\r\n".into(),
                        String::new(),
                    )
                }
            };
            // Chunked, as Zimbra's server does.
            let mut out =
                format!("HTTP/1.1 {status} x\r\n{extra}Transfer-Encoding: chunked\r\n\r\n");
            if status == 204 {
                out = "HTTP/1.1 204 x\r\n\r\n".into();
            } else {
                if !answer.is_empty() {
                    out.push_str(&format!("{:x}\r\n{answer}\r\n", answer.len()));
                }
                out.push_str("0\r\n\r\n");
            }
            let stream = peer.get_mut();
            if stream.write_all(out.as_bytes()).is_err() || stream.flush().is_err() {
                return;
            }
        }
    })
}

#[test]
fn a_zimbra_like_server() {
    let Some(dovecot) = dovecot() else { return };
    let state = Arc::new(Mutex::new(Zimbra::default()));
    state
        .lock()
        .unwrap()
        .put("one.ics", &timed("one", "Zimbra meeting", 1, &[]));
    let s = setup(&dovecot, serve(state.clone()), &[]);
    s.synced();
    let names: Vec<_> = s.engine.calendars().unwrap();
    assert_eq!(names.len(), 2);
    assert!(s.calendar("Alice's Calendar").default);
    assert!(!s.calendar("Shared diary").writable);
    assert_eq!(s.one("Zimbra meeting").start, at(1, 9));
    {
        let state = state.lock().unwrap();
        // Nothing is sent before the server asks for it.
        assert!(!state.requests[0].2);
        assert_eq!(state.requests[0].1, "/.well-known/caldav");
        assert!(state.requests.iter().all(|r| !r.1.contains("Tasks")));
    }

    // An unchanged calendar is not listed again.
    let listed = |state: &Zimbra| {
        let of_calendar = |r: &&(String, String, bool)| r.0 == "REPORT" && r.1.contains("Calendar");
        state.requests.iter().filter(of_calendar).count()
    };
    let before = listed(&state.lock().unwrap());
    s.synced();
    assert_eq!(listed(&state.lock().unwrap()), before);

    // The answer to a new event is lost: it is found there, not sent twice.
    state.lock().unwrap().lose_answer = true;
    let calendar = s.calendar("Alice's Calendar").id;
    s.engine
        .save_event(draft(calendar, "Once", 2), EditScope::All)
        .unwrap();
    s.synced();
    s.synced();
    assert_eq!(state.lock().unwrap().events.len(), 2);
    assert!(!s.one("Once").pending);
    assert!(s.engine.calendar_conflicts().unwrap().is_empty());

    // Likewise a lost answer to a change, then delete.
    state.lock().unwrap().lose_answer = true;
    let mut edit = s.detail("Once").draft;
    edit.title = "Once more".into();
    s.engine.save_event(edit, EditScope::All).unwrap();
    s.synced();
    s.synced();
    assert!(!s.one("Once more").pending);
    assert!(s.engine.calendar_conflicts().unwrap().is_empty());
    s.engine
        .delete_event(s.one("Once more").event, 0, EditScope::All)
        .unwrap();
    s.synced();
    assert_eq!(state.lock().unwrap().events.len(), 1);
}

#[test]
fn what_lies_in_the_servers_trash_is_gone() {
    let Some(dovecot) = dovecot() else { return };
    let state = Arc::new(Mutex::new(Zimbra::default()));
    {
        let mut state = state.lock().unwrap();
        state.put("kept.ics", &timed("kept", "Kept", 1, &[]));
        let weekly = ["RRULE:FREQ=WEEKLY"];
        state.put("weekly.ics", &timed("weekly", "Weekly", 2, &weekly));
        state.put("once.ics", &timed("once", "Thrown away", 3, &[]));
    }
    let s = setup(&dovecot, serve(state.clone()), &[]);
    s.synced();
    assert!(!s.titled("Weekly").is_empty());
    // Deleted in webmail.
    state.lock().unwrap().throw_away("weekly.ics");
    state.lock().unwrap().throw_away("once.ics");
    for _ in 0..2 {
        s.synced();
        assert!(s.titled("Weekly").is_empty());
        assert!(s.titled("Thrown away").is_empty());
        assert_eq!(s.titled("Kept").len(), 1);
    }
    // Deleted here.
    let kept = s.one("Kept").event;
    s.engine.delete_event(kept, 0, EditScope::All).unwrap();
    s.synced();
    s.synced();
    assert!(s.occurrences().is_empty());
}

#[test]
fn the_directory_of_a_zimbra_like_server() {
    let Some(dovecot) = dovecot() else { return };
    let zimbra = |soap| {
        Arc::new(Mutex::new(Zimbra {
            soap,
            ..Zimbra::default()
        }))
    };
    let state = zimbra(Some(PASSWORD));
    let s = setup(&dovecot, serve(state.clone()), &[]);
    let find = |s: &Setup, text: &str| {
        let found = s.engine.search_directory(s.account, text);
        found.map(|p| p.into_iter().map(|a| (a.name, a.email)).collect::<Vec<_>>())
    };
    let asked = |state: &Mutex<Zimbra>| std::mem::take(&mut state.lock().unwrap().asked);
    let brian = ("Brian Kariuki".to_owned(), "brian@icta.test".to_owned());
    let brenda = (String::new(), "brenda@icta.test".to_owned());

    // The password is only sent once the server has shown what it is; then once.
    assert_eq!(find(&s, " br ").unwrap(), [brian.clone(), brenda]);
    assert_eq!(asked(&state), ["no token", "sign in", "br"]);
    assert_eq!(find(&s, "kari").unwrap()[..], *std::slice::from_ref(&brian));
    assert_eq!(asked(&state), ["kari"]);
    // Too short to ask.
    assert!(find(&s, "b").unwrap().is_empty());
    assert!(asked(&state).is_empty());
    // The token ran out.
    state.lock().unwrap().token += 1;
    assert_eq!(find(&s, "brian").unwrap(), [brian]);
    assert_eq!(asked(&state), ["no token", "sign in", "brian"]);

    // A refused password is not tried again.
    let state = zimbra(Some("another"));
    let s = setup(&dovecot, serve(state.clone()), &[]);
    assert_eq!(find(&s, "br"), Err(Error::Auth));
    assert_eq!(find(&s, "bri"), Ok(Vec::new()));
    assert_eq!(asked(&state), ["no token", "sign in"]);

    // No such service: asked once, without a password.
    let state = zimbra(None);
    let s = setup(&dovecot, serve(state.clone()), &[]);
    assert_eq!(find(&s, "br"), Ok(Vec::new()));
    assert_eq!(find(&s, "bri"), Ok(Vec::new()));
    let state = state.lock().unwrap();
    let to_soap = |r: &&(String, String, bool)| r.1.contains("soap");
    assert_eq!(state.requests.iter().filter(to_soap).count(), 1);
}

#[test]
fn the_password_never_follows_a_redirect_elsewhere() {
    let Some(dovecot) = dovecot() else { return };
    for target in ["https://evil.test/dav/", "http://localhost/dav/"] {
        let state = Arc::new(Mutex::new(Zimbra {
            well_known: Some(target.into()),
            ..Zimbra::default()
        }));
        let reached = Arc::new(AtomicU32::new(0));
        let count = reached.clone();
        let spy = listen(move |_| {
            count.fetch_add(1, Ordering::SeqCst);
        });
        let s = setup(
            &dovecot,
            serve(state.clone()),
            &[("evil.test:443", spy), ("localhost:80", spy)],
        );
        // Discovery goes on with the next place.
        s.synced();
        assert_eq!(reached.load(Ordering::SeqCst), 0, "{target}");
    }
}
