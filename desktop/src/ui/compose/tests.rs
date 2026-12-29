//! Suggested recipients, in the real editor window over the demo service.

use std::time::{Duration, Instant};

use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext,
};

use super::{Compose, Line};
use crate::demo::Options;
use crate::suggest::{DELAY, DIRECTORY_DELAY};
use crate::ui::tests::{App, open};
use crate::ui::{Layout, Screen};

struct Editor {
    app: App,
    window: AnyWindowHandle,
    view: Entity<Compose>,
}

/// A new message from the first account.
fn editor(cx: &mut TestAppContext) -> Editor {
    let app = open(cx, Options::default(), Layout::Linux);
    app.wait(cx, "accounts", |m| !m.accounts.is_empty());
    app.update(cx, |m, _, cx| {
        let draft = crate::mail::blank_draft(m.accounts[0].id);
        m.open_composer(draft, cx);
    });
    app.wait(cx, "editor", |m| !m.composers.is_empty());
    let view = app
        .mail
        .read_with(cx, |m, _| m.composers[0].upgrade().expect("editor"));
    let window = view.read_with(cx, |c, _| c.window());
    Editor { app, window, view }
}

impl Editor {
    fn update<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut Compose, &mut gpui_kit::Window, &mut gpui_kit::Context<Compose>) -> R,
    ) -> R {
        let view = self.view.clone();
        let result = cx
            .update_window(self.window, |_, window, cx| {
                view.update(cx, |view, cx| f(view, window, cx))
            })
            .expect("window");
        cx.run_until_parked();
        result
    }

    fn offered(&self, cx: &mut TestAppContext, line: Line) -> Vec<String> {
        self.view.read_with(cx, |c, _| {
            c.offered_for(line)
                .map(|offer| offer.people.iter().map(|p| p.email.clone()).collect())
                .unwrap_or_default()
        })
    }

    fn chips(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.view.read_with(cx, |c, _| {
            c.to.chips.iter().map(|p| p.email.clone()).collect()
        })
    }

    fn typed(&self, cx: &mut TestAppContext) -> String {
        self.view
            .read_with(cx, |c, cx| c.to.input.read(cx).value().to_string())
    }

    /// Lets the pause before looking in the mail pass.
    fn mail_answers(&self, cx: &mut TestAppContext) {
        cx.executor()
            .advance_clock(DELAY + Duration::from_millis(1));
        cx.run_until_parked();
    }

    /// Lets the pause before asking the server pass, and waits for `count` people.
    fn server_answers(&self, cx: &mut TestAppContext, line: Line, count: usize) {
        cx.executor()
            .advance_clock(DIRECTORY_DELAY + Duration::from_millis(1));
        let start = Instant::now();
        while self.offered(cx, line).len() != count {
            cx.run_until_parked();
            let offered = self.offered(cx, line);
            assert!(start.elapsed() < Duration::from_secs(10), "{offered:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

const SAMUEL: &str = "samuel@example.com";
const SALIM: &str = "salim@personal.example.com";
const SANDRA: &str = "sandra@personal.example.com";
const SARA: &str = "sara@personal.example.com";

#[gpui_kit::test]
fn the_mail_answers_first_and_the_server_after_it(cx: &mut TestAppContext) {
    let e = editor(cx);
    cx.simulate_input(e.window, "s");
    // Overtaken before anyone was looked up.
    cx.simulate_input(e.window, "a");
    assert!(e.offered(cx, Line::To).is_empty());
    e.mail_answers(cx);
    assert_eq!(e.offered(cx, Line::To), [SAMUEL]);
    assert!(e.app.service.asked().is_empty());
    e.server_answers(cx, Line::To, 4);
    assert_eq!(e.offered(cx, Line::To), [SAMUEL, SALIM, SANDRA, SARA]);
    let account = e.view.read_with(cx, |c, _| c.account);
    assert_eq!(e.app.service.asked(), [(account, "sa".to_string())]);

    // Those that still fit stay, before and after the mail has answered.
    cx.simulate_input(e.window, "r");
    assert_eq!(e.offered(cx, Line::To), [SARA]);
    e.mail_answers(cx);
    assert_eq!(e.offered(cx, Line::To), [SARA]);
    assert_eq!(e.app.service.asked().len(), 1);

    // Emptied: gone at once, and nothing more is asked.
    cx.simulate_keystrokes(e.window, "backspace backspace backspace");
    assert!(e.offered(cx, Line::To).is_empty());
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(e.app.service.asked().len(), 1);
}

#[gpui_kit::test]
fn enter_and_tab_take_one_and_it_is_not_offered_again(cx: &mut TestAppContext) {
    let e = editor(cx);
    cx.simulate_input(e.window, "sa");
    e.mail_answers(cx);
    e.server_answers(cx, Line::To, 4);
    cx.simulate_keystrokes(e.window, "down down up enter");
    assert_eq!(e.chips(cx), [SALIM]);
    assert_eq!(e.typed(cx), "");
    assert!(e.offered(cx, Line::To).is_empty());
    // The field still has the keyboard.
    cx.simulate_input(e.window, "sa");
    e.mail_answers(cx);
    assert_eq!(e.offered(cx, Line::To), [SAMUEL, SANDRA, SARA]);
    cx.simulate_keystrokes(e.window, "up tab");
    assert_eq!(e.chips(cx), [SALIM, SARA]);
    e.update(cx, |c, window, cx| {
        assert_eq!(c.error, None);
        assert_eq!(c.to.chips[0].name, "Salim Noor");
        c.show_cc = true;
        c.cc.input.update(cx, |input, cx| input.focus(window, cx));
    });
    // Nor in another field.
    cx.simulate_input(e.window, "sa");
    e.mail_answers(cx);
    assert_eq!(e.offered(cx, Line::Cc), [SAMUEL, SANDRA]);
    assert!(e.offered(cx, Line::To).is_empty());
    cx.simulate_keystrokes(e.window, "tab");
    e.view
        .read_with(cx, |c, _| assert_eq!(c.cc.chips[0].email, SAMUEL));
}

#[gpui_kit::test]
fn a_whole_address_is_added_as_typed(cx: &mut TestAppContext) {
    let e = editor(cx);
    // Someone is offered whose address goes on after what is typed.
    cx.simulate_input(e.window, "samuel@example.co");
    e.mail_answers(cx);
    assert_eq!(e.offered(cx, Line::To), [SAMUEL]);
    cx.simulate_keystrokes(e.window, "enter");
    assert_eq!(e.chips(cx), ["samuel@example.co"]);
    // Unless the arrows chose.
    cx.simulate_input(e.window, "samuel@example.co");
    e.mail_answers(cx);
    cx.simulate_keystrokes(e.window, "down enter");
    assert_eq!(e.chips(cx), ["samuel@example.co", SAMUEL]);
    // Nobody to offer.
    cx.simulate_input(e.window, "new@office.test");
    e.mail_answers(cx);
    assert!(e.offered(cx, Line::To).is_empty());
    cx.simulate_keystrokes(e.window, "enter");
    assert_eq!(
        e.chips(cx).last().map(String::as_str),
        Some("new@office.test")
    );
}

#[gpui_kit::test]
fn escape_closes_the_list_and_then_the_window(cx: &mut TestAppContext) {
    let e = editor(cx);
    cx.simulate_input(e.window, "sa");
    e.mail_answers(cx);
    assert!(!e.offered(cx, Line::To).is_empty());
    cx.simulate_keystrokes(e.window, "escape");
    assert!(e.offered(cx, Line::To).is_empty());
    assert_eq!(e.typed(cx), "sa");
    // The question to the server went with it.
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(e.app.service.asked().is_empty() && e.offered(cx, Line::To).is_empty());
    assert!(cx.windows().contains(&e.window));
    cx.simulate_keystrokes(e.window, "escape");
    assert!(!cx.windows().contains(&e.window));
}

#[gpui_kit::test]
fn a_click_takes_one_and_leaving_the_field_closes_the_list(cx: &mut TestAppContext) {
    let e = editor(cx);
    cx.simulate_input(e.window, "sa");
    e.mail_answers(cx);
    e.server_answers(cx, Line::To, 4);
    let mut visual = VisualTestContext::from_window(e.window, cx);
    let row = visual.debug_bounds("suggestion-2").expect("drawn");
    let first = visual.debug_bounds("suggestion-0").expect("drawn");
    let place = e.view.read_with(cx, |c, _| c.to.place);
    assert!(first.top() >= place.bottom(), "the list covers the field");
    visual.simulate_click(row.center(), Modifiers::default());
    assert_eq!(e.chips(cx), [SANDRA]);
    e.view.read_with(cx, |c, _| assert_eq!(c.error, None));

    cx.simulate_input(e.window, "sa");
    e.mail_answers(cx);
    assert!(!e.offered(cx, Line::To).is_empty());
    e.update(cx, |c, window, cx| {
        c.body.update(cx, |body, cx| body.focus(window, cx))
    });
    assert!(e.offered(cx, Line::To).is_empty());
}

#[gpui_kit::test]
fn the_server_of_the_new_sender_is_asked(cx: &mut TestAppContext) {
    let e = editor(cx);
    cx.simulate_input(e.window, "sa");
    e.mail_answers(cx);
    e.server_answers(cx, Line::To, 4);
    let work = e.app.mail.read_with(cx, |m, _| m.accounts[1].id);
    e.update(cx, |c, _, cx| {
        c.account = work;
        c.sender_changed(cx);
    });
    e.mail_answers(cx);
    // Nobody the other account's server named.
    assert_eq!(e.offered(cx, Line::To), [SAMUEL]);
    e.server_answers(cx, Line::To, 4);
    assert_eq!(e.offered(cx, Line::To)[1], "salim@work.example.com");
    let asked = e.app.service.asked();
    assert_eq!(asked.last(), Some(&(work, "sa".to_string())));
}

#[gpui_kit::test]
fn the_server_is_not_asked_when_turned_off(cx: &mut TestAppContext) {
    let e = editor(cx);
    // By the switch in Settings.
    e.app.update(cx, |m, _, cx| {
        assert!(m.settings.search_directory);
        m.screen = Screen::Settings;
        cx.notify();
    });
    let mut main = VisualTestContext::from_window(e.app.window, cx);
    let switch = main.debug_bounds("search-directory").expect("drawn");
    main.simulate_click(switch.center(), Modifiers::default());
    e.app
        .update(cx, |m, _, _| assert!(!m.settings.search_directory));

    e.update(cx, |c, window, cx| c.type_recipient("sa", window, cx));
    e.mail_answers(cx);
    assert_eq!(e.offered(cx, Line::To), [SAMUEL]);
    for _ in 0..20 {
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(e.app.service.asked().is_empty());
    assert_eq!(e.offered(cx, Line::To), [SAMUEL]);
}
