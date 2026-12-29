//! The pane in a real, headless window over the demo calendar.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bemail_engine::*;
use gpui_kit::prelude::*;
use gpui_kit::{AnyWindowHandle, Entity, TestAppContext, WindowOptions};
use jiff::civil::Date;

use super::form::Typed;
use super::{Dialog, EventPane, EventPaneEvent, EventStart};
use crate::demo::{DemoService, Options};
use crate::eventform::{date_text, from_date, plus_days, to_date};
use crate::service::AppService as _;
use crate::theme::Theme;

const ZONE: &str = "Africa/Nairobi";
const SAVE: &str = if cfg!(target_os = "macos") {
    "cmd-enter"
} else {
    "ctrl-enter"
};

struct Pane {
    window: AnyWindowHandle,
    pane: Entity<EventPane>,
    service: Arc<DemoService>,
    events: Rc<RefCell<Vec<EventPaneEvent>>>,
}

/// The next occurrence with this title in the demo calendar.
fn find(service: &DemoService, title: &str) -> Occurrence {
    let now = crate::format::now();
    service
        .occurrences(now - 3 * 86_400, now + 14 * 86_400, ZONE)
        .expect("occurrences")
        .into_iter()
        .find(|o| o.title == title)
        .unwrap_or_else(|| panic!("no {title}"))
}

fn titled(service: &DemoService, title: &str) -> Vec<Occurrence> {
    let now = crate::format::now();
    let mut found = service
        .occurrences(now - 40 * 86_400, now + 40 * 86_400, ZONE)
        .expect("occurrences");
    found.retain(|o| o.title == title);
    found
}

fn open(cx: &mut TestAppContext, start: impl FnOnce(&DemoService) -> EventStart) -> Pane {
    cx.executor().allow_parking();
    let service = crate::service::demo(Options::default());
    let start = start(&service);
    let shared = service.clone();
    let task = cx.update(|cx| {
        gpui_kit::init(cx);
        crate::ui::bind_keys(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            // Only an active window tells its fields that they lost the focus.
            window.activate_window();
            let theme = Theme::new(true);
            cx.new(|cx| EventPane::new(shared, theme, start, ZONE.into(), window, cx))
        })
    });
    cx.run_until_parked();
    let (window, pane) = cx.foreground_executor().block_test(task).expect("window");
    let events: Rc<RefCell<Vec<EventPaneEvent>>> = Rc::default();
    let log = events.clone();
    cx.update(|cx| {
        cx.subscribe(&pane, move |_, event: &EventPaneEvent, _| {
            log.borrow_mut().push(*event)
        })
        .detach();
    });
    let pane = Pane {
        window,
        pane,
        service,
        events,
    };
    pane.wait(cx, "content", |p| {
        p.shown.is_some() || p.editor.is_some() || p.error.is_some()
    });
    pane
}

fn show(cx: &mut TestAppContext, title: &str) -> Pane {
    open(cx, |service| {
        let found = find(service, title);
        EventStart::Show {
            event: found.event,
            occurrence: found.occurrence,
        }
    })
}

/// 29 December 2026, 08:20 in Nairobi.
fn new(cx: &mut TestAppContext) -> Pane {
    open(cx, |_| EventStart::New {
        day: CalendarDate {
            year: 2026,
            month: 12,
            day: 29,
        },
        zone_now: 1_798_521_600,
    })
}

impl Pane {
    fn update<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut EventPane, &mut gpui_kit::Window, &mut gpui_kit::Context<EventPane>) -> R,
    ) -> R {
        let pane = self.pane.clone();
        let result = cx
            .update_window(self.window, |_, window, cx| {
                pane.update(cx, |pane, cx| f(pane, window, cx))
            })
            .expect("window");
        cx.run_until_parked();
        result
    }

    fn wait(&self, cx: &mut TestAppContext, what: &str, done: impl Fn(&EventPane) -> bool) {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if self.pane.read_with(cx, |pane, _| done(pane)) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "no {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.window, keys);
        cx.run_until_parked();
    }

    fn text(&self, cx: &mut TestAppContext, text: &str) {
        cx.simulate_input(self.window, text);
        cx.run_until_parked();
    }

    /// Puts the caret in a date, time or number field, as Tab or a click would.
    fn focus(&self, cx: &mut TestAppContext, field: Typed) {
        self.update(cx, |p, window, cx| {
            let input = p.editor.as_ref().expect("form").input(field);
            input.update(cx, |input, cx| input.focus(window, cx));
        });
    }

    /// Replaces what a field holds, from the keyboard.
    fn type_in(&self, cx: &mut TestAppContext, field: Typed, text: &str) {
        self.focus(cx, field);
        self.keys(
            cx,
            if cfg!(target_os = "macos") {
                "cmd-a"
            } else {
                "ctrl-a"
            },
        );
        self.text(cx, text);
    }

    fn value(&self, cx: &mut TestAppContext, field: Typed) -> String {
        self.update(cx, |p, _, cx| {
            let input = p.editor.as_ref().expect("form").input(field);
            input.read(cx).value().to_string()
        })
    }

    fn unsaved(&self, cx: &mut TestAppContext) -> bool {
        self.pane.read_with(cx, |p, cx| p.has_unsaved(cx))
    }

    fn dialog(&self, cx: &mut TestAppContext) -> Option<Dialog> {
        self.pane.read_with(cx, |p, _| p.dialog)
    }

    fn events(&self) -> Vec<EventPaneEvent> {
        self.events.borrow().clone()
    }
}

#[gpui_kit::test]
fn a_new_event_is_typed_and_saved_from_the_keyboard(cx: &mut TestAppContext) {
    let pane = new(cx);
    assert!(!pane.unsaved(cx));
    assert_eq!(pane.value(cx, Typed::StartDay), "Tue 29 Dec 2026");
    assert_eq!(pane.value(cx, Typed::StartTime), "09:00");
    // Nothing typed yet: it says what is missing and goes there.
    pane.keys(cx, SAVE);
    pane.update(cx, |p, _, _| {
        let editor = p.editor.as_ref().expect("form");
        assert_eq!(editor.problems.title, Some("Enter a title"));
    });
    pane.text(cx, "Site visit");
    assert!(pane.unsaved(cx));
    pane.type_in(cx, Typed::StartDay, "6 Jan");
    pane.type_in(cx, Typed::StartTime, "830");
    // Leaving the field reads it, and the end follows.
    pane.focus(cx, Typed::EndTime);
    assert_eq!(pane.value(cx, Typed::StartTime), "08:30");
    assert_eq!(pane.value(cx, Typed::StartDay), "Wed 6 Jan 2027");
    assert_eq!(pane.value(cx, Typed::EndDay), "Wed 6 Jan 2027");
    assert_eq!(pane.value(cx, Typed::EndTime), "09:30");
    // Typed and saved without leaving the field.
    pane.type_in(cx, Typed::EndTime, "4 pm");
    pane.keys(cx, SAVE);
    pane.wait(cx, "save", |p| p.editor.is_none());
    assert_eq!(
        pane.events(),
        [EventPaneEvent::Changed, EventPaneEvent::Closed]
    );
    let saved = pane
        .service
        .occurrences(1_799_193_600, 1_799_280_000, ZONE)
        .expect("occurrences")
        .into_iter()
        .find(|o| o.title == "Site visit")
        .expect("saved");
    // 08:30 to 16:00 in Nairobi.
    assert_eq!(saved.start, 1_799_213_400);
    assert_eq!(saved.end - saved.start, 7 * 3600 + 1800);
    // In the default calendar.
    let calendars = pane.service.calendars().expect("calendars");
    assert!(
        calendars
            .iter()
            .any(|c| c.id == saved.calendar && c.default)
    );
}

#[gpui_kit::test]
fn arrow_keys_step_dates_and_times(cx: &mut TestAppContext) {
    let pane = new(cx);
    pane.focus(cx, Typed::StartTime);
    pane.keys(cx, "up up down up");
    assert_eq!(pane.value(cx, Typed::StartTime), "09:30");
    assert_eq!(pane.value(cx, Typed::EndTime), "10:30");
    pane.focus(cx, Typed::EndDay);
    pane.keys(cx, "up");
    assert_eq!(pane.value(cx, Typed::EndDay), "Wed 30 Dec 2026");
    // Not before the start.
    pane.keys(cx, "down down down");
    assert_eq!(pane.value(cx, Typed::EndDay), "Tue 29 Dec 2026");
    // What was typed counts before the step.
    pane.type_in(cx, Typed::StartTime, "14:10");
    pane.keys(cx, "up");
    assert_eq!(pane.value(cx, Typed::StartTime), "14:15");
}

#[gpui_kit::test]
fn what_makes_no_sense_stays_with_the_reason_beside_it(cx: &mut TestAppContext) {
    let pane = new(cx);
    pane.text(cx, "A");
    pane.type_in(cx, Typed::StartDay, "31 Feb");
    pane.keys(cx, SAVE);
    let error = |pane: &Pane, cx: &mut TestAppContext, field: Typed| {
        pane.update(cx, |p, _, _| {
            p.editor.as_ref().expect("form").error_at(field)
        })
    };
    assert!(error(&pane, cx, Typed::StartDay).is_some());
    assert_eq!(pane.value(cx, Typed::StartDay), "31 Feb");
    pane.type_in(cx, Typed::StartDay, "28 Feb");
    assert_eq!(error(&pane, cx, Typed::StartDay), None);
    pane.type_in(cx, Typed::EndTime, "01:00");
    pane.keys(cx, SAVE);
    assert!(error(&pane, cx, Typed::EndTime).is_some());
    assert!(pane.events().is_empty());
    // A later start than end is put right by moving the start.
    pane.type_in(cx, Typed::StartTime, "00:30");
    pane.keys(cx, SAVE);
    pane.wait(cx, "save", |p| p.editor.is_none());
}

#[gpui_kit::test]
fn a_day_is_picked_from_the_small_month(cx: &mut TestAppContext) {
    let pane = new(cx);
    pane.update(cx, |p, window, cx| {
        p.open_picker(Typed::StartDay, window, cx)
    });
    pane.keys(cx, "down right enter");
    assert_eq!(pane.value(cx, Typed::StartDay), "Wed 6 Jan 2027");
    pane.update(cx, |p, window, cx| {
        p.open_picker(Typed::StartDay, window, cx)
    });
    pane.keys(cx, "pagedown escape");
    pane.update(cx, |p, _, _| {
        assert!(p.editor.as_ref().expect("form").picker.is_none());
    });
    assert_eq!(pane.value(cx, Typed::StartDay), "Wed 6 Jan 2027");
}

#[gpui_kit::test]
fn closing_asks_before_losing_changes(cx: &mut TestAppContext) {
    let pane = new(cx);
    pane.text(cx, "Half an idea");
    pane.keys(cx, "escape");
    assert_eq!(pane.dialog(cx), Some(Dialog::Discard));
    // Escape again keeps editing.
    pane.keys(cx, "escape");
    assert_eq!(pane.dialog(cx), None);
    assert!(pane.unsaved(cx) && pane.events().is_empty());
    pane.text(cx, " more");
    pane.update(cx, |p, window, cx| p.ask_close(window, cx));
    assert_eq!(pane.dialog(cx), Some(Dialog::Discard));
    pane.update(cx, |p, window, cx| {
        p.act(super::view::Act::Discard, window, cx)
    });
    assert_eq!(pane.events(), [EventPaneEvent::Closed]);
}

#[gpui_kit::test]
fn a_new_event_with_nothing_in_it_closes_at_once(cx: &mut TestAppContext) {
    let pane = new(cx);
    // A date typed but not yet read counts as a change.
    pane.type_in(cx, Typed::StartDay, "3");
    assert!(pane.unsaved(cx));
    pane.type_in(cx, Typed::StartDay, "Tue 29 Dec 2026");
    assert!(!pane.unsaved(cx));
    pane.keys(cx, "escape");
    assert_eq!(pane.events(), [EventPaneEvent::Closed]);
}

#[gpui_kit::test]
fn one_of_a_repeating_event_is_changed_alone(cx: &mut TestAppContext) {
    let pane = show(cx, "Rollout review");
    let before = titled(&pane.service, "Rollout review").len();
    pane.update(cx, |p, window, cx| p.edit(window, cx));
    assert_eq!(pane.dialog(cx), Some(Dialog::EditScope));
    pane.update(cx, |p, window, cx| {
        p.act(super::view::Act::Edit(EditScope::This), window, cx)
    });
    pane.keys(cx, "end");
    pane.text(cx, " moved");
    // People are invited: it asks first.
    pane.keys(cx, SAVE);
    assert_eq!(pane.dialog(cx), Some(Dialog::Notify));
    assert!(pane.events().is_empty());
    pane.update(cx, |p, window, cx| {
        p.act(super::view::Act::Save, window, cx)
    });
    pane.wait(cx, "the page again", |p| {
        p.editor.is_none()
            && p.shown
                .as_ref()
                .is_some_and(|s| s.detail.row.title == "Rollout review moved")
    });
    assert_eq!(pane.events(), [EventPaneEvent::Changed]);
    assert_eq!(titled(&pane.service, "Rollout review").len(), before - 1);
}

#[gpui_kit::test]
fn all_of_a_repeating_event_can_be_repeated_differently(cx: &mut TestAppContext) {
    let pane = show(cx, "Rollout review");
    pane.update(cx, |p, window, cx| {
        p.edit_scope(EditScope::All, window, cx);
        p.change(window, cx, |form| form.set_kind(RepeatKind::Daily));
    });
    pane.type_in(cx, Typed::Every, "2");
    pane.keys(cx, SAVE);
    pane.update(cx, |p, window, cx| {
        p.act(super::view::Act::Save, window, cx)
    });
    pane.wait(cx, "the page again", |p| {
        p.editor.is_none()
            && p.shown
                .as_ref()
                .is_some_and(|s| s.detail.repeat_text.starts_with("Every 2 days"))
    });
}

#[gpui_kit::test]
fn saving_without_a_change_tells_nobody(cx: &mut TestAppContext) {
    let pane = show(cx, "Rollout review");
    pane.update(cx, |p, window, cx| p.edit_scope(EditScope::All, window, cx));
    assert!(!pane.unsaved(cx));
    pane.keys(cx, SAVE);
    assert_eq!(pane.dialog(cx), None);
    pane.wait(cx, "the page", |p| p.editor.is_none());
    assert!(pane.events().is_empty());
}

#[gpui_kit::test]
fn deleting_asks_first(cx: &mut TestAppContext) {
    let pane = show(cx, "Team stand-up");
    let before = titled(&pane.service, "Team stand-up").len();
    pane.update(cx, |p, window, cx| p.ask(Dialog::Delete, window, cx));
    pane.keys(cx, "escape");
    assert_eq!(pane.dialog(cx), None);
    assert_eq!(titled(&pane.service, "Team stand-up").len(), before);
    pane.update(cx, |p, window, cx| {
        p.ask(Dialog::Delete, window, cx);
        p.act(super::view::Act::Delete(EditScope::This), window, cx);
    });
    pane.wait(cx, "deletion", |p| !p.busy);
    assert_eq!(
        pane.events(),
        [EventPaneEvent::Changed, EventPaneEvent::Closed]
    );
    assert_eq!(titled(&pane.service, "Team stand-up").len(), before - 1);
}

#[gpui_kit::test]
fn an_invitation_can_be_read_but_not_edited(cx: &mut TestAppContext) {
    let pane = show(cx, "Design workshop");
    pane.update(cx, |p, window, cx| {
        p.edit(window, cx);
        assert!(p.editor.is_none() && p.dialog.is_none());
        let detail = &p.shown.as_ref().expect("page").detail;
        assert!(detail.deletable && !detail.read_only_reason.is_empty());
    });
}

#[gpui_kit::test]
fn an_event_deleted_elsewhere_closes(cx: &mut TestAppContext) {
    let pane = show(cx, "Vendor call");
    let (event, occurrence) = pane.update(cx, |p, _, _| p.event().expect("event"));
    pane.service
        .delete_event(event, occurrence, EditScope::All)
        .expect("delete");
    pane.update(cx, |p, _, cx| p.refresh(cx));
    pane.wait(cx, "closing", |p| p.shown.is_some());
    let start = Instant::now();
    while pane.events().is_empty() {
        cx.run_until_parked();
        assert!(start.elapsed() < Duration::from_secs(10), "not closed");
    }
    assert_eq!(pane.events(), [EventPaneEvent::Closed]);
}

#[gpui_kit::test]
fn only_the_changed_time_of_an_event_moves(cx: &mut TestAppContext) {
    let pane = show(cx, "Vendor call");
    let row = find(&pane.service, "Vendor call");
    let day: Date = to_date(row.first_day);
    pane.update(cx, |p, window, cx| p.edit(window, cx));
    assert_eq!(pane.value(cx, Typed::StartDay), date_text(day));
    pane.focus(cx, Typed::StartDay);
    pane.keys(cx, "up");
    pane.keys(cx, SAVE);
    pane.wait(cx, "save", |p| p.editor.is_none() && !p.busy);
    let moved = find(&pane.service, "Vendor call");
    assert_eq!(moved.first_day, from_date(plus_days(day, 1)));
    assert_eq!(moved.start - row.start, 86_400);
    assert_eq!(moved.end - moved.start, row.end - row.start);
}

#[gpui_kit::test]
fn tab_leaves_the_notes(cx: &mut TestAppContext) {
    let pane = new(cx);
    pane.update(cx, |p, window, cx| {
        let notes = p.editor.as_ref().expect("form").notes.input.clone();
        notes.update(cx, |notes, cx| notes.focus(window, cx));
    });
    pane.text(cx, "a");
    pane.keys(cx, "tab");
    pane.text(cx, "b");
    pane.update(cx, |p, _, cx| {
        let notes = &p.editor.as_ref().expect("form").notes.input;
        assert_eq!(notes.read(cx).value().as_ref(), "a");
    });
}
