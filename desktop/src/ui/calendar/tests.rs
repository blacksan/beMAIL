//! The calendar screen in a window of its own, headless, over the demo service.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bemail_engine::{MailService as _, Occurrence};
use gpui_kit::{
    AnyWindowHandle, Bounds, KeyDownEvent, KeyUpEvent, Keystroke, MouseButton, MouseDownEvent,
    MouseUpEvent, Point, TestAppContext, VisualTestContext, WindowBounds, WindowOptions, point,
};
use jiff::ToSpan as _;

use super::*;
use crate::calendar_view::week_start;
use crate::demo::{DemoService, Options};
use crate::service::AppService as _;

const WIDE: f32 = 1150.;
const HEIGHT: f32 = 800.;

struct Test {
    window: AnyWindowHandle,
    screen: Entity<CalendarScreen>,
    service: Arc<DemoService>,
    told: Rc<RefCell<Vec<CalendarScreenEvent>>>,
}

fn open(cx: &mut TestAppContext, options: Options, width: f32) -> Test {
    cx.executor().allow_parking();
    let service = crate::service::demo(options);
    let shared: Service = service.clone();
    let told = Rc::new(RefCell::new(Vec::new()));
    let heard = told.clone();
    let task = cx.update(|cx| {
        gpui_kit::init(cx);
        crate::ui::bind_keys(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                Point::default(),
                size(px(width), px(HEIGHT)),
            ))),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| {
                let zone = TimeZone::system().iana_name().unwrap_or("UTC").to_string();
                let screen = CalendarScreen::new(shared, Theme::new(true), zone, window, cx);
                window.focus(&screen.focus, cx);
                cx.subscribe_self(move |_, event, _| heard.borrow_mut().push(event.clone()))
                    .detach();
                screen
            })
        })
    });
    cx.run_until_parked();
    let (window, screen) = cx.foreground_executor().block_test(task).expect("window");
    let test = Test {
        window,
        screen,
        service,
        told,
    };
    test.wait(cx, "events", |s, _| s.loaded.is_some());
    test
}

impl Test {
    fn update<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut CalendarScreen, &mut Window, &mut Context<CalendarScreen>) -> R,
    ) -> R {
        let screen = self.screen.clone();
        let result = cx
            .update_window(self.window, |_, window, cx| {
                screen.update(cx, |screen, cx| f(screen, window, cx))
            })
            .expect("window");
        cx.run_until_parked();
        result
    }

    fn wait(
        &self,
        cx: &mut TestAppContext,
        what: &str,
        done: impl Fn(&CalendarScreen, &App) -> bool,
    ) {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if self.screen.read_with(cx, |screen, cx| done(screen, cx)) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "no {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn chosen(&self, cx: &TestAppContext) -> Date {
        self.screen.read_with(cx, |s, _| s.chosen)
    }

    /// The first occurrence with this title from today on.
    fn event(&self, cx: &TestAppContext, title: &str) -> Occurrence {
        self.screen.read_with(cx, |s, _| {
            let loaded = s.loaded.as_ref().expect("loaded");
            let found = loaded.occurrences.iter();
            let mut found = found.filter(|o| o.title == title && view::date(o.last_day) >= s.today);
            found.next().expect("event").clone()
        })
    }

    fn click(&self, cx: &mut TestAppContext, position: Point<Pixels>, count: usize) {
        let mut cx = VisualTestContext::from_window(self.window, cx);
        cx.simulate_event(MouseDownEvent {
            position,
            button: MouseButton::Left,
            click_count: count,
            ..Default::default()
        });
        cx.simulate_event(MouseUpEvent {
            position,
            button: MouseButton::Left,
            click_count: count,
            ..Default::default()
        });
        cx.run_until_parked();
    }

    /// The number of a day in the big grid. The grid ends one pixel above the bottom.
    fn place_of(&self, cx: &TestAppContext, day: Date) -> Point<Pixels> {
        self.screen.read_with(cx, |s, _| {
            let weeks = view::month_weeks(s.chosen, s.first);
            let start = week_start(day, s.first);
            let row = weeks.iter().position(|w| *w == start).expect("row") as f32;
            let column = f32::from(day.weekday().since(s.first));
            let (width, height) = (f32::from(s.grid.width), f32::from(s.grid.height));
            let top = HEIGHT - 1. - height;
            point(
                px(1. + width / 7. * (column + 0.5)),
                px(top + height / weeks.len() as f32 * row + 14.),
            )
        })
    }
}

#[gpui_kit::test]
fn starts_on_today_with_its_events(cx: &mut TestAppContext) {
    let test = open(cx, Options::default(), WIDE);
    test.update(cx, |s, _, _| {
        assert_eq!(s.chosen, s.today);
        let loaded = s.loaded.as_ref().expect("loaded");
        assert_eq!(loaded.content(), Content::Events);
        assert!(loaded.can_create());
        assert!(!loaded.on(s.today).is_empty());
        // It was laid out as wide, and the grid knows its size.
        assert_eq!(shape(f32::from(s.size.expect("size").width)), Shape::Wide);
        assert!(s.grid.height > px(400.));
    });
}

#[gpui_kit::test]
fn keys_move_the_day_the_month_and_back_to_today(cx: &mut TestAppContext) {
    let test = open(cx, Options::default(), WIDE);
    let today = test.chosen(cx);
    cx.simulate_keystrokes(test.window, "right down");
    assert_eq!(test.chosen(cx), plus(today, 8));
    cx.simulate_keystrokes(test.window, "left up");
    assert_eq!(test.chosen(cx), today);
    cx.simulate_keystrokes(test.window, "pagedown");
    assert_eq!(test.chosen(cx), view::step_month(today, 1, today));
    cx.simulate_keystrokes(test.window, "pageup pageup");
    assert_eq!(test.chosen(cx), view::step_month(today, -1, today));
    // Far away, what is there is read.
    for _ in 0..6 {
        cx.simulate_keystrokes(test.window, "pagedown");
    }
    test.wait(cx, "later months", |s, _| {
        let needed = Range::needed(s.chosen, s.span, s.first);
        s.loaded.as_ref().is_some_and(|l| l.range.holds(needed))
    });
    cx.simulate_keystrokes(test.window, "t");
    assert_eq!(test.chosen(cx), today);
}

#[gpui_kit::test]
fn a_click_goes_to_a_day_and_a_double_click_starts_an_event(cx: &mut TestAppContext) {
    let test = open(cx, Options::default(), WIDE);
    // A day of this month that is not today.
    let today = test.chosen(cx);
    let day = today.first_of_month().saturating_add(9.days());
    let day = if day == today { plus(day, 1) } else { day };
    let place = test.place_of(cx, day);
    test.click(cx, place, 1);
    assert_eq!(test.chosen(cx), day);
    test.update(cx, |s, _, _| assert!(s.pane.is_none()));
    test.click(cx, place, 2);
    test.update(cx, |s, _, cx| {
        let pane = s.pane.as_ref().expect("pane");
        assert_eq!(pane.showing, None);
        assert_eq!(pane.view.read(cx).event(), None);
    });
}

#[gpui_kit::test]
fn looking_at_an_event_gives_way_but_typing_is_asked_about(cx: &mut TestAppContext) {
    let test = open(cx, Options::default(), WIDE);
    let stand_up = test.event(cx, "Team stand-up");
    let budget = test.event(cx, "Budget planning");
    let show = |o: &Occurrence| Next::Show(o.event, o.occurrence);
    test.update(cx, |s, window, cx| s.go(show(&stand_up), window, cx));
    test.update(cx, |s, window, cx| {
        let showing = s.pane.as_ref().expect("pane").showing;
        assert_eq!(showing, Some((stand_up.event, stand_up.occurrence)));
        // Another day: back to the agenda.
        s.move_days(1, window, cx);
        assert!(s.pane.is_none());
        s.new_event(s.chosen, window, cx);
    });
    let chosen = test.chosen(cx);
    // The form takes the keys, also those that move the calendar.
    let start = Instant::now();
    while !test.screen.read_with(cx, |s, cx| s.unsaved(cx)) {
        assert!(start.elapsed() < Duration::from_secs(10), "nothing typed");
        cx.simulate_keystrokes(test.window, "t n");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(test.chosen(cx), chosen);

    test.update(cx, |s, window, cx| {
        // Another day leaves the form where it is.
        s.move_days(1, window, cx);
        assert!(s.pane.is_some() && s.ask.is_none());
        s.go(show(&budget), window, cx);
        assert!(matches!(s.ask, Some(Ask::Discard(_))));
    });
    cx.simulate_keystrokes(test.window, "escape");
    test.update(cx, |s, window, cx| {
        assert!(s.ask.is_none() && s.unsaved(cx));
        s.go(show(&budget), window, cx);
        s.discard(window, cx);
        let showing = s.pane.as_ref().expect("pane").showing;
        assert_eq!(showing, Some((budget.event, budget.occurrence)));
    });
    cx.simulate_keystrokes(test.window, "escape");
    test.wait(cx, "the pane to close", |s, _| s.pane.is_none());
    // The keys are the calendar's again.
    cx.simulate_keystrokes(test.window, "t");
    test.update(cx, |s, _, _| assert_eq!(s.chosen, s.today));
}

#[gpui_kit::test]
fn a_reminder_opens_its_event_on_its_day(cx: &mut TestAppContext) {
    let test = open(cx, Options::default(), WIDE);
    let trip = test.event(cx, "Trip to the coast");
    test.update(cx, |s, window, cx| {
        s.open(trip.event, trip.occurrence, window, cx)
    });
    let first = view::date(trip.first_day);
    test.wait(cx, "its day", |s, _| s.chosen == first && s.pane.is_some());
}

#[gpui_kit::test]
fn what_changes_in_the_service_shows_after_a_refresh(cx: &mut TestAppContext) {
    let test = open(cx, Options::default(), WIDE);
    let budget = test.event(cx, "Budget planning");
    test.service
        .delete_event(budget.event, budget.occurrence, EditScope::All)
        .expect("delete");
    test.update(cx, |s, _, cx| s.refresh(cx));
    test.wait(cx, "the event to go", |s, _| {
        let loaded = s.loaded.as_ref().expect("loaded");
        !loaded.occurrences.iter().any(|o| o.event == budget.event)
    });
}

#[gpui_kit::test]
fn a_conflict_can_be_settled_either_way(cx: &mut TestAppContext) {
    for mine in [true, false] {
        let options = Options {
            conflict: true,
            ..Default::default()
        };
        let test = open(cx, options, WIDE);
        test.update(cx, |s, window, cx| {
            let conflict = s.loaded.as_ref().expect("loaded").conflicts[0].clone();
            s.ask(Ask::Conflict(conflict), window, cx);
        });
        test.update(cx, |s, window, cx| {
            if mine {
                s.use_mine(window, cx);
            } else {
                s.keep_servers(window, cx);
            }
            assert!(s.ask.is_none());
        });
        test.wait(cx, "the conflict to go", |s, _| {
            s.loaded.as_ref().is_some_and(|l| l.conflicts.is_empty())
        });
        let place = if mine { "Room 7" } else { "Room 4" };
        assert_eq!(test.event(cx, "Budget planning").location, place);
    }
}

#[gpui_kit::test]
fn a_repeating_conflict_asks_for_one_or_all_and_a_deletion_does_not(cx: &mut TestAppContext) {
    let test = open(cx, Options::default(), WIDE);
    let review = test.event(cx, "Rollout review");
    let detail = test
        .service
        .event_detail(review.event, review.occurrence, "UTC")
        .expect("detail");
    let conflict = CalendarConflict {
        id: 1,
        account: 1,
        event: Some(review.event),
        title: String::new(),
        text: "It had changed.".into(),
        mine: Some(detail.draft),
    };
    let deletion = CalendarConflict {
        mine: None,
        ..conflict.clone()
    };
    test.update(cx, |s, window, cx| {
        s.ask(Ask::Conflict(conflict), window, cx);
        s.use_mine(window, cx);
        assert!(matches!(s.ask, Some(Ask::Scope(_))));
    });
    cx.simulate_keystrokes(test.window, "escape");
    test.update(cx, |s, window, cx| {
        assert!(s.ask.is_none());
        s.ask(Ask::Conflict(deletion), window, cx);
        s.use_mine(window, cx);
        assert!(s.ask.is_none());
    });
    test.wait(cx, "the series to go", |s, _| {
        let loaded = s.loaded.as_ref().expect("loaded");
        !loaded.occurrences.iter().any(|o| o.event == review.event)
    });
}

#[gpui_kit::test]
fn every_shape_draws_both_views_and_an_event(cx: &mut TestAppContext) {
    for width in [700., 800., WIDE] {
        let test = open(cx, Options::default(), width);
        let budget = test.event(cx, "Budget planning");
        for week in [false, true] {
            test.update(cx, |s, _, cx| s.set_week(week, cx));
            test.update(cx, |s, window, cx| {
                assert_eq!(s.size.map(|size| size.width), Some(px(width)));
                s.go(Next::Show(budget.event, budget.occurrence), window, cx);
            });
            test.update(cx, |s, window, cx| s.show(Next::Close, window, cx));
        }
    }
    assert_eq!(shape(700.), Shape::Narrow { pane_beside: false });
    assert_eq!(shape(800.), Shape::Narrow { pane_beside: true });
}

#[gpui_kit::test]
fn a_week_opens_in_the_morning(cx: &mut TestAppContext) {
    let test = open(cx, Options::default(), WIDE);
    test.update(cx, |s, _, cx| s.set_week(true, cx));
    test.update(cx, |s, window, cx| {
        assert!(s.hours.offset().y < px(-300.));
        // The arrows of the header go by weeks now.
        s.page(1, window, cx);
        assert_eq!(s.chosen, plus(s.today, 7));
    });
}

#[gpui_kit::test]
fn without_a_calendar_it_says_so_and_offers_help(cx: &mut TestAppContext) {
    let options = Options {
        empty: true,
        ..Default::default()
    };
    let test = open(cx, options, WIDE);
    test.update(cx, |s, window, cx| {
        assert_eq!(
            s.loaded.as_ref().expect("loaded").content(),
            Content::NoneFound
        );
        // There is nowhere to put an event.
        s.new_event(s.chosen, window, cx);
        assert!(s.pane.is_none());
    });
    let test = open(cx, Options::default(), WIDE);
    for account in test.service.accounts().expect("accounts") {
        test.service
            .set_calendar_enabled(account.id, false)
            .expect("off");
    }
    test.update(cx, |s, _, cx| s.refresh(cx));
    test.wait(cx, "it to be off", |s, _| {
        s.loaded
            .as_ref()
            .is_some_and(|l| l.content() == Content::TurnedOff)
    });
    // Its only button, reached from the keyboard, is for the main window to act on.
    let start = Instant::now();
    while test.told.borrow().is_empty() {
        assert!(start.elapsed() < Duration::from_secs(5), "no button");
        cx.simulate_keystrokes(test.window, "tab");
        // Buttons are pressed when the key comes up.
        let mut cx = VisualTestContext::from_window(test.window, cx);
        let keystroke = Keystroke::parse("enter").expect("key");
        cx.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(KeyUpEvent { keystroke });
    }
    assert_eq!(test.told.borrow()[0], CalendarScreenEvent::Calendars);
}

#[gpui_kit::test]
fn the_refresh_button_turns_for_a_moment(cx: &mut TestAppContext) {
    let test = open(cx, Options::default(), WIDE);
    test.update(cx, |s, _, cx| {
        s.check(cx);
        assert!(s.refreshing);
    });
    cx.executor().advance_clock(MIN_REFRESH);
    test.wait(cx, "the end of it", |s, _| !s.refreshing);
    test.update(cx, |s, _, _| assert_eq!(s.error, None));
}
