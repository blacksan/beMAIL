//! How long listing and searching take with a large mailbox. Times are printed with
//! `cargo test --release -- --nocapture at_100k`.

use std::time::Instant;

use super::*;
use crate::api::{
    AccountKind, AccountSettings, Address, FolderRole, Query, Scope, Security, Server,
};
use crate::mime::Parsed;

const COUNT: u32 = 100_000;

fn timed<T>(what: &str, work: impl FnOnce() -> T) -> T {
    let began = Instant::now();
    let value = work();
    println!("{what}: {:.1} ms", began.elapsed().as_secs_f64() * 1000.0);
    value
}

#[test]
fn list_and_search_at_100k() {
    let dir = std::env::temp_dir().join(format!("bemail-bench-{}", random_hex()));
    let store = Store::open(dir.clone()).unwrap();
    let server = Server {
        host: "x.test".into(),
        port: 993,
        security: Security::Tls,
    };
    let account = store
        .insert_account(&AccountSettings {
            name: "a".into(),
            display_name: "a".into(),
            email: "a@x.test".into(),
            username: "a".into(),
            kind: AccountKind::Pop3,
            incoming: server.clone(),
            outgoing: server,
            pop3: None,
            check_every_minutes: 15,
            in_all_inboxes: true,
        })
        .unwrap();
    let inbox = store
        .role_folder(account, FolderRole::Inbox)
        .unwrap()
        .unwrap();
    let words = [
        "report", "invoice", "meeting", "fiber", "rollout", "lunch", "budget",
    ];
    timed("insert 100k", || {
        for start in (0..COUNT).step_by(1000) {
            let batch: Vec<NewMessage> = (start..start + 1000)
                .map(|i| {
                    let word = words[i as usize % words.len()];
                    NewMessage {
                        place: Placement {
                            account,
                            folder: inbox,
                            uid: Some(i + 1),
                            unread: i % 10 == 0,
                            starred: i % 100 == 0,
                            gone: false,
                            size: 1000,
                        },
                        parsed: Parsed {
                            message_id: format!("{i}@x.test"),
                            subject: format!("{word} number {i}"),
                            from: Address {
                                name: format!("Sender {}", i % 500),
                                email: format!("s{}@x.test", i % 500),
                            },
                            date: Some(1_600_000_000 + i64::from(i) * 60),
                            to: vec![Address {
                                name: format!("Reader {}", i % 5000),
                                email: format!("reader{}@x.test", i % 5000),
                            }],
                            cc: vec![Address {
                                name: format!("Brian Number {}", i % 20_000),
                                email: format!("b{}@x.test", i % 20_000),
                            }],
                            ..Parsed::default()
                        },
                        has_attachments: false,
                        raw: None,
                    }
                })
                .collect();
            store.add_from_server(&batch).unwrap();
        }
    });
    let query = |search: &str, unread_only: bool, scope: Scope| Query {
        scope,
        search: search.into(),
        unread_only,
        ..Query::default()
    };
    let all = timed("list all inboxes", || {
        store.list(&query("", false, Scope::AllInboxes)).unwrap()
    });
    assert_eq!(all.len(), COUNT as usize);
    timed("list one folder", || {
        store.list(&query("", false, Scope::Folder(inbox))).unwrap()
    });
    let page = timed("50 rows", || store.rows(&all[..50]).unwrap());
    assert_eq!(page.len(), 50);
    let unread = timed("list unread", || {
        store.list(&query("", true, Scope::AllInboxes)).unwrap()
    });
    assert_eq!(unread.len(), 10_000);
    let rare = timed("search, 1 match", || {
        store
            .list(&query("number 54321", false, Scope::AllInboxes))
            .unwrap()
    });
    assert_eq!(rare.len(), 1);
    let common = timed("search, 14k matches", || {
        store.list(&query("fib", false, Scope::AllInboxes)).unwrap()
    });
    assert!(common.len() > 14_000);
    for prefix in ["b", "br", "reader12", "number", "nobody"] {
        let began = Instant::now();
        let found = timed(&format!("suggest {prefix:?}"), || {
            store.suggest_addresses(prefix, 5).unwrap()
        });
        assert_eq!(found.is_empty(), prefix == "nobody", "{prefix}");
        assert!(began.elapsed().as_millis() < 1000, "{prefix} is slow");
    }
    // As if the mail had been saved before suggestions existed.
    store
        .write(|tx| {
            tx.execute_batch(
                "DELETE FROM mail_people; DELETE FROM people;
                 INSERT INTO meta SELECT 'people_todo', max(id) FROM messages;",
            )?;
            Ok(())
        })
        .unwrap();
    let mut slowest = 0.0f64;
    timed("index 100k for suggestions", || {
        loop {
            let began = Instant::now();
            let more = store.index_people(500).unwrap();
            slowest = slowest.max(began.elapsed().as_secs_f64() * 1000.0);
            if !more {
                break;
            }
        }
    });
    println!("slowest batch of 500: {slowest:.1} ms");
    assert_eq!(store.suggest_addresses("br", 5).unwrap().len(), 5);
    timed("counts", || store.counts().unwrap());
    timed("folders", || store.folders().unwrap());
    drop(store);
    let _ = std::fs::remove_dir_all(dir);
}

/// What happens to a message the engine was sending when the power went.
#[test]
fn a_send_cut_off_by_a_crash_goes_back_to_drafts() {
    let dir = std::env::temp_dir().join(format!("bemail-crash-{}", random_hex()));
    let secrets = std::sync::Arc::new(crate::MemorySecrets::default());
    {
        let store = Store::open(dir.clone()).unwrap();
        let server = Server {
            host: "x.invalid".into(),
            port: 993,
            security: Security::Tls,
        };
        let account = store
            .insert_account(&AccountSettings {
                name: "a".into(),
                display_name: "a".into(),
                email: "a@x.invalid".into(),
                username: "a".into(),
                kind: AccountKind::Pop3,
                incoming: server.clone(),
                outgoing: server,
                pop3: None,
                check_every_minutes: 15,
                in_all_inboxes: true,
            })
            .unwrap();
        let id = store
            .save_draft(&crate::api::Draft {
                id: None,
                account,
                kind: crate::api::ComposeKind::New,
                source: None,
                to: Vec::new(),
                cc: Vec::new(),
                bcc: Vec::new(),
                subject: "Halfway".into(),
                text: String::new(),
                html: None,
                attachments: Vec::new(),
            })
            .unwrap();
        let outgoing = Outgoing {
            bytes: b"x".to_vec(),
            message_id: "1@x".into(),
        };
        store.queue_draft(id, &outgoing, &[], 0).unwrap();
        let queued = store.next_queued().unwrap().unwrap();
        assert!(store.begin_data(id, queued.token).unwrap());
        assert!(!store.cancel_send(id).unwrap(), "too late to take it back");
    }
    use crate::api::MailService;
    let engine = crate::Engine::open(dir.clone(), secrets).unwrap();
    let event = engine.events().try_recv().unwrap();
    assert!(matches!(event, crate::api::Event::SendFailed { .. }));
    assert_eq!(engine.drafts().unwrap()[0].subject, "Halfway");
    assert_eq!(engine.counts().unwrap().outbox, 0);
    drop(engine);
    let _ = std::fs::remove_dir_all(dir);
}
