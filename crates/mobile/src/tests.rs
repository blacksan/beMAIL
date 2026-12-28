//! The bindings' own logic, with the foreign side played in Rust. The engine's behaviour
//! against real servers is tested in `crates/engine`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::*;

#[derive(Default)]
struct Keys(Mutex<HashMap<String, Vec<u8>>>);

impl PlatformSecrets for Keys {
    fn get(&self, key: String) -> std::result::Result<Option<Vec<u8>>, SecretError> {
        Ok(lock(&self.0).get(&key).cloned())
    }

    fn set(&self, key: String, secret: Vec<u8>) -> std::result::Result<(), SecretError> {
        lock(&self.0).insert(key, secret);
        Ok(())
    }

    fn delete(&self, key: String) -> std::result::Result<(), SecretError> {
        lock(&self.0).remove(&key);
        Ok(())
    }
}

#[derive(Default)]
struct Heard(Mutex<Vec<MailEvent>>);

impl MailListener for Heard {
    fn on_event(&self, event: MailEvent) {
        lock(&self.0).push(event);
    }
}

struct Steps;

impl AddProgress for Steps {
    fn on_step(&self, _: AddStep) {}
}

fn temp(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("bemail-mobile-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.to_string_lossy().into_owned()
}

fn open(name: &str) -> Arc<MailCore> {
    MailCore::open(
        temp(name),
        Arc::new(Keys::default()),
        Arc::new(Heard::default()),
        false,
    )
    .unwrap()
}

fn settings() -> AccountSettings {
    let server = Server {
        host: "localhost".into(),
        port: 1,
        security: Security::Tls,
    };
    AccountSettings {
        name: "T".into(),
        display_name: "A".into(),
        email: "a@example.test".into(),
        username: "a@example.test".into(),
        kind: AccountKind::Imap,
        incoming: server.clone(),
        outgoing: server,
        pop3: None,
        check_every_minutes: 15,
        in_all_inboxes: true,
    }
}

#[test]
fn a_new_store_is_empty_and_errors_are_typed() {
    let mail = open("empty");
    assert!(mail.accounts().unwrap().is_empty());
    let query = Query {
        scope: Scope::AllInboxes,
        account: None,
        unread_only: false,
        search: String::new(),
        oldest_first: false,
    };
    assert_eq!(
        mail.list(query, 0).unwrap(),
        MessageList {
            ids: Vec::new(),
            today: 0
        }
    );
    assert!(mail.check(1000).unwrap());
    assert!(matches!(mail.message(5), Err(MailError::NotFound { .. })));

    let password = b"s3cret-pass".to_vec();
    let failed = mail
        .add_account(settings(), password, Arc::new(Steps))
        .unwrap_err();
    assert!(matches!(failed, MailError::Connect { .. }), "{failed:?}");
    assert!(!failed.to_string().contains("s3cret"));

    let mut gmail = settings();
    gmail.kind = AccountKind::Gmail;
    assert!(matches!(
        mail.add_account(gmail, b"x".to_vec(), Arc::new(Steps)),
        Err(MailError::Unsupported { .. })
    ));
    let bad = mail.add_account(settings(), vec![0xff], Arc::new(Steps));
    assert!(matches!(bad, Err(MailError::Invalid { .. })));
}

#[test]
fn states_keep_what_the_user_must_do() {
    assert!(matches!(
        AccountState::from(SyncState::Failed(Error::Auth)),
        AccountState::Failed {
            problem: Problem::Password,
            ..
        }
    ));
    assert_eq!(
        AccountState::from(SyncState::Offline { since: 7 }),
        AccountState::Offline { since: 7 }
    );
}

#[test]
fn drafts_cross_unchanged() {
    let draft = Draft {
        id: Some(3),
        account: 1,
        kind: ComposeKind::Reply,
        source: Some(9),
        to: vec![Address {
            name: "B".into(),
            email: "b@example.test".into(),
        }],
        cc: Vec::new(),
        bcc: Vec::new(),
        subject: "Re: x".into(),
        text: "hi".into(),
        html: None,
        attachments: vec!["/data/a b.pdf".into()],
    };
    assert_eq!(
        Draft::from(bemail_engine::Draft::from(draft.clone())),
        draft
    );
}
