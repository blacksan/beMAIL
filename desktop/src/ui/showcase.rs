//! Goes straight to a part of the app with the demo's data: `--show`, for pictures, and
//! the smoke test.

use std::time::Duration;

use gpui_kit::{Context, Window};

use super::Mail;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Calendar,
    Week,
    Event,
    /// The form for a new event.
    EventForm,
    /// The calendars in Settings.
    Calendars,
}

impl Part {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "calendar" => Self::Calendar,
            "week" => Self::Week,
            "event" => Self::Event,
            "event-form" => Self::EventForm,
            "calendars" => Self::Calendars,
            _ => return None,
        })
    }
}

/// The demo's event with a bit of everything: it repeats, has guests, notes and a reminder.
const EVENT: &str = "Rollout review";

impl Mail {
    pub fn show_part(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        if part == Part::Calendars {
            self.show_calendar_settings(window, cx);
            return;
        }
        self.show_calendar(window, cx);
        let Some(calendar) = self.calendar.clone() else {
            return;
        };
        let service = self.service.clone();
        cx.spawn_in(window, async move |_, cx| {
            // Until the calendar has been read there is nothing to open.
            for _ in 0..500 {
                if calendar.read_with(cx, |calendar, _| calendar.is_loaded()) {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(20))
                    .await;
            }
            calendar
                .update_in(cx, |calendar, window, cx| match part {
                    Part::Week => calendar.set_week(true, cx),
                    Part::EventForm => calendar.new_event(calendar.chosen(), window, cx),
                    Part::Event => {
                        let now = crate::format::now();
                        // In memory, so asking here holds nothing up.
                        let events = service
                            .occurrences(now - 86_400, now + 14 * 86_400, "UTC")
                            .unwrap_or_default();
                        if let Some(event) = events.iter().find(|o| o.title == EVENT) {
                            calendar.open(event.event, event.occurrence, window, cx);
                        }
                    }
                    Part::Calendar | Part::Calendars => {}
                })
                .ok();
        })
        .detach();
    }
}
