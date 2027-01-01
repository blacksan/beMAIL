//! The real window and state, headless, over the demo service.

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bemail_engine::{EditScope, EventDraft, EventTime, FolderRole, MailService as _, Repeat};
use gpui_kit::prelude::*;
use gpui_kit::{AnyWindowHandle, Entity, TestAppContext, WindowOptions};

use super::{Config, Layout, Mail, Overlay, Screen, View, bind_keys};
use crate::demo::{DemoService, Options};
use crate::service::AppService as _;
use crate::settings::{Settings, ThemeChoice};
use crate::transfer::Code;

pub(super) struct App {
    pub window: AnyWindowHandle,
    pub mail: Entity<Mail>,
    pub service: Arc<DemoService>,
}

pub(super) fn open(cx: &mut TestAppContext, options: Options, layout: Layout) -> App {
    // Some engine calls run on threads of their own.
    cx.executor().allow_parking();
    let service = crate::service::demo(options);
    let config = Config {
        service: service.clone(),
        demo: true,
        layout,
        settings: Settings::default(),
        settings_path: None,
        theme: None,
        data_dir: std::env::temp_dir().join(format!("bemail-ui-test-{}", std::process::id())),
        no_webview: Some("no web view in tests".into()),
        external: false,
        search: None,
    };
    let task = cx.update(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            cx.new(|cx| Mail::new(config, window, cx))
        })
    });
    cx.run_until_parked();
    let (window, mail) = cx.foreground_executor().block_test(task).expect("window");
    cx.run_until_parked();
    App {
        window,
        mail,
        service,
    }
}

impl App {
    pub fn update<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut Mail, &mut gpui_kit::Window, &mut gpui_kit::Context<Mail>) -> R,
    ) -> R {
        let mail = self.mail.clone();
        let result = cx
            .update_window(self.window, |_, window, cx| {
                mail.update(cx, |mail, cx| f(mail, window, cx))
            })
            .expect("window");
        cx.run_until_parked();
        result
    }

    pub fn wait(&self, cx: &mut TestAppContext, what: &str, done: impl Fn(&Mail) -> bool) {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if self.mail.read_with(cx, |mail, _| done(mail)) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "no {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn open_newest(&self, cx: &mut TestAppContext) -> i64 {
        self.wait(cx, "first message", |m| m.message.is_some());
        let id = self.update(cx, |m, window, cx| {
            let id = m.ids[0];
            m.open(id, window, cx);
            id
        });
        self.wait(cx, "message", |m| {
            m.message.as_ref().is_some_and(|x| x.row.id == id)
        });
        id
    }
}

#[gpui_kit::test]
fn starts_on_the_inbox_with_the_newest_message_unread(cx: &mut TestAppContext) {
    for layout in [Layout::Mac, Layout::Windows, Layout::Linux] {
        let app = open(cx, Options::default(), layout);
        app.wait(cx, "first message", |m| m.message.is_some());
        app.update(cx, |m, _, _| {
            assert!(m.accounts.len() == 4 && !m.ids.is_empty());
            let open = m.message.as_ref().expect("open");
            assert_eq!(open.row.id, m.ids[0]);
            assert!(open.row.unread);
        });
    }
}

#[gpui_kit::test]
fn an_empty_app_offers_the_first_run_screen(cx: &mut TestAppContext) {
    let options = Options {
        empty: true,
        ..Options::default()
    };
    let app = open(cx, options, Layout::Linux);
    app.wait(cx, "accounts", |m| m.accounts_loaded);
    app.update(cx, |m, _, _| {
        assert!(m.accounts.is_empty() && m.ids.is_empty())
    });
}

#[gpui_kit::test]
fn search_narrows_the_list_as_it_is_typed(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.wait(cx, "list", |m| !m.ids.is_empty());
    let all = app.update(cx, |m, window, cx| {
        let all = m.ids.len();
        m.search
            .update(cx, |input, cx| input.set_value("zzzqqq", window, cx));
        m.refresh_view(true, cx);
        all
    });
    app.wait(cx, "no matches", |m| !m.view_pending());
    app.update(cx, |m, _, _| assert!(m.ids.is_empty() && all > 0));
}

#[gpui_kit::test]
fn archiving_from_the_keyboard_can_be_undone(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    let id = app.open_newest(cx);
    let archive = if cfg!(target_os = "macos") {
        "cmd-e"
    } else {
        "ctrl-e"
    };
    cx.simulate_keystrokes(app.window, archive);
    app.wait(cx, "archive", |m| !m.ids.contains(&id) && m.toast.is_some());
    app.update(cx, |m, window, cx| m.undo(window, cx));
    app.wait(cx, "undo", |m| m.ids.contains(&id));
}

#[gpui_kit::test]
fn arrows_and_shift_select_several(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.open_newest(cx);
    cx.simulate_keystrokes(app.window, "down");
    app.update(cx, |m, _, _| assert_eq!(m.selection.lead, Some(m.ids[1])));
    cx.simulate_keystrokes(app.window, "shift-down shift-down");
    app.update(cx, |m, _, _| assert_eq!(m.selection.len(), 3));
    app.update(cx, |m, window, cx| {
        m.move_selected(FolderRole::Spam, window, cx)
    });
    app.wait(cx, "spam", |m| m.toast.is_some() && m.selection.len() <= 1);
}

#[gpui_kit::test]
fn reply_opens_an_editor_holding_the_quick_reply_text(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.open_newest(cx);
    let from = app.update(cx, |m, window, cx| {
        m.quick
            .update(cx, |quick, cx| quick.set_value("Sounds good", window, cx));
        let from = m.message.as_ref().expect("open").row.from.email.clone();
        m.reply(false, cx);
        from
    });
    app.wait(cx, "editor", |m| !m.composers.is_empty());
    let composer = app
        .mail
        .read_with(cx, |m, _| m.composers[0].upgrade().expect("editor"));
    composer.read_with(cx, |c, cx| {
        let draft = c.draft(cx);
        assert!(
            draft.text.starts_with("Sounds good\n\nOn "),
            "{}",
            draft.text
        );
        assert_eq!(draft.to[0].email, from);
        assert!(draft.subject.starts_with("Re: "));
        assert_eq!(draft.html, None);
    });
    app.mail
        .read_with(cx, |m, cx| assert!(m.quick.read(cx).value().is_empty()));

    // It saves itself, once, however often it changes.
    cx.executor().advance_clock(Duration::from_secs(3));
    let start = Instant::now();
    while app.service.drafts().expect("drafts").len() < 2 {
        cx.run_until_parked();
        assert!(start.elapsed() < Duration::from_secs(10), "no autosave");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui_kit::test]
fn a_quick_reply_can_be_taken_back(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.open_newest(cx);
    let drafts = app.service.drafts().expect("drafts").len();
    app.update(cx, |m, window, cx| {
        m.quick
            .update(cx, |quick, cx| quick.set_value("Yes", window, cx));
        m.send_quick(window, cx);
    });
    app.wait(cx, "undo toast", |m| m.toast.is_some());
    app.update(cx, |m, window, cx| m.undo(window, cx));
    cx.run_until_parked();
    app.update(cx, |_, _, _| {});
    app.mail.read_with(cx, |m, cx| {
        assert_eq!(m.quick.read(cx).value().as_ref(), "Yes");
    });
    assert_eq!(app.service.drafts().expect("drafts").len(), drafts);
}

#[gpui_kit::test]
fn a_menu_opens_and_escape_closes_it(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Windows);
    app.open_newest(cx);
    app.update(cx, |m, window, cx| {
        m.open_move_menu(
            gpui_kit::point(gpui_kit::px(100.), gpui_kit::px(100.)),
            window,
            cx,
        );
    });
    app.update(cx, |m, _, _| {
        assert!(matches!(m.overlay, Some(Overlay::Menu { .. })));
        assert!(!m.web_wanted());
    });
    cx.simulate_keystrokes(app.window, "escape");
    app.update(cx, |m, _, _| {
        assert!(m.overlay.is_none());
        assert_eq!(m.view, View::AllInboxes);
    });
}

/// The accounts in the code on screen, read back from its text.
fn in_code(mail: &Mail) -> Vec<String> {
    let Some(Overlay::Phone(phone)) = &mail.overlay else {
        panic!("no panel");
    };
    let Code::Ready { text, .. } = &phone.code else {
        return Vec::new();
    };
    let data = URL_SAFE_NO_PAD
        .decode(text.strip_prefix("BEMAIL1:").expect("mark"))
        .expect("base64");
    let json = miniz_oxide::inflate::decompress_to_vec(&data).expect("deflate");
    let value: serde_json::Value = serde_json::from_slice(&json).expect("JSON");
    let accounts = value["a"].as_array().expect("accounts");
    accounts
        .iter()
        .map(|a| a["e"].as_str().expect("email").to_string())
        .collect()
}

#[gpui_kit::test]
fn the_phone_panel_shows_the_chosen_accounts(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.wait(cx, "accounts", |m| m.accounts_loaded);
    app.update(cx, |m, window, cx| m.set_up_phone(window, cx));
    let (all, first) = app.update(cx, |m, _, _| {
        assert!(!m.web_wanted());
        let Some(Overlay::Phone(phone)) = &m.overlay else {
            panic!("no panel");
        };
        // The demo's Gmail and Outlook accounts cannot be typed into the phone.
        assert_eq!(phone.left_out.len(), 2);
        (in_code(m), phone.accounts[0].clone())
    });
    assert_eq!(all.len(), 2);

    // From the keyboard: Tab to the first account and press it.
    cx.simulate_keystrokes(app.window, "tab");
    press(cx, &app, "space");
    app.update(cx, |m, _, _| {
        let now = in_code(m);
        assert_eq!(now.len(), 1);
        assert!(!now.contains(&first.2));
    });
    app.update(cx, |m, _, cx| m.toggle_phone_account(first.0, cx));
    app.update(cx, |m, _, _| assert_eq!(in_code(m), all));

    cx.simulate_keystrokes(app.window, "escape");
    app.update(cx, |m, _, _| assert!(m.overlay.is_none()));
}

/// A key going down and up again, which is what presses a focused button.
fn press(cx: &mut TestAppContext, app: &App, key: &'static str) {
    let keystroke = gpui_kit::Keystroke::parse(key).expect("key");
    cx.update_window(app.window, |_, window, cx| {
        window.dispatch_event(
            gpui_kit::PlatformInput::KeyDown(gpui_kit::KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        );
        window.dispatch_event(
            gpui_kit::PlatformInput::KeyUp(gpui_kit::KeyUpEvent { keystroke }),
            cx,
        );
    })
    .expect("window");
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_mail_link_given_at_launch_opens_the_editor(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.update(cx, |m, _, cx| {
        // As at launch, before the accounts have been read.
        m.accounts_loaded = false;
        m.compose_mailto("mailto:a@example.com?subject=Hi", cx);
        assert!(m.composers.is_empty());
        m.refresh_accounts(cx);
    });
    app.wait(cx, "editor", |m| !m.composers.is_empty());
}

#[gpui_kit::test]
fn mail_not_downloaded_shows_its_header_and_can_be_retried(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.wait(cx, "list", |m| m.message.is_some() && m.ids.len() > 1);
    let id = app.update(cx, |m, _, _| m.ids[1]);
    app.service.set_available(id, false);
    app.update(cx, |m, window, cx| {
        m.selection
            .click(&m.ids.clone(), id, crate::selection::Click::One);
        m.open(id, window, cx);
    });
    app.wait(cx, "header", |m| {
        m.missing.as_ref().is_some_and(|(row, _)| row.id == id)
    });
    app.update(cx, |m, _, _| {
        assert!(m.message.is_none());
        assert_eq!(m.selected_ids(), [id], "it can still be filed");
    });
    app.service.set_available(id, true);
    app.update(cx, |m, window, cx| m.open(id, window, cx));
    app.wait(cx, "text", |m| {
        m.missing.is_none() && m.message.as_ref().is_some_and(|x| x.row.id == id)
    });
}

#[gpui_kit::test]
fn mail_waiting_to_be_sent_can_only_be_cancelled(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.wait(cx, "first message", |m| {
        m.message.is_some() && !m.accounts.is_empty()
    });
    app.update(cx, |m, window, cx| {
        m.settings.undo_send_seconds = 30;
        m.quick.update(cx, |quick, cx| {
            quick.set_value("Later.", window, cx);
        });
        m.send_quick(window, cx);
        m.set_view(View::Outbox, cx);
    });
    app.wait(cx, "outbox", |m| !m.view_pending() && m.ids.len() == 1);
    app.update(cx, |m, window, cx| {
        let id = m.ids[0];
        m.selection
            .click(&m.ids.clone(), id, crate::selection::Click::One);
        m.open(id, window, cx);
    });
    app.wait(cx, "queued message", |m| m.waiting().is_some());
    let draft = app.update(cx, |m, window, cx| {
        assert!(m.selected_ids().is_empty(), "no filing or deleting it");
        m.open_context_menu(
            m.ids[0],
            gpui_kit::point(gpui_kit::px(5.), gpui_kit::px(5.)),
            window,
            cx,
        );
        assert!(matches!(&m.overlay, Some(Overlay::Menu { items, .. }) if items.len() == 1));
        m.close_overlay(window, cx);
        m.waiting().expect("queued")
    });
    let before = app.update(cx, |m, _, cx| {
        m.cancel_waiting(draft, cx);
        m.drafts.len()
    });
    app.wait(cx, "draft back", |m| {
        m.ids.is_empty() && m.drafts.len() == before + 1
    });
}

fn calendar_read(m: &Mail, cx: &gpui_kit::App) -> bool {
    m.calendar.as_ref().is_some_and(|c| c.read(cx).is_loaded())
}

impl App {
    pub fn wait_cx(
        &self,
        cx: &mut TestAppContext,
        what: &str,
        done: impl Fn(&Mail, &gpui_kit::App) -> bool,
    ) {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            if self.mail.read_with(cx, |mail, cx| done(mail, cx)) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "no {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[gpui_kit::test]
fn the_calendar_opens_by_its_shortcut_and_leaves_mail_alone(cx: &mut TestAppContext) {
    for layout in [Layout::Mac, Layout::Windows, Layout::Linux] {
        let app = open(cx, Options::default(), layout);
        let id = app.open_newest(cx);
        let m = if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        };
        cx.simulate_keystrokes(app.window, &format!("{m}-shift-c"));
        app.wait_cx(cx, "calendar", calendar_read);
        app.update(cx, |m, _, _| {
            assert_eq!(m.screen, Screen::Calendar);
            assert!(!m.web_wanted());
        });
        // Neither from the calendar nor from the window around it.
        cx.simulate_keystrokes(app.window, &format!("{m}-e delete"));
        app.update(cx, |m, window, cx| window.focus(&m.focus, cx));
        cx.simulate_keystrokes(app.window, &format!("{m}-e delete {m}-r"));
        app.update(cx, |m, _, _| {
            assert!(m.ids.contains(&id) && m.toast.is_none() && m.composers.is_empty());
        });
        cx.simulate_keystrokes(app.window, "escape");
        app.update(cx, |m, _, _| assert_eq!(m.screen, Screen::Mail));
    }
}

/// Saves an event that begins in `minutes` with a reminder already due.
fn remind_in(app: &App, minutes: i64) -> i64 {
    let calendar = app.service.calendars().expect("calendars")[0].id;
    let start = crate::format::now() + minutes * 60;
    app.service
        .save_event(
            EventDraft {
                event: None,
                occurrence: 0,
                calendar,
                title: "Dentist".into(),
                location: "Clinic".into(),
                notes: String::new(),
                time: EventTime::Timed {
                    start,
                    end: start + 1800,
                    zone: "UTC".into(),
                },
                repeat: Repeat::default(),
                reminders: vec![30],
            },
            EditScope::All,
        )
        .expect("saved")
}

fn rings(m: &Mail) -> Option<&super::Toast> {
    m.toast.as_ref().filter(|t| t.text.contains("Dentist"))
}

#[gpui_kit::test]
fn a_reminder_rings_once_and_opens_its_event(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.wait(cx, "first message", |m| m.message.is_some());
    let event = remind_in(&app, 20);
    app.wait(cx, "reminder", |m| rings(m).is_some());
    let (event_rung, occurrence) = app.update(cx, |m, _, _| {
        let toast = m.toast.take().expect("toast");
        assert!(toast.text.contains("Clinic"), "{}", toast.text);
        toast.event.expect("event")
    });
    assert_eq!(event_rung, event);
    app.update(cx, |m, window, cx| {
        m.read_reminders(cx);
        m.open_event(event, occurrence, window, cx);
    });
    app.wait_cx(cx, "event", |m, cx| {
        let calendar = m.calendar.as_ref().map(|c| c.read(cx));
        let pane = calendar.and_then(|c| c.pane()).map(|p| p.read(cx));
        pane.is_some_and(|p| p.is_shown() && p.event() == Some((event, occurrence)))
    });
    app.update(cx, |m, _, _| {
        assert_eq!(m.screen, Screen::Calendar);
        assert!(rings(m).is_none(), "it rang twice");
    });
}

#[gpui_kit::test]
fn reminders_turned_off_or_long_past_do_not_ring(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.wait(cx, "first message", |m| m.message.is_some());
    remind_in(&app, -120);
    app.update(cx, |m, _, cx| {
        assert!(rings(m).is_none());
        m.settings.reminders = false;
        cx.notify();
    });
    remind_in(&app, 10);
    app.update(cx, |m, _, cx| m.read_reminders(cx));
    app.update(cx, |m, _, _| assert!(rings(m).is_none()));
}

#[gpui_kit::test]
fn settings_list_the_calendars_and_keep_up(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.wait(cx, "accounts", |m| m.accounts_loaded);
    app.update(cx, |m, window, cx| m.show_calendar_settings(window, cx));
    let settings = app.mail.read_with(cx, |m, _| m.calendar_settings.clone());
    let shown = |cx: &mut TestAppContext| settings.read_with(cx, |s, _| s.shown());
    assert_eq!(shown(cx), 4);
    let first = app.service.calendars().expect("calendars")[0].clone();
    app.service
        .set_calendar_shown(first.id, false)
        .expect("hidden");
    cx.run_until_parked();
    assert_eq!(shown(cx), 3);
    // An address by hand, first a wrong one.
    let account = app.service.accounts().expect("accounts")[2].id;
    let give = |cx: &mut TestAppContext, address: &'static str| {
        app.update(cx, |_, window, cx| {
            settings.update(cx, |s, cx| s.give_address(account, address, window, cx))
        });
    };
    give(cx, "http://example.org");
    assert_eq!(app.service.calendar_url(account), Ok(None));
    give(cx, "example.org/dav");
    let start = Instant::now();
    while app.service.calendar_url(account) != Ok(Some("https://example.org/dav".into())) {
        cx.run_until_parked();
        assert!(start.elapsed() < Duration::from_secs(10), "no address");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Opens the demo mail built from style blocks.
fn open_styled(cx: &mut TestAppContext, app: &App) -> i64 {
    app.wait(cx, "first message", |m| m.message.is_some());
    let query = app.mail.read_with(cx, |m, cx| bemail_engine::Query {
        search: "style blocks".into(),
        ..m.query(cx)
    });
    let id = app.service.list(&query).expect("list")[0];
    app.update(cx, |m, window, cx| {
        m.selection.click(&[id], id, crate::selection::Click::One);
        m.open(id, window, cx);
    });
    app.wait(cx, "the styled mail", |m| {
        m.message.as_ref().is_some_and(|x| x.row.id == id)
    });
    id
}

const DARK_CARD: &str = "html{background:#12172a;";

#[gpui_kit::test]
fn html_mail_follows_the_theme_and_the_choice_for_one_message(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.update(cx, |m, window, cx| {
        m.set_theme_choice(ThemeChoice::Dark, window, cx)
    });
    let id = open_styled(cx, &app);
    app.wait(cx, "dark page", |m| m.last_document.contains(DARK_CARD));

    app.update(cx, |m, window, cx| {
        assert!(m.can_switch_colours());
        m.toggle_original_colours(window, cx);
    });
    app.wait(cx, "original page", |m| {
        m.last_document.contains("html{background:#fff;")
    });
    // Another theme does not touch the choice, and a light one has no use for it.
    app.update(cx, |m, window, cx| {
        m.set_theme_choice(ThemeChoice::Light, window, cx);
        assert!(!m.can_switch_colours());
    });
    app.wait(cx, "light page", |m| {
        m.last_document
            .contains("html{background:#ffffff;color:#151a2e;color-scheme:light")
    });
    app.update(cx, |m, window, cx| {
        m.set_theme_choice(ThemeChoice::Dark, window, cx);
        assert!(m.original_colours.contains(&id));
        m.toggle_original_colours(window, cx);
    });
    app.wait(cx, "dark page again", |m| {
        m.last_document.contains(DARK_CARD)
    });
}

#[gpui_kit::test]
fn a_quote_never_carries_the_changed_colours(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.update(cx, |m, window, cx| {
        m.set_theme_choice(ThemeChoice::Dark, window, cx)
    });
    let id = open_styled(cx, &app);
    let original = app.service.message(id).expect("message").html;
    app.update(cx, |m, _, _| {
        let open = m.message.as_ref().expect("open");
        assert_eq!(open.html, original);
        let quote = crate::mail::Quote::reply(open, "then").html();
        assert!(!quote.contains("#12172a") && !quote.contains("Outfit"));
    });
}

#[gpui_kit::test]
fn the_readers_menu_offers_original_colours_in_the_dark_only(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    let offered = |m: &Mail| match &m.overlay {
        Some(Overlay::Menu { items, .. }) => items.last().expect("item").label.to_string(),
        _ => panic!("no menu"),
    };
    let at = gpui_kit::point(gpui_kit::px(100.), gpui_kit::px(100.));
    app.update(cx, |m, window, cx| {
        m.set_theme_choice(ThemeChoice::Light, window, cx)
    });
    let id = open_styled(cx, &app);
    app.update(cx, |m, window, cx| {
        m.open_more_menu(at, window, cx);
        assert_eq!(offered(m), "Mark as unread");
        m.set_theme_choice(ThemeChoice::Dark, window, cx);
        m.open_more_menu(at, window, cx);
        assert_eq!(offered(m), "Original colours");
    });
    // From the keyboard: the last item is one step up.
    cx.simulate_keystrokes(app.window, "up enter");
    app.update(cx, |m, window, cx| {
        assert!(m.original_colours.contains(&id));
        m.open_more_menu(at, window, cx);
        assert_eq!(offered(m), "Dark colours");
    });
}

/// The calendar with the form for a new event, and something typed in it.
fn with_a_typed_event(cx: &mut TestAppContext) -> App {
    let app = open(cx, Options::default(), Layout::Linux);
    app.wait(cx, "accounts", |m| !m.accounts.is_empty());
    app.update(cx, |m, window, cx| m.show_calendar(window, cx));
    app.wait_cx(cx, "calendar", calendar_read);
    app.update(cx, |m, window, cx| {
        let calendar = m.calendar.clone().expect("calendar");
        calendar.update(cx, |c, cx| c.new_event(c.chosen(), window, cx));
    });
    let start = Instant::now();
    while !app.mail.read_with(cx, |m, cx| {
        m.calendar.as_ref().expect("calendar").read(cx).unsaved(cx)
    }) {
        assert!(start.elapsed() < Duration::from_secs(10), "nothing typed");
        cx.simulate_keystrokes(app.window, "x");
        std::thread::sleep(Duration::from_millis(5));
    }
    app
}

#[gpui_kit::test]
fn closing_asks_about_an_unsaved_event(cx: &mut TestAppContext) {
    let app = with_a_typed_event(cx);
    let close = |cx: &mut TestAppContext| {
        gpui_kit::VisualTestContext::from_window(app.window, cx).simulate_close()
    };
    // Asked from another part of the app, with something else on top.
    app.update(cx, |m, window, cx| {
        m.screen = Screen::Settings;
        m.set_up_phone(window, cx);
    });
    assert!(!close(cx));
    app.update(cx, |m, _, _| {
        assert_eq!(m.screen, Screen::Calendar);
        assert!(m.overlay.is_none());
    });
    // Escape keeps on editing, and it is asked again.
    cx.simulate_keystrokes(app.window, "escape");
    app.update(cx, |m, window, cx| {
        assert!(m.calendar.as_ref().expect("calendar").read(cx).unsaved(cx));
        m.close_window(window, cx);
    });
    assert!(cx.windows().contains(&app.window), "it closed unasked");
    // Keep editing, Discard: the second button closes the window.
    cx.simulate_keystrokes(app.window, "tab tab");
    press(cx, &app, "enter");
    assert!(!cx.windows().contains(&app.window), "still open");
}

#[gpui_kit::test]
fn closing_without_changes_asks_nothing(cx: &mut TestAppContext) {
    let app = open(cx, Options::default(), Layout::Linux);
    app.wait(cx, "accounts", |m| !m.accounts.is_empty());
    app.update(cx, |m, window, cx| m.show_calendar(window, cx));
    app.wait_cx(cx, "calendar", calendar_read);
    app.update(cx, |m, window, cx| {
        let calendar = m.calendar.clone().expect("calendar");
        calendar.update(cx, |c, cx| c.new_event(c.chosen(), window, cx));
        assert!(m.may_close(window, cx));
    });
}

#[gpui_kit::test]
fn a_password_arrives_as_it_was_typed(cx: &mut TestAppContext) {
    for layout in [Layout::Mac, Layout::Windows, Layout::Linux] {
        let app = open(cx, Options::default(), layout);
        app.wait(cx, "accounts", |m| m.accounts_loaded);
        let accounts = app.update(cx, |m, window, cx| {
            m.show_accounts(window, cx);
            m.accounts_view.clone()
        });
        app.update(cx, |_, window, cx| {
            accounts.update(cx, |a, cx| {
                a.choose(bemail_engine::AccountKind::Imap, window, cx);
                a.focus_password(window, cx);
            });
        });
        // Every key that is a character, among them those that are shortcuts elsewhere.
        let typed: String = (' '..='~').collect();
        for c in typed.chars() {
            cx.simulate_input(app.window, &c.to_string());
        }
        for shown in [true, false] {
            app.update(cx, |_, window, cx| {
                accounts.update(cx, |a, cx| {
                    assert_eq!(a.typed_password(cx), typed);
                    a.set_password_shown(shown, window, cx);
                });
            });
        }
    }
}
