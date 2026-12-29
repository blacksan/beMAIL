//! iCalendar as Zimbra, Google and Outlook write it. The fixtures imitate their output.

use std::collections::HashSet;
use std::time::Instant;

use jiff::civil::date;

use super::api::*;
use super::event::{self, Series};
use super::ical::{self, Component};
use super::rrule::Rule;
use super::{edit, zone};

/// Zimbra: its own zone names, folded lines, X- properties.
const ZIMBRA: &str = "BEGIN:VCALENDAR\r\n\
PRODID:Zimbra-Calendar-Provider\r\n\
VERSION:2.0\r\n\
BEGIN:VTIMEZONE\r\n\
TZID:(GMT+03.00) Nairobi\r\n\
BEGIN:STANDARD\r\n\
DTSTART:16010101T000000\r\n\
TZOFFSETTO:+0300\r\n\
TZOFFSETFROM:+0300\r\n\
TZNAME:EAT\r\n\
END:STANDARD\r\n\
END:VTIMEZONE\r\n\
BEGIN:VEVENT\r\n\
UID:0f1e2d\r\n\
SUMMARY:Weekly project review\\, Nairobi\r\n\
DESCRIPTION:Agenda:\\n1. Rollout\\; budget\\nSecond line that goes on long eno\r\n ugh to be folded by the server\r\n\
ORGANIZER;CN=Alice:mailto:alice@example.test\r\n\
ATTENDEE;CN=\"Doe, John\";ROLE=REQ-PARTICIPANT;PARTSTAT=ACCEPTED:mailto:j@example.test\r\n\
DTSTART;TZID=\"(GMT+03.00) Nairobi\":20270111T090000\r\n\
DTEND;TZID=\"(GMT+03.00) Nairobi\":20270111T100000\r\n\
RRULE:FREQ=WEEKLY;COUNT=4;INTERVAL=1;BYDAY=MO\r\n\
STATUS:CONFIRMED\r\n\
X-MICROSOFT-CDO-INTENDEDSTATUS:BUSY\r\n\
X-ZIMBRA-DISCARD-EXCEPTIONS:FALSE\r\n\
BEGIN:VALARM\r\n\
ACTION:DISPLAY\r\n\
TRIGGER;RELATED=START:-PT15M\r\n\
DESCRIPTION:Reminder\r\n\
END:VALARM\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

/// Google: IANA zones, a moved and a cancelled occurrence, EXDATE.
const GOOGLE: &str = "BEGIN:VCALENDAR\nPRODID:-//Google Inc//Google Calendar 70.9054//EN\n\
VERSION:2.0\nBEGIN:VEVENT\nDTSTART;TZID=Europe/London:20270322T093000\n\
DTEND;TZID=Europe/London:20270322T100000\nRRULE:FREQ=WEEKLY;UNTIL=20270419T083000Z;BYDAY=MO\n\
EXDATE;TZID=Europe/London:20270405T093000\nUID:g1@google.com\nSUMMARY:Standup\nSEQUENCE:2\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART;TZID=Europe/London:20270413T140000\nDTEND;TZID=Europe/London:20270413T143000\n\
RECURRENCE-ID;TZID=Europe/London:20270412T093000\nUID:g1@google.com\nSUMMARY:Standup (moved)\nEND:VEVENT\n\
BEGIN:VEVENT\nDTSTART:20270419T083000Z\nDTEND:20270419T090000Z\n\
RECURRENCE-ID:20270419T083000Z\nUID:g1@google.com\nSUMMARY:Standup\nSTATUS:CANCELLED\nEND:VEVENT\n\
END:VCALENDAR\n";

/// Outlook: Windows zone names with their rules, a monthly rule by position, all-day.
const OUTLOOK: &str = "BEGIN:VCALENDAR\r\nPRODID:-//Microsoft Corporation//Outlook 16.0//EN\r\n\
VERSION:2.0\r\nBEGIN:VTIMEZONE\r\nTZID:GMT Standard Time\r\n\
BEGIN:STANDARD\r\nDTSTART:16011028T020000\r\nRRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10\r\n\
TZOFFSETFROM:+0100\r\nTZOFFSETTO:+0000\r\nEND:STANDARD\r\n\
BEGIN:DAYLIGHT\r\nDTSTART:16010325T010000\r\nRRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3\r\n\
TZOFFSETFROM:+0000\r\nTZOFFSETTO:+0100\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\n\
BEGIN:VEVENT\r\nUID:040000008200E00074C5B7101A82E008\r\nSUMMARY;LANGUAGE=en-gb:Board\r\n\
DTSTART;TZID=\"GMT Standard Time\":20270226T150000\r\nDURATION:PT1H30M\r\n\
RRULE:FREQ=MONTHLY;BYDAY=FR;BYSETPOS=-1\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

fn parse(text: &str) -> Component {
    ical::parse(text).unwrap()
}

fn seconds(year: i16, month: i8, day: i8, hour: i8, minute: i8, offset: i64) -> i64 {
    zone::as_utc(date(year, month, day).at(hour, minute, 0, 0)) - offset * 3600
}

/// `(month, day, hour, minute, title)` in `viewer`, over 2027.
fn shown(text: &str, viewer: &str) -> Vec<(i8, i8, i8, i8, String)> {
    let calendar = parse(text);
    let series = Series::of(&calendar).unwrap();
    let viewer = zone::viewer(viewer);
    let mut found = series.instances(
        seconds(2027, 1, 1, 0, 0, 0),
        seconds(2028, 1, 1, 0, 0, 0),
        &viewer,
    );
    found.sort_by_key(|i| i.start);
    found
        .iter()
        .map(|i| {
            let at = viewer.local(i.start);
            let title = i.component.text("SUMMARY");
            (at.month(), at.day(), at.hour(), at.minute(), title)
        })
        .collect()
}

fn times(text: &str, viewer: &str) -> Vec<(i8, i8, i8, i8)> {
    shown(text, viewer)
        .into_iter()
        .map(|(m, d, h, min, _)| (m, d, h, min))
        .collect()
}

#[test]
fn text_round_trips_byte_for_byte() {
    for text in [ZIMBRA, OUTLOOK] {
        assert_eq!(parse(text).write(), text);
    }
    // Line ends become CRLF; nothing else changes.
    assert_eq!(parse(GOOGLE).write(), GOOGLE.replace('\n', "\r\n"));
    let odd =
        "BEGIN:VCALENDAR\r\nnonsense without a colon\r\nX-A;P=\"a:b;c\":v\r\nEND:VCALENDAR\r\n";
    assert_eq!(parse(odd).write(), odd);
}

#[test]
fn text_is_read_and_escaped() {
    let calendar = parse(ZIMBRA);
    let event = Series::of(&calendar).unwrap().any();
    assert_eq!(event.text("SUMMARY"), "Weekly project review, Nairobi");
    assert_eq!(
        event.text("DESCRIPTION"),
        "Agenda:\n1. Rollout; budget\nSecond line that goes on long enough to be folded by the server"
    );
    assert_eq!(
        event.prop("ATTENDEE").unwrap().param("CN"),
        Some("Doe, John")
    );
    // What we write is folded at 75 bytes without splitting a character.
    let mut long = Component::new("VEVENT");
    let text = "\u{e9};,\\\n".repeat(60);
    long.set_text("SUMMARY", &text);
    let written = long.write();
    assert!(written.split("\r\n").all(|l| l.len() <= 75), "{written}");
    assert_eq!(parse(&written).text("SUMMARY"), text);
}

#[test]
fn zimbra_zone_names_come_from_the_file() {
    let week = |d| (1, d, 9, 0);
    assert_eq!(
        times(ZIMBRA, "Africa/Nairobi"),
        [week(11), week(18), week(25), (2, 1, 9, 0)]
    );
    assert_eq!(times(ZIMBRA, "UTC")[0], (1, 11, 6, 0));
}

#[test]
fn a_london_series_keeps_its_clock_time_over_the_change() {
    // Clocks go forward on 28 March 2027. 5 April is excluded, 12 moved, 19 cancelled.
    let found = shown(GOOGLE, "Africa/Nairobi");
    assert_eq!(
        found,
        [
            (3, 22, 12, 30, "Standup".into()),
            (3, 29, 11, 30, "Standup".into()),
            (4, 13, 16, 0, "Standup (moved)".into()),
            (4, 19, 11, 30, "Standup".into()),
        ]
    );
    let calendar = parse(GOOGLE);
    let series = Series::of(&calendar).unwrap();
    let viewer = zone::viewer("UTC");
    let last = series.instances(
        seconds(2027, 4, 19, 0, 0, 0),
        seconds(2027, 4, 20, 0, 0, 0),
        &viewer,
    );
    assert!(event::cancelled(last[0].component));
}

#[test]
fn outlook_rules_positions_and_durations() {
    // The last Friday of each month at 15:00 London.
    let found = times(OUTLOOK, "Europe/London");
    assert_eq!(found.len(), 11);
    assert_eq!(found[0], (2, 26, 15, 0));
    assert_eq!(found[1], (3, 26, 15, 0));
    assert_eq!(found[2], (4, 30, 15, 0));
    // Winter and summer in UTC, from the file's own rules.
    let utc = times(OUTLOOK, "UTC");
    assert_eq!((utc[1].2, utc[2].2, utc[9].2), (15, 14, 15));
}

#[test]
fn all_day_events_keep_their_days_everywhere() {
    let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:d\nDTSTART;VALUE=DATE:20270310\n\
                DTEND;VALUE=DATE:20270312\nSUMMARY:Trip\nEND:VEVENT\nEND:VCALENDAR\n";
    let calendar = parse(text);
    let series = Series::of(&calendar).unwrap();
    for name in ["Pacific/Auckland", "Africa/Nairobi", "America/Los_Angeles"] {
        let viewer = zone::viewer(name);
        let found = series.instances(0, i64::MAX / 4, &viewer);
        let i = &found[0];
        assert_eq!((i.first, i.last), (date(2027, 3, 10), date(2027, 3, 11)));
        assert_eq!(viewer.local(i.start), date(2027, 3, 10).at(0, 0, 0, 0));
        assert_eq!(viewer.local(i.end), date(2027, 3, 12).at(0, 0, 0, 0));
    }
}

#[test]
fn skipped_and_repeated_clock_times() {
    let london = zone::viewer("Europe/London");
    // 01:30 does not exist on 28 March and happens twice on 31 October.
    let skipped = london.instant(date(2027, 3, 28).at(1, 30, 0, 0));
    assert_eq!(skipped, seconds(2027, 3, 28, 1, 30, 0));
    let twice = london.instant(date(2027, 10, 31).at(1, 30, 0, 0));
    assert_eq!(twice, seconds(2027, 10, 31, 0, 30, 0));
}

#[test]
fn rules_expand_as_written() {
    let start = date(2027, 1, 4).at(9, 0, 0, 0);
    let days = |rule: &str, n: usize| {
        Rule::parse(rule)
            .expand(start, None, start, date(2040, 1, 1).at(0, 0, 0, 0), n)
            .iter()
            .map(|d| (d.year(), d.month(), d.day()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        days("FREQ=DAILY;INTERVAL=10;COUNT=3", 9),
        [(2027, 1, 4), (2027, 1, 14), (2027, 1, 24)]
    );
    assert_eq!(
        days("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR;WKST=SU", 4),
        [(2027, 1, 4), (2027, 1, 8), (2027, 1, 18), (2027, 1, 22)]
    );
    assert_eq!(
        days("FREQ=MONTHLY;BYMONTHDAY=-1", 3),
        [(2027, 1, 4), (2027, 1, 31), (2027, 2, 28)]
    );
    assert_eq!(
        days("FREQ=MONTHLY;BYDAY=2TU", 3),
        [(2027, 1, 4), (2027, 1, 12), (2027, 2, 9)]
    );
    assert_eq!(
        days("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", 3),
        [(2027, 1, 4), (2027, 1, 29), (2027, 2, 26)]
    );
    assert_eq!(
        days("FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU", 3),
        [(2027, 1, 4), (2027, 3, 28), (2028, 3, 26)]
    );
    // The 29th of February only in leap years.
    let leap = date(2028, 2, 29).at(9, 0, 0, 0);
    let found =
        Rule::parse("FREQ=YEARLY").expand(leap, None, leap, date(2037, 1, 1).at(0, 0, 0, 0), 9);
    assert_eq!(found.len(), 3);
    // Far from the start without stepping there one by one.
    let far = date(2100, 1, 1).at(0, 0, 0, 0);
    let found =
        Rule::parse("FREQ=DAILY").expand(start, None, far, date(2100, 1, 3).at(0, 0, 0, 0), 9);
    assert_eq!(found.len(), 2);
}

#[test]
fn hostile_rules_end() {
    let start = date(2027, 1, 1).at(0, 0, 0, 0);
    let end = date(2200, 1, 1).at(0, 0, 0, 0);
    let began = Instant::now();
    let many = "MO,".repeat(5000);
    for rule in [
        "FREQ=DAILY;BYMONTH=2;BYMONTHDAY=30",
        "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=31;COUNT=4000000000",
        "FREQ=MONTHLY;BYSETPOS=400;BYDAY=MO",
        "FREQ=SECONDLY;COUNT=99999999",
        "FREQ=WEEKLY;INTERVAL=999999999999",
        "FREQ=YEARLY;INTERVAL=1000",
        &format!("FREQ=YEARLY;BYDAY={many}"),
        "FREQ=DAILY;COUNT=999999999",
        "FREQ=;;;=;BYDAY=\u{e9},X",
    ] {
        let found = Rule::parse(rule).expand(start, None, start, end, 2000);
        assert!(found.len() <= 2000, "{rule}");
    }
    assert!(began.elapsed().as_secs() < 30);
}

#[test]
fn broken_events_are_skipped_without_panic() {
    for text in [
        "",
        "garbage",
        "BEGIN:VCALENDAR\nEND:VCALENDAR",
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:2027\nEND:VEVENT\nEND:VCALENDAR",
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20271399T990000\nDURATION:P99999999999999W\n",
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:99991231T235959Z\nRRULE:FREQ=DAILY\n",
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART;TZID=Nowhere:20270101T090000\nDTEND:\u{e9}\n",
        "BEGIN:VCALENDAR\nBEGIN:VTIMEZONE\nTZID:x\nBEGIN:STANDARD\nDTSTART:\u{e9}\n\
         TZOFFSETTO:\u{e9}\u{e9}\u{e9}\nEND:STANDARD\nEND:VTIMEZONE\nBEGIN:VEVENT\n\
         DTSTART;TZID=x:20270101T090000\n",
    ] {
        if let Some(calendar) = ical::parse(text)
            && let Some(series) = Series::of(&calendar)
        {
            let viewer = zone::viewer("Africa/Nairobi");
            series.instances(i64::MIN / 4, i64::MAX / 4, &viewer);
            series.alarms(0, 4_000_000_000, &viewer);
            event::fingerprint(&calendar);
        }
    }
    let deep = "BEGIN:A\n".repeat(10_000);
    assert!(ical::parse(&deep).is_none());
}

#[test]
fn reminders_repeat_and_words() {
    let calendar = parse(ZIMBRA);
    let series = Series::of(&calendar).unwrap();
    let viewer = zone::viewer("Africa/Nairobi");
    let due = series.alarms(
        seconds(2027, 1, 18, 0, 0, 3),
        seconds(2027, 1, 19, 0, 0, 3),
        &viewer,
    );
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].0, seconds(2027, 1, 18, 8, 45, 3));
    let words = |rule: &str| event::rule_words(&Rule::parse(rule), date(2027, 3, 3), &viewer);
    assert_eq!(words("FREQ=WEEKLY"), "Every week on Wednesday");
    assert_eq!(
        words("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR"),
        "Every 2 weeks on Monday and Friday"
    );
    assert_eq!(
        words("FREQ=MONTHLY;BYDAY=2TU"),
        "Every month on the second Tuesday"
    );
    assert_eq!(words("FREQ=YEARLY"), "Every year on 3 March");
    assert_eq!(
        words("FREQ=DAILY;UNTIL=20270505"),
        "Every day, until 5 May 2027"
    );
    assert_eq!(words("FREQ=DAILY;COUNT=3"), "Every day, 3 times");
}

#[test]
fn people_and_invitations() {
    let calendar = parse(ZIMBRA);
    let series = Series::of(&calendar).unwrap();
    let mine = |a: &str| HashSet::from([a.to_owned()]);
    let own = event::people(&series, series.any(), &mine("alice@example.test"));
    assert!(!own.invitation && own.others);
    let theirs = event::people(&series, series.any(), &mine("j@example.test"));
    assert!(theirs.invitation);
}

fn draft(text: &str, month: i8, day: i8, viewer: &str) -> EventDraft {
    let calendar = parse(text);
    let series = Series::of(&calendar).unwrap();
    let zone = zone::viewer(viewer);
    let found = series.instances(
        seconds(2027, month, day, 0, 0, 0) - 3 * 3600,
        seconds(2027, month, day, 23, 0, 0),
        &zone,
    );
    edit::draft_of(&series, &found[0], viewer, Some(1), 1)
}

fn change(text: &str, draft: &EventDraft, scope: EditScope) -> String {
    let mut calendar = parse(text);
    assert!(edit::apply(&mut calendar, draft, scope, "Africa/Nairobi", 1_800_000_000).unwrap());
    calendar.write()
}

#[test]
fn an_edit_changes_only_what_was_edited() {
    let unchanged = draft(ZIMBRA, 1, 11, "Africa/Nairobi");
    let mut calendar = parse(ZIMBRA);
    assert!(
        !edit::apply(
            &mut calendar,
            &unchanged,
            EditScope::All,
            "Africa/Nairobi",
            0
        )
        .unwrap()
    );
    assert_eq!(calendar.write(), ZIMBRA);

    let mut edited = unchanged.clone();
    edited.title = "Renamed".into();
    let out = change(ZIMBRA, &edited, EditScope::All);
    let old: HashSet<&str> = ZIMBRA.split("\r\n").collect();
    let new: Vec<&str> = out.split("\r\n").filter(|l| !old.contains(l)).collect();
    assert_eq!(new[0], "SUMMARY:Renamed");
    assert!(
        new.iter()
            .all(|l| ["SUMMARY", "SEQUENCE", "DTSTAMP", "LAST-MODIFIED"]
                .iter()
                .any(|p| l.starts_with(p))),
        "{new:?}"
    );
    for kept in [
        "X-ZIMBRA-DISCARD-EXCEPTIONS:FALSE",
        "CN=\"Doe, John\"",
        "BEGIN:VALARM",
        "TZNAME:EAT",
    ] {
        assert!(out.contains(kept), "{kept}");
    }
}

#[test]
fn a_new_time_stays_in_the_events_own_zone() {
    let mut edited = draft(ZIMBRA, 1, 11, "Africa/Nairobi");
    let EventTime::Timed { start, end, .. } = &mut edited.time else {
        panic!()
    };
    *start += 3600;
    *end += 3600;
    let out = change(ZIMBRA, &edited, EditScope::All);
    assert!(
        out.contains("DTSTART;TZID=(GMT+03.00) Nairobi:20270111T100000"),
        "{out}"
    );
    assert_eq!(times(&out, "Africa/Nairobi")[3], (2, 1, 10, 0));
}

#[test]
fn this_one_and_all_of_a_series() {
    // Move one Monday to Tuesday.
    let mut one = draft(GOOGLE, 3, 29, "Europe/London");
    let EventTime::Timed { start, end, .. } = &mut one.time else {
        panic!()
    };
    *start += 86_400;
    *end += 86_400;
    let out = change(GOOGLE, &one, EditScope::This);
    assert!(out.contains("RECURRENCE-ID;TZID=Europe/London:20270329T093000"));
    assert_eq!(times(&out, "Europe/London")[1], (3, 30, 9, 30));
    assert_eq!(times(&out, "Europe/London")[0], (3, 22, 9, 30));

    // All of them to Wednesdays: the rule, its end and the exceptions move too.
    let mut all = draft(GOOGLE, 3, 22, "Europe/London");
    let EventTime::Timed { start, end, .. } = &mut all.time else {
        panic!()
    };
    *start += 2 * 86_400;
    *end += 2 * 86_400;
    let out = change(GOOGLE, &all, EditScope::All);
    assert!(out.contains("BYDAY=WE"), "{out}");
    assert!(
        out.contains("EXDATE;TZID=Europe/London:20270407T093000"),
        "{out}"
    );
    let days: Vec<(i8, i8)> = times(&out, "Europe/London")
        .iter()
        .map(|t| (t.0, t.1))
        .collect();
    assert_eq!(days, [(3, 24), (3, 31), (4, 13), (4, 19)]);

    // Deleting one, then the series has one fewer.
    let mut calendar = parse(GOOGLE);
    let key = draft(GOOGLE, 3, 29, "Europe/London").occurrence;
    assert!(edit::remove_occurrence(&mut calendar, key, 1_800_000_000).unwrap());
    assert_eq!(times(&calendar.write(), "Europe/London").len(), 3);
}

#[test]
fn new_events_carry_their_zone() {
    let mut new = EventDraft {
        event: None,
        occurrence: 0,
        calendar: 1,
        title: "New".into(),
        location: String::new(),
        notes: String::new(),
        time: EventTime::Timed {
            start: seconds(2027, 3, 22, 9, 0, 0),
            end: seconds(2027, 3, 22, 10, 0, 0),
            zone: "Europe/London".into(),
        },
        repeat: Repeat {
            kind: RepeatKind::Weekly,
            ..Repeat::default()
        },
        reminders: vec![10, 1440],
    };
    let text = edit::create(&new, "u1", 1_800_000_000).unwrap().write();
    assert!(
        text.contains("TZID:Europe/London") && text.contains("BYDAY=-1SU"),
        "{text}"
    );
    assert_eq!(times(&text, "Europe/London")[1], (3, 29, 9, 0));
    // The definition alone gives the same times as the system's data.
    let custom = text.replace("Europe/London", "Custom London");
    assert_eq!(times(&custom, "UTC"), times(&text, "UTC"));

    new.time = EventTime::AllDay {
        first: CalendarDate {
            year: 2027,
            month: 3,
            day: 1,
        },
        last: CalendarDate {
            year: 2027,
            month: 3,
            day: 2,
        },
    };
    new.repeat = Repeat::default();
    let text = edit::create(&new, "u2", 0).unwrap().write();
    assert!(
        text.contains("DTSTART;VALUE=DATE:20270301\r\nDTEND;VALUE=DATE:20270303"),
        "{text}"
    );
    new.time = EventTime::Timed {
        start: 100,
        end: 0,
        zone: "UTC".into(),
    };
    assert!(edit::create(&new, "u3", 0).is_err());
}
