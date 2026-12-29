//! Rings the calendar's reminders while the app runs: a system notification, and a line in
//! the window as well, since no system says whether its notification was seen.

use std::time::Duration;

use bemail_engine::{EventId, Reminder, Timestamp};
use gpui_kit::{Context, Window};

use super::Mail;
use super::overlay::Toast;
use crate::reminders::{self, AHEAD, MISSED, REREAD};
use crate::service;

/// Short, and against the wall clock: a longer timer would be late after the computer slept.
const TICK: Duration = Duration::from_secs(15);
const TOAST: Duration = Duration::from_secs(60);

/// Clicks on the system's notifications: an event and its occurrence.
pub struct Clicks {
    sender: async_channel::Sender<(EventId, i64)>,
    receiver: async_channel::Receiver<(EventId, i64)>,
}

impl Default for Clicks {
    fn default() -> Self {
        let (sender, receiver) = async_channel::unbounded();
        Self { sender, receiver }
    }
}

/// What was last read from the calendar.
#[derive(Default)]
pub struct Reminding {
    pub rung: reminders::Rung,
    list: Vec<Reminder>,
    read: Timestamp,
    generation: u64,
}

impl Reminding {
    pub fn new(rung: reminders::Rung) -> Self {
        Self {
            rung,
            ..Self::default()
        }
    }
}

impl Mail {
    pub(super) fn start_reminders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_reminders(cx);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let ticked = this.update(cx, |this, cx| {
                    let now = crate::format::now();
                    if (now - this.reminding.read).abs() >= REREAD {
                        this.read_reminders(cx);
                    } else {
                        this.ring(now, cx);
                    }
                });
                if ticked.is_err() {
                    break;
                }
            }
        })
        .detach();
        // A notification was clicked.
        let clicks = self.clicks.receiver.clone();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok((event, occurrence)) = clicks.recv().await {
                let opened = this.update_in(cx, |this, window, cx| {
                    cx.activate(true);
                    window.activate_window();
                    this.toast = None;
                    this.open_event(event, occurrence, window, cx);
                });
                if opened.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Reads what is due soon, then rings what is due now.
    pub fn read_reminders(&mut self, cx: &mut Context<Self>) {
        self.reminding.generation += 1;
        let generation = self.reminding.generation;
        let now = crate::format::now();
        self.reminding.read = now;
        let zone = super::zone_name();
        let task = service::disk(&self.service, cx, move |s| {
            s.event_reminders(now - MISSED, now + AHEAD, &zone)
        });
        cx.spawn(async move |this, cx| {
            // After an error the old list stays until the next reading.
            let Ok(list) = task.await else {
                return;
            };
            this.update(cx, |this, cx| {
                if generation == this.reminding.generation {
                    this.reminding.list = list;
                    this.ring(crate::format::now(), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn ring(&mut self, now: Timestamp, cx: &mut Context<Self>) {
        // Off, they still count as rung: turning this on must not bring up old ones.
        let due = self.reminding.rung.take_due(&self.reminding.list, now);
        let Some(first) = due.first() else {
            return;
        };
        let zone = jiff::tz::TimeZone::system();
        let rings: Vec<(Reminder, String)> = due
            .iter()
            .map(|r| (r.clone(), reminders::text(r, now, &zone)))
            .collect();
        let on = self.settings.reminders;
        if on {
            let line = match rings.as_slice() {
                [(reminder, text)] => format!("{}: {text}", reminders::title(reminder)),
                many => {
                    let names: Vec<&str> = many.iter().map(|(r, _)| reminders::title(r)).collect();
                    format!("{} reminders: {}", many.len(), names.join(", "))
                }
            };
            let mut toast = Toast::info(line).with_event(first.event, first.occurrence);
            toast.lasts = TOAST;
            self.show_toast(toast, cx);
        }
        let external = self.external;
        let save = self.reminding.rung.to_save();
        let clicked = self.clicks.sender.clone();
        cx.background_executor()
            .spawn(async move {
                // Written down first: rather one lost in a crash than one rung twice.
                if let Some((path, text)) = save
                    && let Err(error) = reminders::save(&path, &text)
                {
                    eprintln!("could not note a reminder as rung: {error}");
                }
                if on && external {
                    for (reminder, text) in rings {
                        crate::platform::remind(
                            reminders::title(&reminder),
                            &text,
                            (reminder.event, reminder.occurrence),
                            clicked.clone(),
                        );
                    }
                }
            })
            .detach();
    }

    /// From a reminder: the calendar, with this event open.
    pub fn open_event(
        &mut self,
        event: EventId,
        occurrence: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlay = None;
        self.show_calendar(window, cx);
        if let Some(calendar) = self.calendar.clone() {
            calendar.update(cx, |calendar, cx| {
                calendar.open(event, occurrence, window, cx)
            });
        }
    }
}
