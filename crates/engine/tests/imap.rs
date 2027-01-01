//! IMAP against a real Dovecot.

mod common;

use std::sync::Arc;
use std::time::Duration;

use bemail_engine::*;
use common::*;

struct Setup {
    engine: Engine,
    secrets: Arc<MemorySecrets>,
    data: TempDir,
    smtp: Smtp,
    account: AccountId,
}

fn setup(dovecot: &Dovecot, options: EngineOptions) -> Setup {
    let data = TempDir::new("data");
    let secrets = Arc::new(MemorySecrets::default());
    let smtp = Smtp::start();
    let engine = open(&data.0, &secrets, options);
    let account = engine
        .add_account(dovecot.settings(smtp.port), secret())
        .unwrap();
    up_to_date(&engine);
    Setup {
        engine,
        secrets,
        data,
        smtp,
        account,
    }
}

#[test]
fn sign_in_failure_and_certificate_rejection() {
    let Some(dovecot) = dovecot() else { return };
    let smtp = Smtp::start();
    let data = TempDir::new("data");
    let secrets = Arc::new(MemorySecrets::default());
    let engine = open(&data.0, &secrets, options());
    let settings = dovecot.settings(smtp.port);

    let wrong = Secret::new("not the password".into());
    match engine.add_account(settings.clone(), wrong) {
        Err(Error::Refused { host, reason }) => {
            assert_eq!(host, settings.incoming.host);
            assert!(!reason.is_empty() && !reason.contains("not the password"));
        }
        other => panic!("{other:?}"),
    }
    assert!(engine.accounts().unwrap().is_empty());

    // STARTTLS works too.
    let mut starttls = settings.clone();
    starttls.incoming = server(dovecot.imap, Security::StartTls);
    engine.test_account(&starttls, &secret()).unwrap();

    let mut gmail = settings.clone();
    gmail.kind = AccountKind::Gmail;
    assert!(matches!(
        engine.test_account(&gmail, &secret()),
        Err(Error::Unsupported(_))
    ));
    drop(engine);

    // Without the test authority the certificate is not trusted, on either port.
    let strict = open(
        &data.0,
        &secrets,
        EngineOptions {
            extra_roots: Vec::new(),
            ..options()
        },
    );
    for s in [settings, starttls] {
        assert!(matches!(
            strict.add_account(s, secret()),
            Err(Error::Tls { .. })
        ));
    }
    assert!(strict.accounts().unwrap().is_empty());
    assert!(!dovecot.log().contains(PASSWORD));
}

#[test]
fn initial_sync_of_thousands_and_older_bodies_on_demand() {
    let Some(dovecot) = dovecot() else { return };
    const COUNT: usize = 3000;
    for i in 0..COUNT {
        let date = format!("{:02}:{:02}:{:02}", i / 3600, i / 60 % 60, i % 60);
        dovecot.deliver(
            "INBOX",
            &mail(&format!("Message {i}"), &format!("Body number {i} here"))
                .replace("10:00:00", &date),
        );
    }
    let s = setup(&dovecot, options());
    let rows = inbox(&s.engine);
    assert_eq!(rows.len(), COUNT);
    assert_eq!(rows[0].subject, "Message 2999");
    assert_eq!(rows[COUNT - 1].subject, "Message 0");
    assert_eq!(s.engine.counts().unwrap().all_inboxes_unread, COUNT as u32);
    // Recent bodies came in the background, older ones when asked for.
    assert_eq!(rows[0].preview, "Body number 2999 here");
    assert_eq!(rows[COUNT - 1].preview, "");
    let old = s.engine.message(rows[COUNT - 1].id).unwrap();
    assert_eq!(old.text.trim(), "Body number 0 here");
    // Syncing and reading must not mark anything as read on the server.
    assert!(dovecot.files("INBOX").iter().all(|f| {
        let name = f.to_string_lossy().into_owned();
        !name.split(":2,").nth(1).unwrap_or_default().contains('S')
    }));

    // Restarting does not duplicate anything.
    drop(s.engine);
    let engine = open(&s.data.0, &s.secrets, options());
    up_to_date(&engine);
    assert_eq!(inbox(&engine).len(), COUNT);
}

#[test]
fn new_mail_arrives_through_idle() {
    let Some(dovecot) = dovecot() else { return };
    dovecot.deliver("INBOX", &mail("Old", "before"));
    // A check interval of an hour, so only IDLE can bring the news.
    let s = setup(
        &dovecot,
        EngineOptions {
            check_interval: Some(Duration::from_secs(3600)),
            ..options()
        },
    );
    let events = s.engine.events();
    std::thread::sleep(Duration::from_millis(500));
    dovecot.deliver("INBOX", &mail("Fresh news", "after"));
    let mut announced = Vec::new();
    wait("the new message to be announced", || {
        while let Ok(event) = events.try_recv() {
            if let Event::MailChanged { new, .. } = event {
                announced.extend(new);
            }
        }
        !announced.is_empty()
    });
    let rows = s.engine.rows(&announced).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].subject, "Fresh news");
}

#[test]
fn flags_travel_both_ways() {
    let Some(dovecot) = dovecot() else { return };
    dovecot.deliver("INBOX", &mail("One", "1"));
    dovecot.deliver("INBOX", &mail("Two", "2"));
    let s = setup(&dovecot, options());
    let one = by_subject(&s.engine, FolderRole::Inbox, "One").unwrap();
    s.engine.set_read(&[one.id], true).unwrap();
    s.engine.set_starred(&[one.id], true).unwrap();
    wait("the flags to reach the server", || {
        dovecot
            .file_with("INBOX", "Subject: One")
            .is_some_and(|f| f.to_string_lossy().ends_with(":2,FS"))
    });

    let two = dovecot.file_with("INBOX", "Subject: Two").unwrap();
    dovecot.set_flags(&two, "FS");
    wait_syncing(&s.engine, "the server's flags to arrive", || {
        by_subject(&s.engine, FolderRole::Inbox, "Two").is_some_and(|r| !r.unread && r.starred)
    });
    assert_eq!(s.engine.counts().unwrap().starred, 2);

    let one_file = dovecot.file_with("INBOX", "Subject: One").unwrap();
    dovecot.set_flags(&one_file, "");
    wait_syncing(&s.engine, "removed flags to arrive", || {
        by_subject(&s.engine, FolderRole::Inbox, "One").is_some_and(|r| r.unread && !r.starred)
    });
}

#[test]
fn expunge_elsewhere_and_uidvalidity_change() {
    let Some(mut dovecot) = dovecot() else { return };
    for name in ["Keep", "Gone", "Also keep"] {
        dovecot.deliver("INBOX", &mail(name, name));
    }
    let s = setup(&dovecot, options());
    assert_eq!(inbox(&s.engine).len(), 3);

    std::fs::remove_file(dovecot.file_with("INBOX", "Subject: Gone").unwrap()).unwrap();
    wait_syncing(&s.engine, "the expunge to be seen", || {
        inbox(&s.engine).len() == 2
    });
    let before: Vec<_> = inbox(&s.engine).iter().map(|r| r.id).collect();

    // The server loses its index: every uid changes meaning.
    dovecot.down();
    for entry in std::fs::read_dir(dovecot.maildir("INBOX"))
        .unwrap()
        .flatten()
    {
        if entry.file_name().to_string_lossy().starts_with("dovecot") {
            std::fs::remove_file(entry.path()).unwrap();
        }
    }
    let _ = std::fs::remove_file(dovecot.maildir("INBOX").join("dovecot-uidvalidity"));
    dovecot.deliver("INBOX", &mail("Brand new", "n"));
    std::thread::sleep(Duration::from_millis(1100));
    dovecot.up();
    s.engine.sync(None).unwrap();
    wait("the folder to be read again", || {
        s.engine.sync(None).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let rows = inbox(&s.engine);
        rows.len() == 3 && rows.iter().all(|r| !before.contains(&r.id))
    });
    let mut subjects: Vec<_> = inbox(&s.engine).into_iter().map(|r| r.subject).collect();
    subjects.sort();
    assert_eq!(subjects, ["Also keep", "Brand new", "Keep"]);
    assert_eq!(dovecot.files("INBOX").len(), 3, "nothing may be deleted");
}

fn move_archive_trash_delete(dovecot: &Dovecot) -> Setup {
    for name in [
        "To archive",
        "To trash",
        "To delete",
        "Marked by another",
        "Stays",
    ] {
        dovecot.deliver("INBOX", &mail(name, name));
    }
    // Another program marked this one; a careless EXPUNGE would destroy it.
    let marked = dovecot
        .file_with("INBOX", "Subject: Marked by another")
        .unwrap();
    dovecot.set_flags(&marked, "T");
    let s = setup(dovecot, options());
    let id = |subject| {
        by_subject(&s.engine, FolderRole::Inbox, subject)
            .unwrap()
            .id
    };

    s.engine
        .move_to_role(&[id("To archive")], FolderRole::Archive)
        .unwrap();
    s.engine
        .move_to_role(&[id("To trash")], FolderRole::Trash)
        .unwrap();
    s.engine.delete_forever(&[id("To delete")]).unwrap();
    assert!(by_subject(&s.engine, FolderRole::Archive, "To archive").is_some());
    assert_eq!(inbox(&s.engine).len(), 1);

    wait("the server to follow", || {
        dovecot
            .file_with("Archive", "Subject: To archive")
            .is_some()
            && dovecot.file_with("Trash", "Subject: To trash").is_some()
    });
    s
}

fn settled(s: &Setup) {
    for _ in 0..3 {
        s.engine.sync(None).unwrap();
        std::thread::sleep(Duration::from_millis(700));
    }
    up_to_date(&s.engine);
    assert_eq!(in_folder(&s.engine, FolderRole::Inbox).len(), 1);
    assert_eq!(in_folder(&s.engine, FolderRole::Archive).len(), 1);
    assert_eq!(in_folder(&s.engine, FolderRole::Trash).len(), 1);
}

#[test]
fn move_archive_trash_and_delete() {
    let Some(dovecot) = dovecot() else { return };
    let s = move_archive_trash_delete(&dovecot);
    wait("the delete", || dovecot.files("INBOX").len() == 2);
    assert!(
        dovecot
            .file_with("INBOX", "Subject: Marked by another")
            .is_some()
    );
    assert!(dovecot.file_with("INBOX", "Subject: Stays").is_some());
    settled(&s);
    assert_eq!(dovecot.files("Archive").len(), 1);
    assert_eq!(dovecot.files("Trash").len(), 1);
    // And back again, using the uid the server gave.
    let back = in_folder(&s.engine, FolderRole::Archive)[0].id;
    let inbox_id = folder(&s.engine, FolderRole::Inbox).unwrap().id;
    s.engine.move_to(&[back], inbox_id).unwrap();
    wait("the way back", || {
        dovecot.file_with("INBOX", "Subject: To archive").is_some()
            && dovecot.files("Archive").is_empty()
    });
}

#[test]
fn without_move_copies_and_expunges_only_that_message() {
    let Some(dovecot) = dovecot_with(Some("IMAP4rev1 AUTH=PLAIN SASL-IR UIDPLUS")) else {
        return;
    };
    let s = move_archive_trash_delete(&dovecot);
    wait("the originals to be removed", || {
        dovecot.files("INBOX").len() == 2
    });
    assert!(
        dovecot
            .file_with("INBOX", "Subject: Marked by another")
            .is_some()
    );
    settled(&s);
    assert_eq!(dovecot.files("Archive").len(), 1);
}

#[test]
fn without_uidplus_nothing_is_expunged() {
    let Some(dovecot) = dovecot_with(Some("IMAP4rev1 AUTH=PLAIN")) else {
        return;
    };
    let s = move_archive_trash_delete(&dovecot);
    wait("the flags", || {
        dovecot
            .file_with("INBOX", "Subject: To delete")
            .is_some_and(|f| f.to_string_lossy().contains(":2,T"))
    });
    settled(&s);
    assert_eq!(dovecot.files("INBOX").len(), 5, "no plain EXPUNGE");
    assert!(
        s.engine.take_notice(s.account).is_some(),
        "the user is told"
    );
}

#[test]
fn offline_changes_are_replayed_after_a_restart() {
    let Some(mut dovecot) = dovecot() else { return };
    for name in ["Read me", "Move me", "Delete me", "Twice"] {
        dovecot.deliver("INBOX", &mail(name, name));
    }
    let s = setup(&dovecot, options());
    let id = |subject| {
        by_subject(&s.engine, FolderRole::Inbox, subject)
            .unwrap()
            .id
    };
    let (read, moved, deleted, twice) =
        (id("Read me"), id("Move me"), id("Delete me"), id("Twice"));
    dovecot.down();

    s.engine.set_read(&[read], true).unwrap();
    s.engine.move_to_role(&[moved], FolderRole::Trash).unwrap();
    s.engine.delete_forever(&[deleted]).unwrap();
    // A change on top of a change that has not reached the server.
    s.engine
        .move_to_role(&[twice], FolderRole::Archive)
        .unwrap();
    s.engine.set_starred(&[twice], true).unwrap();
    s.engine.move_to_role(&[twice], FolderRole::Trash).unwrap();
    assert_eq!(inbox(&s.engine).len(), 1);
    assert_eq!(in_folder(&s.engine, FolderRole::Trash).len(), 2);
    drop(s.engine);

    let engine = open(&s.data.0, &s.secrets, options());
    wait("offline to be noticed", || {
        matches!(
            engine.accounts().unwrap()[0].state,
            SyncState::Offline { .. }
        )
    });
    assert_eq!(inbox(&engine).len(), 1);
    dovecot.up();
    wait("the queue to be replayed", || {
        let _ = engine.sync(None);
        std::thread::sleep(Duration::from_millis(200));
        dovecot.files("Trash").len() == 2 && dovecot.files("INBOX").len() == 1
    });
    assert!(
        dovecot
            .file_with("INBOX", "Subject: Read me")
            .is_some_and(|f| f.to_string_lossy().ends_with(":2,S"))
    );
    assert!(
        dovecot
            .file_with("Trash", "Subject: Twice")
            .is_some_and(|f| f.to_string_lossy().contains('F'))
    );
    assert!(dovecot.files("Archive").is_empty());
    up_to_date(&engine);
    for _ in 0..2 {
        engine.sync(None).unwrap();
        std::thread::sleep(Duration::from_millis(500));
    }
    assert_eq!(inbox(&engine).len(), 1);
    assert_eq!(in_folder(&engine, FolderRole::Trash).len(), 2);
}

const RICH: &str = "From: =?utf-8?B?SsO8cmdlbg==?= <jurgen@example.test>\nTo: alice@example.test\nSubject: =?utf-8?Q?Quarterly_z=C3=BCrich_report?=\nDate: Tue, 6 Jan 2026 09:00:00 +0000\nMessage-ID: <rich@example.test>\nMIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=m\n\n--m\nContent-Type: text/html; charset=utf-8\n\n<html><body><p>The <b>numbers</b> are attached &amp; final.</p></body></html>\n--m\nContent-Type: application/pdf\nContent-Disposition: attachment; filename*=utf-8''R%C3%A9sum%C3%A9%20%E2%82%AC.pdf\nContent-Transfer-Encoding: base64\n\nJVBERi0xLjQgdGVzdA==\n--m--\n";

#[test]
fn reading_searching_conversations_and_broken_mail() {
    let Some(dovecot) = dovecot() else { return };
    dovecot.deliver("INBOX", RICH);
    dovecot.deliver(
        "INBOX",
        "From: Bob <bob@example.test>\nTo: alice@example.test\nSubject: Re: something else\nIn-Reply-To: <rich@example.test>\nMessage-ID: <reply@example.test>\n\nLooks right.\n> The numbers are attached\n",
    );
    dovecot.deliver("INBOX", &mail("Unrelated", "nothing"));
    dovecot.deliver("INBOX", "this is not really an email\n\n\u{1}\u{2}");
    dovecot.deliver(
        "INBOX",
        "Content-Type: multipart/mixed; boundary=never\n\n--never\nContent-Type: text/plain; charset=bogus\n\nunterminated",
    );
    let big = "x".repeat(70) + "\n";
    dovecot.deliver("INBOX", &mail("Big one", &(big.repeat(20_000) + "needle")));
    let s = setup(&dovecot, options());
    assert_eq!(inbox(&s.engine).len(), 6);

    let row = by_subject(&s.engine, FolderRole::Inbox, "Quarterly z\u{fc}rich report").unwrap();
    assert_eq!(row.from.name, "J\u{fc}rgen");
    assert!(row.has_attachments);
    let message = s.engine.message(row.id).unwrap();
    assert!(message.text.contains("The numbers are attached & final."));
    assert!(message.html.unwrap().contains("<b>numbers</b>"));
    assert_eq!(message.attachments.len(), 1);
    assert_eq!(message.attachments[0].name, "R\u{e9}sum\u{e9} \u{20ac}.pdf");
    let target = s.data.0.join("saved.pdf");
    s.engine
        .save_attachment(message.attachments[0].id, target.clone())
        .unwrap();
    assert_eq!(std::fs::read(target).unwrap(), b"%PDF-1.4 test");

    let thread = s.engine.conversation(row.id).unwrap();
    assert_eq!(thread.len(), 1);
    assert_eq!(thread[0].subject, "Re: something else");

    let search = |text: &str| {
        s.engine
            .list(&Query {
                search: text.into(),
                ..Query::default()
            })
            .unwrap()
            .len()
    };
    assert_eq!(search("zurich"), 1, "accents are ignored");
    assert_eq!(search("quart rep"), 1, "word starts");
    assert_eq!(search("jurgen@example"), 1, "sender");
    assert_eq!(search("numbers"), 2, "body");
    assert_eq!(search("needle"), 1, "end of a large message");
    assert_eq!(search("\"); DROP TABLE messages; --"), 0);
    assert_eq!(search("***"), 0);
}

#[test]
fn a_sent_message_is_filed_in_sent_once() {
    let Some(dovecot) = dovecot() else { return };
    let s = setup(&dovecot, options());
    let draft = Draft {
        id: None,
        account: s.account,
        kind: ComposeKind::New,
        source: None,
        to: vec![Address {
            name: "Bob".into(),
            email: "bob@example.test".into(),
        }],
        cc: Vec::new(),
        bcc: vec![Address {
            name: String::new(),
            email: "hidden@example.test".into(),
        }],
        subject: "Filed".into(),
        text: "Kept in Sent.".into(),
        html: None,
        attachments: Vec::new(),
    };
    s.engine.send(draft, 0).unwrap();
    wait("the copy in Sent", || dovecot.files("Sent").len() == 1);
    for _ in 0..3 {
        s.engine.sync(None).unwrap();
        std::thread::sleep(Duration::from_millis(500));
    }
    assert_eq!(dovecot.files("Sent").len(), 1);
    assert_eq!(in_folder(&s.engine, FolderRole::Sent).len(), 1);
    assert_eq!(s.smtp.sent().len(), 1);
    let copy = std::fs::read_to_string(&dovecot.files("Sent")[0]).unwrap();
    assert!(copy.contains("Bcc: hidden@example.test"));
    assert!(!s.smtp.sent()[0].data.contains("hidden@example.test"));
}

#[test]
fn discovery_tries_the_domains_own_names() {
    let Some(dovecot) = dovecot() else { return };
    let smtp = Smtp::start();
    let data = TempDir::new("data");
    let mut o = options();
    o.resolve = vec![
        ("imap.example.test:993".into(), address(dovecot.imaps)),
        ("smtp.example.test:465".into(), address(smtp.port)),
    ];
    let engine = open(&data.0, &Arc::new(MemorySecrets::default()), o);
    let found = engine.discover(USER).unwrap().expect("found");
    assert_eq!(found.kind, AccountKind::Imap);
    assert_eq!(found.incoming.host, "imap.example.test");
    assert_eq!(found.outgoing.host, "smtp.example.test");
    engine.test_account(&found, &secret()).unwrap();
    assert_eq!(engine.discover("x@nothing.invalid").unwrap(), None);
}

#[cfg(unix)]
#[test]
fn files_are_private_and_one_engine_owns_them() {
    use std::os::unix::fs::PermissionsExt;
    let Some(dovecot) = dovecot() else { return };
    dovecot.deliver("INBOX", &mail("Private", "secret body"));
    let s = setup(&dovecot, options());
    wait("the body", || !inbox(&s.engine)[0].preview.is_empty());
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o077;
    assert_eq!(mode(&s.data.0), 0);
    for entry in std::fs::read_dir(&s.data.0).unwrap().flatten() {
        assert_eq!(mode(&entry.path()), 0, "{:?}", entry.path());
    }
    for entry in std::fs::read_dir(s.data.0.join("mail")).unwrap().flatten() {
        assert_eq!(mode(&entry.path()), 0);
    }
    assert!(matches!(
        Engine::open(s.data.0.clone(), s.secrets.clone()),
        Err(Error::Storage(_))
    ));
    s.engine.remove_account(s.account).unwrap();
    assert!(s.engine.folders().unwrap().is_empty());
    assert_eq!(std::fs::read_dir(s.data.0.join("mail")).unwrap().count(), 0);
    assert_eq!(dovecot.files("INBOX").len(), 1, "the server keeps its mail");
}

fn has(engine: &Engine, subject: &str) -> bool {
    by_subject(engine, FolderRole::Inbox, subject).is_some()
}

#[test]
fn a_background_app_checks_only_when_asked() {
    let Some(dovecot) = dovecot() else { return };
    let data = TempDir::new("data");
    let secrets = Arc::new(MemorySecrets::default());
    let smtp = Smtp::start();
    let engine = open(
        &data.0,
        &secrets,
        EngineOptions {
            watch: false,
            ..options()
        },
    );
    let mut steps = Vec::new();
    engine
        .add_account_reporting(dovecot.settings(smtp.port), secret(), &mut |s| {
            steps.push(s)
        })
        .unwrap();
    assert_eq!(
        steps,
        [AddStep::Incoming, AddStep::Outgoing, AddStep::Saving]
    );
    assert!(engine.check(Duration::from_secs(60)).unwrap());

    // With no IDLE connection, new mail waits to be asked for.
    dovecot.deliver("INBOX", &mail("While away", "hello"));
    std::thread::sleep(Duration::from_secs(3));
    assert!(!has(&engine, "While away"));
    let events = engine.events();
    // Dovecot can take a second to notice files changed behind its back.
    wait("the mail", || {
        assert!(engine.check(Duration::from_secs(60)).unwrap());
        has(&engine, "While away")
    });
    let new: Vec<MessageId> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|e| match e {
            Event::MailChanged { new, .. } => Some(new),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(new.len(), 1, "{new:?}");

    // Watching again, mail arrives by itself.
    engine.set_watching(true);
    up_to_date(&engine);
    dovecot.deliver("INBOX", &mail("Watched", "hello"));
    wait("IDLE", || has(&engine, "Watched"));
    engine.set_watching(false);
    assert!(engine.check(Duration::from_secs(60)).unwrap());
}

#[test]
fn a_check_ends_when_the_server_is_down_and_sends_what_is_queued() {
    let Some(mut dovecot) = dovecot() else { return };
    let s = setup(
        &dovecot,
        EngineOptions {
            watch: false,
            ..options()
        },
    );
    let draft = Draft {
        id: None,
        account: s.account,
        kind: ComposeKind::New,
        source: None,
        to: vec![Address {
            name: String::new(),
            email: "bob@example.test".into(),
        }],
        cc: Vec::new(),
        bcc: Vec::new(),
        subject: "Queued".into(),
        text: "hello".into(),
        html: None,
        attachments: Vec::new(),
    };
    s.engine.send(draft, 1).unwrap();
    std::thread::sleep(Duration::from_secs(2));
    assert!(s.engine.check(Duration::from_secs(60)).unwrap());
    assert_eq!(s.smtp.sent().len(), 1);

    dovecot.down();
    assert!(s.engine.check(Duration::from_secs(60)).unwrap());
    assert!(matches!(
        s.engine.accounts().unwrap()[0].state,
        SyncState::Offline { .. }
    ));
    dovecot.up();
    assert!(s.engine.check(Duration::from_secs(60)).unwrap());
    assert!(matches!(
        s.engine.accounts().unwrap()[0].state,
        SyncState::UpToDate { .. }
    ));
}

/// An account that reaches Dovecot through a [`Relay`].
fn relayed(dovecot: &Dovecot, relay: &Relay, options: EngineOptions) -> (Engine, TempDir, Smtp) {
    let data = TempDir::new("data");
    let smtp = Smtp::start();
    let engine = open(&data.0, &Arc::new(MemorySecrets::default()), options);
    let mut settings = dovecot.settings(smtp.port);
    settings.incoming.port = relay.port;
    engine.add_account(settings, secret()).unwrap();
    (engine, data, smtp)
}

#[test]
fn a_refresh_ends_before_the_bodies_are_down() {
    let Some(dovecot) = dovecot() else { return };
    const COUNT: usize = 60;
    let large = "A line of a large message.\n".repeat(10_000);
    for i in 0..COUNT {
        dovecot.deliver("INBOX", &mail(&format!("Large {i}"), &large));
    }
    // About 16 MB of bodies at 1 MB a second.
    let relay = Relay::start(dovecot.imaps, Some(1_000_000));
    let (engine, _data, _smtp) = relayed(&dovecot, &relay, options());
    wait("the headers", || inbox(&engine).len() == COUNT);

    dovecot.deliver("INBOX", &mail("Fresh", "new"));
    std::thread::sleep(Duration::from_millis(1100));
    assert!(engine.refresh(Duration::from_secs(12)).unwrap());
    assert!(by_subject(&engine, FolderRole::Inbox, "Fresh").is_some());
    assert!(inbox(&engine).iter().any(|r| r.preview.is_empty()));

    // The background check still waits for them.
    assert!(engine.check(Duration::from_secs(60)).unwrap());
    assert!(inbox(&engine).iter().all(|r| !r.preview.is_empty()));
}

#[test]
fn a_refresh_does_not_wait_for_a_dead_connection() {
    let Some(dovecot) = dovecot() else { return };
    dovecot.deliver("INBOX", &mail("Old", "before"));
    let relay = Relay::start(dovecot.imaps, None);
    let (engine, _data, _smtp) = relayed(
        &dovecot,
        &relay,
        EngineOptions {
            network_timeout: Duration::from_secs(60),
            check_interval: Some(Duration::from_secs(3600)),
            ..options()
        },
    );
    up_to_date(&engine);
    // Into IDLE.
    std::thread::sleep(Duration::from_secs(1));

    relay.lose();
    dovecot.deliver("INBOX", &mail("Fresh", "after"));
    std::thread::sleep(Duration::from_millis(1100));
    assert!(engine.refresh(Duration::from_secs(15)).unwrap());
    assert!(by_subject(&engine, FolderRole::Inbox, "Fresh").is_some());
    up_to_date(&engine);
}

#[test]
fn a_refresh_ends_at_once_when_the_server_is_down() {
    let Some(mut dovecot) = dovecot() else { return };
    let s = setup(&dovecot, options());
    let state = |e: &Engine| e.accounts().unwrap()[0].state.clone();

    dovecot.down();
    assert!(s.engine.refresh(Duration::from_secs(10)).unwrap());
    wait("the account to be offline", || {
        matches!(state(&s.engine), SyncState::Offline { .. })
    });
    assert!(s.engine.refresh(Duration::from_secs(10)).unwrap());
    assert!(matches!(state(&s.engine), SyncState::Offline { .. }));

    // And is not still called offline when the refresh that reached it returns.
    dovecot.up();
    assert!(s.engine.refresh(Duration::from_secs(10)).unwrap());
    assert!(!matches!(state(&s.engine), SyncState::Offline { .. }));
}
