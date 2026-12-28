//! Sending, against a test server that can fail on cue. A POP3 account on Dovecot stands
//! behind it, or the test POP3 server where Dovecot is missing.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bemail_engine::*;
use common::*;

struct Setup {
    engine: Engine,
    secrets: Arc<MemorySecrets>,
    data: TempDir,
    smtp: Smtp,
    account: AccountId,
    _pop: PlainPop3,
}

fn setup() -> Setup {
    let smtp = Smtp::start();
    let pop = PlainPop3::start();
    let data = TempDir::new("data");
    let secrets = Arc::new(MemorySecrets::default());
    let engine = open(&data.0, &secrets, options());
    let settings = AccountSettings {
        name: "Test".into(),
        display_name: "Alice \u{dc}nal".into(),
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
    let account = engine.add_account(settings, secret()).unwrap();
    up_to_date(&engine);
    Setup {
        engine,
        secrets,
        data,
        smtp,
        account,
        _pop: pop,
    }
}

fn to(email: &str) -> Vec<Address> {
    vec![Address {
        name: String::new(),
        email: email.into(),
    }]
}

fn draft(account: AccountId, subject: &str) -> Draft {
    Draft {
        id: None,
        account,
        kind: ComposeKind::New,
        source: None,
        to: to("bob@example.test"),
        cc: Vec::new(),
        bcc: Vec::new(),
        subject: subject.into(),
        text: "Hello.\n.\nA line with only a dot came before this.".into(),
        html: None,
        attachments: Vec::new(),
    }
}

fn next_event(events: &async_channel::Receiver<Event>, wanted: impl Fn(&Event) -> bool) -> Event {
    let mut found = None;
    wait("an event", || {
        while let Ok(e) = events.try_recv() {
            if wanted(&e) {
                found = Some(e);
                return true;
            }
        }
        false
    });
    found.unwrap()
}

#[test]
fn headers_attachments_bcc_and_threading() {
    let s = setup();
    let events = s.engine.events();
    let file = s.data.0.join("R\u{e9}sum\u{e9} 2026.pdf");
    std::fs::write(&file, [0u8, 1, 2, 3, 255, b'\r', b'\n', b'.', b'\n']).unwrap();
    let mut d = draft(
        s.account,
        "Gr\u{fc}\u{df}e aus K\u{f6}ln \u{1F30D}\r\nBcc: injected@evil.test",
    );
    d.to = vec![Address {
        name: "J\u{fc}rgen \"J\" <x>".into(),
        email: "jurgen@example.test".into(),
    }];
    d.bcc = to("secret@example.test");
    d.html = Some("<p>Hello <b>there</b></p>".into());
    d.attachments = vec![file.clone()];
    s.engine.send(d, 0).unwrap();
    // The engine has its own copy of the file.
    std::fs::remove_file(&file).unwrap();
    next_event(&events, |e| matches!(e, Event::Sent { .. }));

    let sent = &s.smtp.sent()[0];
    assert_eq!(sent.to, ["jurgen@example.test", "secret@example.test"]);
    let headers = sent.data.split("\r\n\r\n").next().unwrap();
    assert!(headers.is_ascii(), "non-ASCII headers are encoded");
    assert!(!sent.data.contains("secret@example.test"));
    assert!(!headers.contains("\r\nBcc:"));
    assert!(sent.data.contains("multipart/alternative"));
    let host = std::fs::read_to_string("/etc/hostname").unwrap_or_default();
    let id = headers
        .lines()
        .find(|l| l.starts_with("Message-ID:"))
        .unwrap();
    assert!(id.ends_with("@example.test>"), "{id}");
    assert!(host.trim().is_empty() || !id.contains(host.trim()));

    // Read back the Sent copy, as a recipient would.
    let row = in_folder(&s.engine, FolderRole::Sent).remove(0);
    let message = s.engine.message(row.id).unwrap();
    assert_eq!(message.to[0].name, "J\u{fc}rgen \"J\" <x>");
    assert!(
        message
            .row
            .subject
            .starts_with("Gr\u{fc}\u{df}e aus K\u{f6}ln \u{1F30D}")
    );
    assert!(message.text.contains("\n.\n") || message.text.contains("\n.\r\n"));
    assert_eq!(message.attachments[0].name, "R\u{e9}sum\u{e9} 2026.pdf");
    let out = s.data.0.join("out.pdf");
    s.engine
        .save_attachment(message.attachments[0].id, out.clone())
        .unwrap();
    assert_eq!(
        std::fs::read(out).unwrap(),
        [0u8, 1, 2, 3, 255, b'\r', b'\n', b'.', b'\n']
    );

    let mut reply = draft(s.account, "Re: hello");
    reply.kind = ComposeKind::Reply;
    reply.source = Some(row.id);
    s.engine.send(reply, 0).unwrap();
    wait("the reply", || s.smtp.sent().len() == 2);
    let data = &s.smtp.sent()[1].data;
    let message_id = id.split_once(": ").unwrap().1;
    assert!(
        data.contains(&format!("In-Reply-To: {message_id}")),
        "{data}"
    );
    assert!(data.contains("References: "));
    assert!(s.engine.conversation(row.id).is_ok());
}

#[test]
fn delayed_send_can_be_taken_back() {
    let s = setup();
    let id = s.engine.send(draft(s.account, "Undo me"), 3).unwrap();
    assert_eq!(s.engine.counts().unwrap().outbox, 1);
    let rows = s
        .engine
        .list(&Query {
            scope: Scope::Outbox,
            ..Query::default()
        })
        .unwrap();
    assert_eq!(s.engine.rows(&rows).unwrap()[0].subject, "Undo me");
    assert_eq!(s.engine.outbox_draft(rows[0]), Some(id));
    assert!(s.engine.cancel_send(id).unwrap());
    std::thread::sleep(Duration::from_secs(4));
    assert!(s.smtp.sent().is_empty());
    assert_eq!(s.engine.drafts().unwrap()[0].subject, "Undo me");
    assert_eq!(s.engine.counts().unwrap().outbox, 0);

    // Sending it again works, and afterwards it cannot be taken back.
    let again = s.engine.drafts().unwrap().remove(0);
    s.engine.send(again, 0).unwrap();
    wait("delivery", || s.smtp.sent().len() == 1);
    wait("the draft to go", || s.engine.counts().unwrap().outbox == 0);
    assert!(!s.engine.cancel_send(id).unwrap());
    assert!(s.engine.drafts().unwrap().is_empty());
}

#[test]
fn a_temporary_failure_is_retried() {
    let s = setup();
    s.smtp.fail(Failure::Later);
    s.smtp.fail(Failure::Later);
    s.engine.send(draft(s.account, "Patience"), 0).unwrap();
    wait("delivery", || s.smtp.sent().len() == 1);
    assert_eq!(s.smtp.transfers.load(Ordering::SeqCst), 3);
    wait("the outbox to empty", || {
        s.engine.counts().unwrap().outbox == 0
    });
}

#[test]
fn a_connection_lost_after_data_is_never_sent_twice() {
    let s = setup();
    let events = s.engine.events();
    s.smtp.fail(Failure::DropAfterData);
    let id = s.engine.send(draft(s.account, "Maybe"), 0).unwrap();
    let event = next_event(&events, |e| matches!(e, Event::SendFailed { .. }));
    let Event::SendFailed { error, .. } = event else {
        unreachable!()
    };
    assert!(error.to_string().contains("may or may not"), "{error}");
    assert_eq!(s.engine.drafts().unwrap()[0].subject, "Maybe");
    assert!(s.engine.draft_error(id).unwrap().is_some());
    s.engine.sync(None).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    drop(s.engine);
    let engine = open(&s.data.0, &s.secrets, options());
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(s.smtp.transfers.load(Ordering::SeqCst), 1);
    assert_eq!(engine.drafts().unwrap().len(), 1);
}

#[test]
fn a_refused_recipient_sends_to_nobody() {
    let s = setup();
    let events = s.engine.events();
    s.smtp.fail(Failure::RejectRecipient);
    let mut d = draft(s.account, "All or nothing");
    d.cc = to("nobody@example.test");
    s.engine.send(d, 0).unwrap();
    next_event(&events, |e| matches!(e, Event::SendFailed { .. }));
    assert_eq!(s.smtp.transfers.load(Ordering::SeqCst), 0);
    assert_eq!(s.engine.drafts().unwrap().len(), 1);
}

#[test]
fn the_outbox_survives_a_restart() {
    let s = setup();
    s.engine.send(draft(s.account, "Later"), 2).unwrap();
    drop(s.engine);
    assert!(s.smtp.sent().is_empty());
    let engine = open(&s.data.0, &s.secrets, options());
    wait("delivery after restart", || s.smtp.sent().len() == 1);
    wait("the outbox to empty", || {
        engine.counts().unwrap().outbox == 0
    });
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(s.smtp.sent().len(), 1);
}

#[test]
fn bad_input_is_refused() {
    let s = setup();
    for bad in [
        "",
        "no-at-sign",
        "a@b\r\nRCPT TO:<x@y>",
        "a b@c.test",
        "<a@b.test>",
    ] {
        let mut d = draft(s.account, "x");
        d.to = to(bad);
        assert!(
            matches!(s.engine.send(d, 0), Err(Error::Invalid { .. })),
            "{bad:?}"
        );
    }
    assert!(s.smtp.sent().is_empty());
}
