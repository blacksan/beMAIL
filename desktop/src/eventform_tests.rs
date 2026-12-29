//! The Android app's EditFormTest and DatesTest, and what the desktop adds: typed dates.

use jiff::civil::time;

use super::*;

const NAIROBI: &str = "Africa/Nairobi";
const LONDON: &str = "Europe/London";
const TODAY: Date = date(2026, 12, 29);

fn at(text: &str) -> Timestamp {
    text.parse::<jiff::Timestamp>()
        .expect("instant")
        .as_second()
}

fn new_in(zone: &str) -> Form {
    let now = TODAY.at(8, 20, 0, 0);
    Form::new(TODAY, instant(now, &super::zone(zone).0), zone, 1)
}

fn new() -> Form {
    new_in(NAIROBI)
}

fn timed(start: &str, end: &str, zone: &str) -> EventDraft {
    EventDraft {
        event: Some(1),
        occurrence: 0,
        calendar: 1,
        title: "A".into(),
        location: String::new(),
        notes: String::new(),
        time: EventTime::Timed {
            start: at(start),
            end: at(end),
            zone: zone.into(),
        },
        repeat: Repeat::default(),
        reminders: Vec::new(),
    }
}

fn detail(repeating: bool, invitation: bool, notifies_others: bool) -> EventDetail {
    let draft = timed("2026-12-29T08:00:00Z", "2026-12-29T09:30:00Z", NAIROBI);
    EventDetail {
        row: Occurrence {
            event: 1,
            occurrence: 0,
            calendar: 1,
            start: at("2026-12-29T08:00:00Z"),
            end: at("2026-12-29T09:30:00Z"),
            first_day: from_date(TODAY),
            last_day: from_date(TODAY),
            all_day: false,
            title: "A".into(),
            location: String::new(),
            repeating,
            cancelled: false,
            tentative: false,
            pending: false,
        },
        draft,
        organiser: None,
        attendees: Vec::new(),
        repeat_text: String::new(),
        editable: !invitation,
        deletable: true,
        read_only_reason: String::new(),
        invitation,
        notifies_others,
    }
}

#[test]
fn a_new_event_is_at_the_next_full_hour() {
    let form = new();
    assert_eq!(form.start, TODAY.at(9, 0, 0, 0));
    assert_eq!(form.end, TODAY.at(10, 0, 0, 0));
    assert_eq!(
        form.time(),
        EventTime::Timed {
            start: at("2026-12-29T06:00:00Z"),
            end: at("2026-12-29T07:00:00Z"),
            zone: NAIROBI.into()
        }
    );
    // Late in the evening it still starts on the day asked for.
    let late = Form::new(TODAY, at("2026-12-29T20:40:00Z"), NAIROBI, 1);
    assert_eq!(late.start, TODAY.at(23, 0, 0, 0));
    assert_eq!(late.end, date(2026, 12, 30).at(0, 0, 0, 0));
}

#[test]
fn moving_the_start_keeps_the_length() {
    let mut form = new();
    form.set_end(TODAY.at(11, 30, 0, 0));
    form.set_start(TODAY.at(23, 0, 0, 0));
    assert_eq!(form.end, date(2026, 12, 30).at(1, 30, 0, 0));
    form.set_start(date(2027, 1, 3).at(23, 0, 0, 0));
    assert_eq!(form.end, date(2027, 1, 4).at(1, 30, 0, 0));
}

#[test]
fn moving_the_start_of_all_day_events_keeps_the_number_of_days() {
    let mut form = new();
    form.set_all_day(true);
    form.set_end(plus_days(TODAY, 2).to_datetime(form.end.time()));
    form.set_start(plus_days(TODAY, 10).to_datetime(form.start.time()));
    assert_eq!(
        form.time(),
        EventTime::AllDay {
            first: from_date(date(2027, 1, 8)),
            last: from_date(date(2027, 1, 10))
        }
    );
}

#[test]
fn an_end_before_the_start_is_refused() {
    let mut form = new();
    form.title = "A".into();
    assert_eq!(form.problems(&[1]), Problems::default());
    // Typed: kept, and said to be wrong.
    form.set_end(TODAY.at(1, 0, 0, 0));
    assert!(form.problems(&[1]).end.is_some());
    // The start can be moved to put it right, without losing the end.
    form.set_start(TODAY.at(0, 30, 0, 0));
    assert_eq!(form.end, TODAY.at(1, 0, 0, 0));
    assert_eq!(form.problems(&[1]).end, None);
    // Stepping stops there.
    form.step_end(TODAY.at(0, 30, 0, 0));
    form.step_end(TODAY.at(0, 15, 0, 0));
    assert_eq!(form.end, TODAY.at(0, 30, 0, 0));

    form.set_all_day(true);
    form.set_end(plus_days(TODAY, -1).to_datetime(form.end.time()));
    assert!(form.problems(&[1]).end.is_some());
    // Even so nothing wrong could be sent.
    assert!(matches!(form.time(), EventTime::AllDay { first, last } if first == last));
}

#[test]
fn times_are_shown_in_the_viewers_zone_and_untouched_ones_kept_exactly() {
    let draft = timed("2026-12-29T08:00:00Z", "2026-12-29T09:30:00Z", LONDON);
    let mut form = Form::of(&draft, NAIROBI);
    assert_eq!(form.start, TODAY.at(11, 0, 0, 0));
    form.title = "B".into();
    assert_eq!(form.draft(Some(1), 0).time, draft.time);
    // Setting what is there already changes nothing.
    form.set_start(form.start);
    form.set_end(form.end);
    assert_eq!(form.time(), draft.time);
    // A changed time still belongs to the event's own zone.
    form.set_start(TODAY.at(12, 0, 0, 0));
    assert_eq!(
        form.time(),
        EventTime::Timed {
            start: at("2026-12-29T09:00:00Z"),
            end: at("2026-12-29T10:30:00Z"),
            zone: LONDON.into()
        }
    );
}

#[test]
fn seconds_survive_while_untouched() {
    let draft = timed("2026-12-29T08:00:30Z", "2026-12-29T09:30:45Z", NAIROBI);
    assert_eq!(Form::of(&draft, NAIROBI).time(), draft.time);
}

#[test]
fn a_time_that_happens_twice_stays_the_one_it_was() {
    // 01:30 on the day British clocks go back happens twice; this is the second time.
    let draft = timed("2026-10-25T01:30:00Z", "2026-10-25T02:30:00Z", LONDON);
    let mut form = Form::of(&draft, LONDON);
    form.title = "B".into();
    assert_eq!(form.time(), draft.time);
}

#[test]
fn a_time_the_clocks_skip_moves_on() {
    let mut form = new_in(LONDON);
    form.set_start(date(2027, 3, 28).at(1, 30, 0, 0));
    let EventTime::Timed { start, end, .. } = form.time() else {
        panic!("timed");
    };
    assert_eq!(start, at("2027-03-28T01:30:00Z"));
    assert!(end >= start);
}

#[test]
fn an_unknown_zone_counts_as_utc() {
    let form = new_in("Mars/Olympus");
    assert!(matches!(form.time(), EventTime::Timed { zone, .. } if zone == "UTC"));
}

#[test]
fn weekdays_follow_the_start_unless_more_were_chosen() {
    let mut weekly = new();
    weekly.set_kind(RepeatKind::Weekly);
    assert_eq!(weekly.repeat_days(), [2]);
    let next = plus_days(TODAY, 1).at(9, 0, 0, 0);
    let mut moved = weekly.clone();
    moved.set_start(next);
    assert_eq!(moved.repeat_days(), [3]);

    let mut two = weekly.clone();
    two.toggle_weekday(5);
    assert_eq!(two.repeat_days(), [2, 5]);
    two.set_start(next);
    assert_eq!(two.repeat_days(), [2, 5]);
    // The last day cannot be taken away.
    weekly.toggle_weekday(2);
    assert_eq!(weekly.repeat_days(), [2]);
}

#[test]
fn a_rule_from_elsewhere_is_kept_as_it_was() {
    let mut draft = timed("2026-12-29T08:00:00Z", "2026-12-29T09:00:00Z", NAIROBI);
    draft.repeat = Repeat {
        kind: RepeatKind::Custom,
        interval: 2,
        weekdays: vec![1],
        until: Some(from_date(date(2027, 6, 30))),
    };
    let form = Form::of(&draft, NAIROBI);
    assert_eq!(form.draft(Some(1), 0), draft);
    // Its end is not the form's to judge.
    assert_eq!(form.problems(&[1]).until, None);
}

#[test]
fn the_last_day_of_a_repeat_is_not_before_the_first() {
    let mut form = new();
    form.set_kind(RepeatKind::Daily);
    form.until = Some(plus_days(TODAY, -1));
    assert!(form.problems(&[1]).until.is_some());
    form.set_start(plus_days(TODAY, 3).at(9, 0, 0, 0));
    assert_eq!(form.until, Some(plus_days(TODAY, 3)));
    form.set_kind(RepeatKind::Never);
    assert_eq!(form.until, None);
}

#[test]
fn a_form_needs_a_title_and_a_calendar() {
    let mut form = new();
    form.title = "  ".into();
    form.calendar = 0;
    let problems = form.problems(&[1]);
    assert!(problems.title.is_some() && problems.calendar.is_some());
}

#[test]
fn all_day_and_back_leaves_an_end_after_the_start() {
    let mut form = new();
    form.set_all_day(true);
    assert!(form.reminders.is_empty());
    form.set_start(TODAY.at(23, 30, 0, 0));
    form.set_end(TODAY.at(10, 0, 0, 0));
    form.set_all_day(false);
    assert_eq!(form.end, TODAY.at(23, 59, 0, 0));
}

#[test]
fn dates_are_read_as_people_write_them() {
    let read = |text| parse_date(text, TODAY);
    let sixth = Some(date(2027, 1, 6));
    for text in [
        "Wed 6 Jan 2027",
        "wednesday, 6 january 2027",
        "6 Jan",
        "6th January",
        "Jan 6",
        "Jan 6, 2027",
        "6jan27",
        "2027-01-06",
        "6/1/2027",
        "06.01.27",
        "6/1",
    ] {
        assert_eq!(read(text), sixth, "{text}");
    }
    assert_eq!(read("20 Dec"), Some(date(2026, 12, 20)));
    assert_eq!(read("7"), Some(date(2026, 12, 7)));
    assert_eq!(read("7 sept"), Some(date(2026, 9, 7)));
    for text in [
        "",
        "soon",
        "31 Feb",
        "13/13/2027",
        "6 Jan 207",
        "6 Jan 9999",
        "1 2 3 4",
        "6 Jan Feb",
        "99999999",
    ] {
        assert_eq!(read(text), None, "{text}");
    }
    let mut day = date(2026, 1, 1);
    for _ in 0..366 {
        assert_eq!(parse_date(&date_text(day), TODAY), Some(day));
        day = plus_days(day, 1);
    }
}

#[test]
fn times_are_read_as_people_write_them() {
    for (text, hour, minute) in [
        ("8", 8, 0),
        ("08:30", 8, 30),
        ("8.30", 8, 30),
        ("830", 8, 30),
        ("0830", 8, 30),
        (" 8:30 pm ", 20, 30),
        ("8pm", 20, 0),
        ("12 am", 0, 0),
        ("12:15p", 12, 15),
        ("23:59", 23, 59),
    ] {
        assert_eq!(parse_time(text), Some(time(hour, minute, 0, 0)), "{text}");
    }
    for text in [
        "", "24:00", "8:3", "8:60", "13 pm", "ten", "8:30:10", "12345", "é30", "-1",
    ] {
        assert_eq!(parse_time(text), None, "{text}");
    }
}

#[test]
fn arrows_step_to_the_next_quarter() {
    assert_eq!(stepped(TODAY.at(8, 20, 0, 0), 15), TODAY.at(8, 30, 0, 0));
    assert_eq!(stepped(TODAY.at(8, 20, 0, 0), -15), TODAY.at(8, 15, 0, 0));
    assert_eq!(stepped(TODAY.at(8, 30, 0, 0), -15), TODAY.at(8, 15, 0, 0));
    let next = plus_days(TODAY, 1);
    assert_eq!(stepped(TODAY.at(23, 45, 0, 0), 15), next.at(0, 0, 0, 0));
}

#[test]
fn the_grid_holds_whole_weeks_from_monday() {
    let december = month_grid(TODAY);
    assert_eq!(december.first(), Some(&date(2026, 11, 30)));
    assert_eq!(december.last(), Some(&date(2027, 1, 3)));
    assert_eq!(december.len(), 35);
    assert_eq!(month_grid(date(2027, 2, 10)).len(), 28);
    assert_eq!(month_grid(date(2026, 8, 31)).len(), 42);
}

#[test]
fn reminders_are_said_in_the_largest_whole_unit() {
    assert_eq!(reminder_label(15, false), "15 minutes before");
    assert_eq!(reminder_label(60, false), "1 hour before");
    assert_eq!(reminder_label(2880, false), "2 days before");
    assert_eq!(reminder_label(10080, false), "1 week before");
    assert_eq!(reminder_label(90, false), "90 minutes before");
    assert_eq!(reminder_label(0, false), "At the start");
    assert_eq!(
        reminder_label(DAY_BEFORE_MORNING, true),
        "The day before at 09:00"
    );
    let offered = reminder_choices(false, &[15, 30]);
    assert_eq!(offered.last(), Some(&(30, "30 minutes before".into())));
    assert_eq!(offered.len(), 4);
}

#[test]
fn when_an_event_is() {
    let mut row = detail(false, false, false).row;
    let words = |row: &Occurrence| when_text(row, NAIROBI, TODAY);
    assert_eq!(
        words(&row),
        ("Tuesday 29 December".into(), "11:00 to 12:30".into())
    );
    row.end = at("2027-01-01T06:00:00Z");
    assert_eq!(
        words(&row),
        (
            "Tuesday 29 December, 11:00".into(),
            "to Friday 1 January 2027, 09:00".into()
        )
    );
    row.all_day = true;
    assert_eq!(words(&row).1, "All day");
    row.last_day = from_date(date(2026, 12, 31));
    assert_eq!(words(&row).1, "to Thursday 31 December");
}

#[test]
fn only_https_addresses_become_links() {
    let text = "Join https://meet.example.com/a?b=1, or (https://example.org/x). http://plain.example https://";
    let found: Vec<_> = links(text).into_iter().map(|r| &text[r]).collect();
    assert_eq!(
        found,
        ["https://meet.example.com/a?b=1", "https://example.org/x"]
    );
}

#[test]
fn deleting_says_who_is_told_and_what_goes() {
    let own = delete_question(&detail(false, false, false));
    assert_eq!(own.title, "Delete this event?");
    assert_eq!(
        own.text,
        "It is removed from the calendar on the server too."
    );
    let guests = delete_question(&detail(true, false, true));
    assert!(guests.one_or_all);
    assert_eq!(guests.text, "The people invited get an email.");
    let invitation = delete_question(&detail(true, true, true));
    assert!(!invitation.one_or_all);
    assert_eq!(invitation.title, "Delete all times of this meeting?");
    assert!(invitation.text.contains("organiser may be told"));
}
