//! The real window over the real engine, a Dovecot of its own and an SMTP sink: the
//! engine's test servers, used from the app's side.

#[path = "../../../crates/engine/tests/common/mod.rs"]
mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use bemail_engine::{FolderRole, MemorySecrets, Query, Scope};
use gpui_kit::prelude::*;
use gpui_kit::{AnyWindowHandle, Context, Entity, TestAppContext, Window, WindowOptions};

use super::{Config, Layout, Mail, Overlay, View, bind_keys};
use crate::service::{self, Service};
use crate::settings::Settings;

struct App {
    window: AnyWindowHandle,
    mail: Entity<Mail>,
    service: Service,
}

impl App {
    fn update<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut Mail, &mut Window, &mut Context<Mail>) -> R,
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

    /// Asks for a check now and then: Dovecot can be slow to notice its own files.
    fn wait(&self, cx: &mut TestAppContext, what: &str, done: impl Fn(&Mail) -> bool) {
        let start = Instant::now();
        let mut n = 0;
        loop {
            cx.run_until_parked();
            if self.mail.read_with(cx, |mail, _| done(mail)) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "gave up waiting for {what}"
            );
            if n % 100 == 99 {
                self.service.sync(None).expect("sync");
            }
            n += 1;
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn subjects(&self, role: FolderRole) -> Vec<String> {
        let folders = self.service.folders().expect("folders");
        let Some(folder) = folders.iter().find(|f| f.role == role) else {
            return Vec::new();
        };
        let query = Query {
            scope: Scope::Folder(folder.id),
            ..Query::default()
        };
        let ids = self.service.list(&query).expect("list");
        let rows = self.service.rows(&ids).expect("rows");
        rows.into_iter().map(|r| r.subject).collect()
    }
}

#[gpui_kit::test]
fn mail_arrives_is_answered_and_archived(cx: &mut TestAppContext) {
    // The engine works on threads of its own.
    cx.executor().allow_parking();
    let Some(dovecot) = common::dovecot() else {
        return;
    };
    let smtp = common::Smtp::start();
    let dir = common::TempDir::new("desktop");
    let service = service::engine_with(
        &dir.0,
        Arc::new(MemorySecrets::default()),
        common::options(),
    )
    .expect("engine");
    dovecot.deliver("INBOX", &common::mail("Lunch on Friday", "Shall we?"));
    service
        .add_account(dovecot.settings(smtp.port), common::secret())
        .expect("account");

    let config = Config {
        service: service.clone(),
        demo: false,
        layout: Layout::Linux,
        settings: Settings {
            undo_send_seconds: 0,
            ..Settings::default()
        },
        settings_path: None,
        theme: None,
        data_dir: dir.0.clone(),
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
    let app = App {
        window,
        mail,
        service: service.clone(),
    };

    app.wait(cx, "the mail", |m| !m.ids.is_empty());
    let id = app.update(cx, |m, window, cx| {
        let id = m.ids[0];
        m.open(id, window, cx);
        id
    });
    app.wait(cx, "the message", |m| {
        m.message.as_ref().is_some_and(|x| x.row.id == id) && !m.accounts.is_empty()
    });

    app.update(cx, |m, window, cx| {
        m.quick.update(cx, |quick, cx| {
            quick.set_value("Yes, at one.", window, cx);
        });
        m.send_quick(window, cx);
    });
    app.wait(cx, "the reply to leave", |_| !smtp.sent().is_empty());
    let sent = smtp.sent();
    assert_eq!(sent[0].to, ["bob@example.test"]);
    assert!(sent[0].data.contains("Re: Lunch on Friday"));
    assert!(sent[0].data.contains("Yes, at one."));

    // A send that cannot be vouched for is said so, kept, and not tried again.
    smtp.fail(common::Failure::DropAfterData);
    app.update(cx, |m, window, cx| {
        m.quick.update(cx, |quick, cx| {
            quick.set_value("And bring the book.", window, cx);
        });
        m.send_quick(window, cx);
    });
    app.wait(cx, "the warning", |m| {
        matches!(&m.overlay, Some(Overlay::Confirm { title, .. }) if title.contains("may or may not"))
    });
    app.wait(cx, "the draft", |m| {
        m.drafts.len() == 1 && m.draft_errors.len() == 1
    });
    app.update(cx, |m, window, cx| {
        m.close_overlay(window, cx);
        m.set_view(View::AllInboxes, cx);
    });
    let transfers = smtp.transfers.load(std::sync::atomic::Ordering::SeqCst);
    service.sync(None).expect("sync");
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(
        smtp.transfers.load(std::sync::atomic::Ordering::SeqCst),
        transfers,
        "it must not be sent again by itself"
    );

    app.wait(cx, "the list", |m| m.ids.contains(&id));
    app.update(cx, |m, window, cx| {
        m.selection
            .click(&m.ids.clone(), id, crate::selection::Click::One);
        m.open(id, window, cx);
        m.move_selected(FolderRole::Archive, window, cx);
    });
    app.wait(cx, "the message to leave the inbox", |m| {
        !m.ids.contains(&id)
    });
    let start = Instant::now();
    while !app
        .subjects(FolderRole::Archive)
        .iter()
        .any(|s| s == "Lunch on Friday")
        || !dovecot.files("INBOX").is_empty()
    {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "it was not archived on the server"
        );
        service.sync(None).expect("sync");
        std::thread::sleep(Duration::from_millis(200));
    }

    // Closing stops the engine, and what is left of the service says so.
    service.shutdown();
    assert!(service.accounts().is_err());
}
