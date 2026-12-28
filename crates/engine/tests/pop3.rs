//! POP3 against a real Dovecot, and against a minimal server without UIDL or TOP.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bemail_engine::*;
use common::*;

fn check(engine: &Engine) {
    engine.sync(None).unwrap();
    std::thread::sleep(Duration::from_millis(700));
    up_to_date(engine);
}

fn run(leave: bool, days: Option<u32>, left_on_server: usize) {
    let Some(dovecot) = dovecot() else { return };
    let smtp = Smtp::start();
    for name in ["First", "Second", "Third"] {
        dovecot.deliver("INBOX", &mail(name, &format!("{name}\n.dot line")));
    }
    let data = TempDir::new("data");
    let secrets = Arc::new(MemorySecrets::default());
    let engine = open(&data.0, &secrets, options());
    engine
        .add_account(dovecot.pop_settings(smtp.port, leave, days), secret())
        .unwrap();
    wait("the download", || inbox(&engine).len() == 3);
    up_to_date(&engine);
    wait("the server's mailbox", || {
        dovecot.files("INBOX").len() == left_on_server
    });
    let first = by_subject(&engine, FolderRole::Inbox, "First").unwrap();
    assert!(
        engine
            .message(first.id)
            .unwrap()
            .text
            .contains("\n.dot line")
    );
    check(&engine);
    drop(engine);
    let engine = open(&data.0, &secrets, options());
    check(&engine);
    assert_eq!(inbox(&engine).len(), 3, "no duplicates and no losses");
    assert_eq!(dovecot.files("INBOX").len(), left_on_server);

    // Archiving is local; deleting for good also deletes on the server.
    let second = by_subject(&engine, FolderRole::Inbox, "Second").unwrap();
    engine
        .move_to_role(&[second.id], FolderRole::Archive)
        .unwrap();
    let third = by_subject(&engine, FolderRole::Inbox, "Third").unwrap();
    engine.delete_forever(&[third.id]).unwrap();
    check(&engine);
    assert_eq!(
        dovecot.files("INBOX").len(),
        left_on_server.saturating_sub(1)
    );
    assert_eq!(inbox(&engine).len(), 1);
    assert_eq!(in_folder(&engine, FolderRole::Archive).len(), 1);
}

#[test]
fn leave_on_server() {
    run(true, None, 3);
}

#[test]
fn delete_from_server() {
    run(false, None, 0);
}

#[test]
fn delete_after_days_not_yet_due() {
    run(true, Some(7), 3);
}

#[test]
fn delete_after_days_due() {
    run(true, Some(0), 0);
}

#[test]
fn no_uidl_no_top_and_a_cut_transfer() {
    let smtp = Smtp::start();
    let pop = PlainPop3::start();
    let message = mail("Only copy", "text").replace('\n', "\r\n");
    pop.mail.lock().unwrap().extend([message.clone(), message]);
    pop.broken.store(true, Ordering::SeqCst);
    let data = TempDir::new("data");
    let engine = open(&data.0, &Arc::new(MemorySecrets::default()), options());
    let settings = AccountSettings {
        name: "Test".into(),
        display_name: String::new(),
        email: USER.into(),
        username: USER.into(),
        kind: AccountKind::Pop3,
        incoming: server(pop.port, Security::Tls),
        outgoing: server(smtp.port, Security::Tls),
        pop3: Some(Pop3Options {
            leave_on_server: false,
            delete_after_days: None,
        }),
        check_every_minutes: 15,
        in_all_inboxes: true,
    };
    engine.add_account(settings, secret()).unwrap();
    wait("the failed check", || {
        matches!(
            engine.accounts().unwrap()[0].state,
            SyncState::Offline { .. }
        )
    });
    assert!(inbox(&engine).is_empty(), "half a message is not a message");
    assert_eq!(pop.mail.lock().unwrap().len(), 2, "and nothing is deleted");

    pop.broken.store(false, Ordering::SeqCst);
    engine.sync(None).unwrap();
    wait("both copies", || inbox(&engine).len() == 2);
    wait("the server to be emptied", || {
        pop.mail.lock().unwrap().is_empty()
    });
}

#[test]
fn a_reused_or_repeated_id_is_never_mistaken_for_downloaded_mail() {
    let smtp = Smtp::start();
    let pop = PlainPop3::start();
    let data = TempDir::new("data");
    let engine = open(&data.0, &Arc::new(MemorySecrets::default()), options());
    let settings = AccountSettings {
        name: "Test".into(),
        display_name: String::new(),
        email: USER.into(),
        username: USER.into(),
        kind: AccountKind::Pop3,
        incoming: server(pop.port, Security::Tls),
        outgoing: server(smtp.port, Security::Tls),
        pop3: Some(Pop3Options {
            leave_on_server: true,
            delete_after_days: None,
        }),
        check_every_minutes: 15,
        in_all_inboxes: true,
    };
    let first = mail("Same head", "one").replace('\n', "\r\n");
    pop.mail.lock().unwrap().push(first.clone());
    engine.add_account(settings, secret()).unwrap();
    wait("the first message", || inbox(&engine).len() == 1);
    // Same headers, so the same fingerprint, but another body.
    pop.mail.lock().unwrap()[0] = first.replace("one", "something longer");
    engine.sync(None).unwrap();
    wait("the second message", || inbox(&engine).len() == 2);
}
