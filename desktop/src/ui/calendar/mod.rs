//! The calendar: a month or a week of it, the agenda, and one event at a time on the right.
//! All reading and saving runs off the UI thread; a generation number drops late answers.

mod agenda;
mod dialog;
mod month;
#[cfg(test)]
mod tests;
mod week;

use std::sync::Arc;
use std::time::Duration;

use bemail_engine::{AccountId, CalendarConflict, EditScope, EventId, Timestamp};
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    KeyBinding, Pixels, ScrollHandle, Size, Stateful, Subscription, Transformation, Window,
    actions, canvas, div, percentage, px, size,
};
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;

use super::event::{EventPane, EventPaneEvent, EventStart};
use super::widgets::{Kind, SEMIBOLD, bar, chip, disc, icon_button, pill, round};
use super::{CheckMail, Escape};
use crate::calendar_view::{self as view, Content, Loaded, Range, plus};
use crate::icons::icon;
use crate::service::{self, Service};
use crate::theme::Theme;

/// How long the refresh button turns at least, and how long it waits at most.
const MIN_REFRESH: Duration = Duration::from_millis(600);
const MAX_REFRESH: Duration = Duration::from_secs(5);
/// How often the line at "now", and with it "today", is looked at.
const TICK: Duration = Duration::from_secs(20);

const GAP: f32 = 16.;
const AGENDA_WIDTH: f32 = 340.;
const PANE_WIDTH: f32 = 420.;
/// Room that event titles in the day cells, or a week of hours, need.
const GRID_WIDTH: f32 = 560.;
/// Room that the small grid and the agenda need beside an event.
const COLUMN_WIDTH: f32 = 340.;

actions!(
    calendar,
    [
        PreviousDay,
        NextDay,
        PreviousWeek,
        NextWeek,
        PreviousMonth,
        NextMonth,
        GoToday,
        NewEvent
    ]
);

pub fn bind_keys(cx: &mut App) {
    // The event on the right and the dialogs keep these keys for themselves.
    let days = Some("Calendar && !CalendarEvent && !Menu && !Input");
    cx.bind_keys([
        KeyBinding::new("left", PreviousDay, days),
        KeyBinding::new("right", NextDay, days),
        KeyBinding::new("up", PreviousWeek, days),
        KeyBinding::new("down", NextWeek, days),
        KeyBinding::new("pageup", PreviousMonth, days),
        KeyBinding::new("pagedown", NextMonth, days),
        KeyBinding::new("t", GoToday, days),
        KeyBinding::new("n", NewEvent, days),
    ]);
}

/// For the list of shortcuts in Settings.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("arrow keys", "Another day (in the calendar)"),
    ("page up / down", "Another month"),
    ("t", "Today"),
    ("n", "New event"),
];

/// What only the main window can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarScreenEvent {
    /// Show the calendars of the accounts: on, off, colours and addresses.
    Calendars,
    /// Let the user enter this account's password again.
    UpdatePassword(AccountId),
    /// The changes that kept the window open have been given up.
    Leave,
}

/// What to do with the right side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Show(EventId, i64),
    New(Date),
    Close,
    /// The window closes too.
    Leave,
}

enum Ask {
    /// The open event has changes that are not saved.
    Discard(Next),
    Conflict(CalendarConflict),
    /// One or all, for putting back the user's version.
    Scope(CalendarConflict),
}

struct Pane {
    view: Entity<EventPane>,
    showing: Option<(EventId, i64)>,
    _events: Subscription,
}

pub struct CalendarScreen {
    service: Service,
    theme: Theme,
    zone_name: String,
    zone: TimeZone,
    first: Weekday,
    now: Timestamp,
    today: Date,
    chosen: Date,
    week: bool,
    /// Days of agenda shown.
    span: i64,
    loaded: Option<Arc<Loaded>>,
    /// The newest reading; older ones that come in late are dropped.
    generation: u64,
    reading: Option<Range>,
    error: Option<String>,
    refreshing: bool,
    pane: Option<Pane>,
    ask: Option<Ask>,
    focus: FocusHandle,
    pane_focus: FocusHandle,
    dialog_focus: FocusHandle,
    /// As last laid out: the whole screen, and the weeks of the big month grid.
    size: Option<Size<Pixels>>,
    grid: Size<Pixels>,
    hours: ScrollHandle,
    /// Scroll the hours to the morning when a week is next drawn.
    to_morning: bool,
    agenda: ScrollHandle,
}

impl EventEmitter<CalendarScreenEvent> for CalendarScreen {}

impl Focusable for CalendarScreen {
    /// Focus this when the screen is shown, so its keys work.
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// How the screen is divided, by its width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// The big grid, and the agenda or an event beside it.
    Wide,
    /// The small grid above the agenda, with an event beside them if there is room.
    Narrow { pane_beside: bool },
}

fn shape(width: f32) -> Shape {
    if width >= GRID_WIDTH + GAP + AGENDA_WIDTH {
        Shape::Wide
    } else {
        Shape::Narrow {
            pane_beside: width >= COLUMN_WIDTH + GAP + PANE_WIDTH,
        }
    }
}

impl CalendarScreen {
    pub fn new(
        service: Service,
        theme: Theme,
        zone: String,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let now = crate::format::now();
        let time_zone = TimeZone::get(&zone).unwrap_or(TimeZone::UTC);
        let today = view::zoned(now, &time_zone).date();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut this = Self {
            service,
            theme,
            zone_name: zone,
            zone: time_zone,
            first: view::first_weekday(),
            now,
            today,
            chosen: today,
            week: false,
            span: view::SPAN,
            loaded: None,
            generation: 0,
            reading: None,
            error: None,
            refreshing: false,
            pane: None,
            ask: None,
            focus: cx.focus_handle(),
            pane_focus: cx.focus_handle(),
            dialog_focus: cx.focus_handle(),
            size: None,
            grid: Size::default(),
            hours: ScrollHandle::new(),
            to_morning: true,
            agenda: ScrollHandle::new(),
        };
        this.read(cx);
        this.look_on_servers(cx);
        this
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        if let Some(pane) = &self.pane {
            pane.view.update(cx, |view, cx| view.set_theme(theme, cx));
        }
        cx.notify();
    }

    /// Reads everything again, as after `Event::CalendarChanged`.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(pane) = &self.pane {
            pane.view.update(cx, |view, cx| view.refresh(cx));
        }
        self.read(cx);
    }

    /// Whether the calendar has been read once.
    pub fn is_loaded(&self) -> bool {
        self.loaded.is_some()
    }

    pub fn chosen(&self) -> Date {
        self.chosen
    }

    /// The event or form on the right.
    pub fn pane(&self) -> Option<&Entity<EventPane>> {
        self.pane.as_ref().map(|pane| &pane.view)
    }

    /// Shows an event and its day, as from a reminder.
    pub fn open(
        &mut self,
        event: EventId,
        occurrence: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.go(Next::Show(event, occurrence), window, cx);
        let zone = self.zone_name.clone();
        let task = service::disk(&self.service, cx, move |s| {
            s.event_detail(event, occurrence, &zone)
        });
        cx.spawn(async move |this, cx| {
            // If it is gone, the event's own view says so.
            if let Ok(detail) = task.await {
                this.update(cx, |this, cx| {
                    this.choose_quietly(view::date(detail.row.first_day), cx)
                })
                .ok();
            }
        })
        .detach();
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.now = crate::format::now();
        self.today = view::zoned(self.now, &self.zone).date();
        cx.notify();
    }

    // ---- reading ----

    /// Reads what the screen needs, with a margin around it.
    fn read(&mut self, cx: &mut Context<Self>) {
        let range = Range::needed(self.chosen, self.span, self.first).widened();
        self.generation += 1;
        self.reading = Some(range);
        let generation = self.generation;
        let (zone_name, zone) = (self.zone_name.clone(), self.zone.clone());
        let task = service::disk(&self.service, cx, move |s| {
            Loaded::read(s, range, &zone_name, &zone)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                this.reading = None;
                match result {
                    Ok(loaded) => this.loaded = Some(Arc::new(loaded)),
                    // What was on screen stays.
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Reads only if the days on screen are neither here nor on their way.
    fn read_if_needed(&mut self, cx: &mut Context<Self>) {
        let needed = Range::needed(self.chosen, self.span, self.first);
        let have = self
            .reading
            .or(self.loaded.as_ref().map(|loaded| loaded.range));
        if !have.is_some_and(|range| range.holds(needed)) {
            self.read(cx);
        }
    }

    /// Opening the calendar looks for news on the servers. Any trouble shows in the
    /// accounts' states.
    fn look_on_servers(&mut self, cx: &mut Context<Self>) {
        let service = self.service.clone();
        cx.spawn(async move |this, cx| {
            let _ = service::network(service, cx, |s| s.refresh_calendars(MAX_REFRESH)).await;
            this.update(cx, |this, cx| this.read(cx)).ok();
        })
        .detach();
    }

    /// The refresh button.
    fn check(&mut self, cx: &mut Context<Self>) {
        if self.refreshing {
            return;
        }
        self.refreshing = true;
        self.error = None;
        cx.notify();
        let service = self.service.clone();
        let shortest = cx.background_executor().timer(MIN_REFRESH);
        cx.spawn(async move |this, cx| {
            let result = service::network(service, cx, |s| s.refresh_calendars(MAX_REFRESH))
                .await
                .and_then(|r| r);
            shortest.await;
            this.update(cx, |this, cx| {
                this.refreshing = false;
                if let Err(error) = result {
                    this.error = Some(error.to_string());
                }
                this.read(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ---- moving about ----

    fn choose_quietly(&mut self, day: Date, cx: &mut Context<Self>) {
        if day != self.chosen {
            self.chosen = day;
            self.span = view::SPAN;
            self.agenda.set_offset(Default::default());
            self.read_if_needed(cx);
        }
        cx.notify();
    }

    /// Goes to a day. An event that was only being looked at makes room for its agenda.
    fn choose(&mut self, day: Date, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane.is_some() && !self.unsaved(cx) {
            self.show(Next::Close, window, cx);
        }
        self.choose_quietly(day, cx);
    }

    fn move_days(&mut self, days: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.choose(plus(self.chosen, days), window, cx);
    }

    fn move_months(&mut self, by: i32, window: &mut Window, cx: &mut Context<Self>) {
        self.choose(view::step_month(self.chosen, by, self.today), window, cx);
    }

    /// The arrows in the header.
    fn page(&mut self, by: i32, window: &mut Window, cx: &mut Context<Self>) {
        if self.week {
            self.move_days(i64::from(by) * 7, window, cx);
        } else {
            self.move_months(by, window, cx);
        }
    }

    fn go_today(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tick(cx);
        self.choose(self.today, window, cx);
    }

    pub fn set_week(&mut self, week: bool, cx: &mut Context<Self>) {
        self.to_morning |= week && !self.week;
        self.week = week;
        cx.notify();
    }

    fn show_later(&mut self, cx: &mut Context<Self>) {
        self.span += view::SPAN;
        self.read_if_needed(cx);
        cx.notify();
    }

    // ---- the event on the right ----

    /// Whether an event has changes that closing the window would lose.
    pub fn unsaved(&self, cx: &App) -> bool {
        self.pane
            .as_ref()
            .is_some_and(|pane| pane.view.read(cx).has_unsaved(cx))
    }

    /// Changes the right side, after asking if that would lose something.
    fn go(&mut self, next: Next, window: &mut Window, cx: &mut Context<Self>) {
        let showing = self.pane.as_ref().and_then(|pane| pane.showing);
        if let Next::Show(event, occurrence) = next
            && showing == Some((event, occurrence))
        {
            return;
        }
        if self.unsaved(cx) {
            self.ask(Ask::Discard(next), window, cx);
        } else {
            self.show(next, window, cx);
        }
    }

    /// The window is asked to close: asks about the changes, then says [`CalendarScreenEvent::Leave`].
    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Next::Leave, window, cx);
    }

    fn show(&mut self, next: Next, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let (start, showing) = match next {
            Next::Close => {
                self.pane = None;
                window.focus(&self.focus, cx);
                return;
            }
            Next::Leave => {
                self.pane = None;
                cx.emit(CalendarScreenEvent::Leave);
                return;
            }
            Next::Show(event, occurrence) => (
                EventStart::Show { event, occurrence },
                Some((event, occurrence)),
            ),
            Next::New(day) => {
                if !self.loaded.as_ref().is_some_and(|l| l.can_create()) {
                    return;
                }
                let start = EventStart::New {
                    day: view::calendar_date(day),
                    zone_now: crate::format::now(),
                };
                (start, None)
            }
        };
        // What had the focus may be about to go. The new view can take it from here.
        window.focus(&self.focus, cx);
        let (service, theme, zone) = (self.service.clone(), self.theme, self.zone_name.clone());
        let pane = cx.new(|cx| EventPane::new(service, theme, start, zone, window, cx));
        let events = cx.subscribe_in(&pane, window, |this, pane, event, window, cx| {
            if this.pane.as_ref().is_none_or(|open| open.view != *pane) {
                return;
            }
            match event {
                EventPaneEvent::Closed => this.show(Next::Close, window, cx),
                EventPaneEvent::Changed => this.read(cx),
            }
        });
        self.pane = Some(Pane {
            view: pane,
            showing,
            _events: events,
        });
    }

    pub fn new_event(&mut self, day: Date, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_quietly(day, cx);
        self.go(Next::New(day), window, cx);
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ask.is_some() {
            self.close_dialog(window, cx);
        } else if self.pane.is_some() {
            self.go(Next::Close, window, cx);
        } else {
            cx.propagate();
        }
    }

    // ---- conflicts ----

    fn settle(
        &mut self,
        conflict: CalendarConflict,
        mine: Option<EditScope>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_dialog(window, cx);
        let task = service::disk(&self.service, cx, move |s| {
            if let Some(scope) = mine {
                match (conflict.mine, conflict.event) {
                    (Some(draft), _) => drop(s.save_event(draft, scope)?),
                    (None, Some(event)) => s.delete_event(event, 0, EditScope::All)?,
                    (None, None) => {}
                }
            }
            s.dismiss_calendar_conflict(conflict.id)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if let Err(error) = result {
                    this.error = Some(error.to_string());
                }
                this.read(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ---- drawing ----

    /// Notes the size of a part of the screen, and draws again if it changed.
    fn measure(
        &self,
        cx: &mut Context<Self>,
        set: fn(&mut Self, Size<Pixels>) -> bool,
    ) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            move |bounds, window, cx| {
                let changed = this
                    .update(cx, |this, _| set(this, bounds.size))
                    .unwrap_or(false);
                if changed {
                    let this = this.clone();
                    window.defer(cx, move |_, cx| {
                        this.update(cx, |_, cx| cx.notify()).ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn header(&self, tight: bool, events: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let week = self.week;
        let steps = if week {
            ("Previous week", "Next week")
        } else {
            ("Previous month", "Next month")
        };
        let arrow = |id, label, turn: f32| {
            let half = Transformation::rotate(percentage(turn));
            round(&t, id, label, 42., t.bg)
                .child(icon("line-chevron", 22., t.ink).with_transformation(half))
        };
        let new_event = self.loaded.as_ref().is_some_and(|l| l.can_create());
        bar(&t)
            .h(px(64.))
            .px(px(11.))
            .when(!tight, |d| d.child(disc("calendar", t.pri, 42.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(6.))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(19.))
                            .font_weight(SEMIBOLD)
                            .child(view::month_title(self.chosen)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.))
                            .text_color(t.mut_)
                            .child(view::chosen_subtitle(self.chosen)),
                    ),
            )
            .when(events, |d| {
                d.child(
                    arrow("calendar-previous", steps.0, 0.5)
                        .on_click(cx.listener(|this, _, window, cx| this.page(-1, window, cx))),
                )
                .child(
                    arrow("calendar-next", steps.1, 0.)
                        .on_click(cx.listener(|this, _, window, cx| this.page(1, window, cx))),
                )
                .child(
                    chip(&t, "calendar-today", "Today", false)
                        .on_click(cx.listener(|this, _, window, cx| this.go_today(window, cx))),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(4.))
                        .child(
                            chip(&t, "calendar-month", "Month", !week)
                                .on_click(cx.listener(|this, _, _, cx| this.set_week(false, cx))),
                        )
                        .child(
                            chip(&t, "calendar-week", "Week", week)
                                .on_click(cx.listener(|this, _, _, cx| this.set_week(true, cx))),
                        ),
                )
            })
            .child(self.refresh_button(cx))
            .when(events && new_event, |d| {
                let start = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.new_event(this.chosen, window, cx)
                };
                d.child(if tight {
                    icon_button(&t, "calendar-new", "New event", "add", 42., t.pri, t.onpri)
                        .on_click(cx.listener(move |this, _, window, cx| start(this, window, cx)))
                } else {
                    pill(&t, "calendar-new", "New event", Some("add"), Kind::Primary)
                        .h(px(42.))
                        .on_click(cx.listener(move |this, _, window, cx| start(this, window, cx)))
                })
            })
    }

    fn refresh_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let (label, colour) = if self.refreshing {
            ("Checking the calendar", t.pri)
        } else {
            ("Check the calendar now", t.ink)
        };
        // Only the picture moves: the button has to stay the same one to keep the focus.
        let picture = icon("sync", 24., colour);
        let picture = if self.refreshing {
            picture
                .with_animation(
                    "calendar-refreshing",
                    Animation::new(Duration::from_millis(900)).repeat(),
                    |icon, turn| icon.with_transformation(Transformation::rotate(percentage(turn))),
                )
                .into_any_element()
        } else {
            picture.into_any_element()
        };
        round(&t, "calendar-refresh", label, 42., t.bg)
            .child(picture)
            .on_click(cx.listener(|this, _, _, cx| this.check(cx)))
    }

    fn body(&self, shape: Shape, loaded: &Arc<Loaded>, cx: &mut Context<Self>) -> Div {
        let row = div().flex_1().min_h_0().flex().gap(px(GAP));
        let column = || div().flex_1().min_w_0().min_h_0().flex().flex_col();
        let pane = self.pane.as_ref().map(|pane| pane.view.clone());
        let side = |width: f32| div().w(px(width)).flex_none().min_h_0().flex().flex_col();
        let event = |d: Div| {
            d.key_context("CalendarEvent")
                .track_focus(&self.pane_focus)
                .children(pane.clone())
        };
        let main = column();
        match shape {
            Shape::Wide => {
                let main = main.child(if self.week {
                    self.week_view(loaded, cx)
                } else {
                    self.month_grid(loaded, cx)
                });
                row.child(main).child(match &pane {
                    Some(_) => event(side(PANE_WIDTH)),
                    None => side(AGENDA_WIDTH).child(self.agenda(loaded, false, cx)),
                })
            }
            Shape::Narrow { pane_beside } => match &pane {
                Some(_) if !pane_beside => row.child(event(column())),
                None if self.week && pane_beside => row.child(
                    main.gap(px(10.))
                        .children(self.notices(loaded, cx))
                        .child(self.week_view(loaded, cx)),
                ),
                _ => row
                    .child(main.child(self.agenda(loaded, true, cx)))
                    .when(pane.is_some(), |d| d.child(event(side(PANE_WIDTH)))),
            },
        }
    }
}

/// The shortcuts for messages must not reach the mail that is out of sight.
fn keep_from_mail(d: Div) -> Div {
    use super::*;
    d.on_action(|_: &Delete, _, _| {})
        .on_action(|_: &Archive, _, _| {})
        .on_action(|_: &Spam, _, _| {})
        .on_action(|_: &MoveMessage, _, _| {})
        .on_action(|_: &ToggleRead, _, _| {})
        .on_action(|_: &ToggleStar, _, _| {})
        .on_action(|_: &Reply, _, _| {})
        .on_action(|_: &ReplyAll, _, _| {})
        .on_action(|_: &Forward, _, _| {})
        .on_action(|_: &UndoLast, _, _| {})
        .on_action(|_: &SelectPrevious, _, _| {})
        .on_action(|_: &SelectNext, _, _| {})
        .on_action(|_: &ExtendPrevious, _, _| {})
        .on_action(|_: &ExtendNext, _, _| {})
        .on_action(|_: &SelectEvery, _, _| {})
}

impl Render for CalendarScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Until the first layout, guess at what the sidebar leaves.
        let width = self
            .size
            .unwrap_or_else(|| window.viewport_size() - size(px(290.), px(0.)))
            .width;
        let shape = shape(f32::from(width));
        let loaded = self.loaded.clone();
        let content = loaded.as_ref().map(|l| l.content());
        let events = content == Some(Content::Events);
        if events && self.week && std::mem::take(&mut self.to_morning) {
            self.scroll_to_morning(loaded.as_deref());
        }
        let body = match (&loaded, content) {
            (Some(loaded), Some(Content::Events)) => self.body(shape, loaded, cx),
            (_, Some(content)) => self.no_calendar(content, cx),
            _ => div().flex_1(),
        };
        div()
            .track_focus(&self.focus)
            .key_context("Calendar")
            .on_action(cx.listener(|this, _: &PreviousDay, w, cx| this.move_days(-1, w, cx)))
            .on_action(cx.listener(|this, _: &NextDay, w, cx| this.move_days(1, w, cx)))
            .on_action(cx.listener(|this, _: &PreviousWeek, w, cx| this.move_days(-7, w, cx)))
            .on_action(cx.listener(|this, _: &NextWeek, w, cx| this.move_days(7, w, cx)))
            .on_action(cx.listener(|this, _: &PreviousMonth, w, cx| this.move_months(-1, w, cx)))
            .on_action(cx.listener(|this, _: &NextMonth, w, cx| this.move_months(1, w, cx)))
            .on_action(cx.listener(|this, _: &GoToday, w, cx| this.go_today(w, cx)))
            .on_action(cx.listener(|this, _: &NewEvent, w, cx| this.new_event(this.chosen, w, cx)))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.escape(window, cx)))
            .on_action(cx.listener(|this, _: &CheckMail, _, cx| {
                this.check(cx);
                cx.propagate();
            }))
            .map(keep_from_mail)
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(self.measure(cx, |this, size| {
                let old = this.size.replace(size).map(|s| s.width);
                old != Some(size.width)
            }))
            .child(self.header(shape != Shape::Wide, events, cx))
            .children(self.error_line(cx))
            .child(body)
            .children(self.dialog(window, cx))
    }
}
