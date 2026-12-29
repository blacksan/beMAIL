//! Suggesting addresses from the mail.

use super::*;
use crate::api::{
    AccountKind, AccountSettings, Address, ComposeKind, Draft, FolderId, FolderRole, Security,
    Server,
};
use crate::mime::Parsed;

struct Mail {
    store: Store,
    dir: PathBuf,
}

impl Drop for Mail {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn open() -> Mail {
    let dir = std::env::temp_dir().join(format!("bemail-people-{}", random_hex()));
    Mail {
        store: Store::open(dir.clone()).unwrap(),
        dir,
    }
}

fn account(store: &Store, email: &str) -> i64 {
    let server = Server {
        host: "x.test".into(),
        port: 993,
        security: Security::Tls,
    };
    store
        .insert_account(&AccountSettings {
            name: email.into(),
            display_name: "Me".into(),
            email: email.into(),
            username: email.into(),
            kind: AccountKind::Pop3,
            incoming: server.clone(),
            outgoing: server,
            pop3: None,
            check_every_minutes: 15,
            in_all_inboxes: true,
        })
        .unwrap()
}

fn who(email: &str, name: &str) -> Address {
    Address {
        email: email.into(),
        name: name.into(),
    }
}

fn folder(store: &Store, account: i64, role: FolderRole) -> FolderId {
    store.role_folder(account, role).unwrap().unwrap()
}

/// Stores one message and returns its id.
fn put(
    store: &Store,
    account: i64,
    role: FolderRole,
    from: Address,
    to: Vec<Address>,
    age_days: i64,
) -> i64 {
    let message = NewMessage {
        place: Placement {
            account,
            folder: folder(store, account, role),
            uid: None,
            unread: false,
            starred: false,
            gone: false,
            size: 10,
        },
        parsed: Parsed {
            from,
            to,
            date: Some(now() - age_days * 86400),
            ..Parsed::default()
        },
        has_attachments: false,
        raw: None,
    };
    store
        .write(|tx| super::messages::insert(tx, &message))
        .unwrap()
}

fn received(store: &Store, account: i64, from: Address, age_days: i64) -> i64 {
    let me = who("me@home.test", "Me");
    put(store, account, FolderRole::Inbox, from, vec![me], age_days)
}

fn emails(store: &Store, prefix: &str) -> Vec<String> {
    store
        .suggest_addresses(prefix, 10)
        .unwrap()
        .into_iter()
        .map(|a| a.email)
        .collect()
}

#[test]
fn addresses_come_before_names_and_the_written_to_before_the_rest() {
    let mail = open();
    let s = &mail.store;
    let a = account(s, "me@home.test");
    received(s, a, who("zed@x.test", "Brenda Zed"), 1);
    for _ in 0..5 {
        received(s, a, who("brad@x.test", "Brad"), 1);
    }
    received(s, a, who("bruno@x.test", "Bruno"), 400);
    received(s, a, who("bree@x.test", ""), 2);
    put(
        s,
        a,
        FolderRole::Sent,
        who("me@home.test", "Me"),
        vec![who("brian.kariuki@icta.go.ke", "Brian Kariuki")],
        300,
    );
    assert_eq!(
        emails(s, "br"),
        [
            "brian.kariuki@icta.go.ke",
            "brad@x.test",
            "bree@x.test",
            "bruno@x.test",
            "zed@x.test"
        ]
    );
    // Any word of the name, whatever the case.
    assert_eq!(emails(s, "KARI"), ["brian.kariuki@icta.go.ke"]);
    assert_eq!(emails(s, "brian kar"), ["brian.kariuki@icta.go.ke"]);
    assert!(emails(s, "ariuki").is_empty(), "not the middle of a word");
    assert!(emails(s, "").is_empty());
    assert!(emails(s, "  ").is_empty());
    assert_eq!(s.suggest_addresses("br", 2).unwrap().len(), 2);
}

#[test]
fn one_entry_per_address_with_the_name_its_owner_uses() {
    let mail = open();
    let s = &mail.store;
    let a = account(s, "me@home.test");
    let b = account(s, "me@work.test");
    received(s, a, who("Jose@X.test", "José Peña"), 30);
    received(s, b, who("jose@x.test", "jose@x.test"), 1);
    put(
        s,
        a,
        FolderRole::Sent,
        who("me@home.test", "Me"),
        vec![who("JOSE@x.test", "Joe from the bank")],
        1,
    );
    let found = s.suggest_addresses("jos", 10).unwrap();
    assert_eq!(found, [who("jose@x.test", "José Peña")]);
    assert_eq!(emails(s, "pena"), ["jose@x.test"]);
    assert_eq!(emails(s, "Peñ"), ["jose@x.test"]);
}

#[test]
fn wildcard_characters_are_only_characters() {
    let mail = open();
    let s = &mail.store;
    let a = account(s, "me@home.test");
    received(s, a, who("a_b@x.test", "100% Sure"), 1);
    received(s, a, who("axb@x.test", ""), 1);
    received(s, a, who("mary@x.test", "Mary O'Brien-Smith"), 1);
    assert_eq!(emails(s, "o'br"), ["mary@x.test"]);
    assert_eq!(emails(s, "smi"), ["mary@x.test"]);
    assert_eq!(emails(s, "a_"), ["a_b@x.test"]);
    assert_eq!(emails(s, "100%"), ["a_b@x.test"]);
    for odd in ["%", "_", "a%", "'", "\"", "\\", "*", "?"] {
        assert!(emails(s, odd).is_empty(), "{odd}");
    }
}

#[test]
fn machines_are_suggested_only_once_named() {
    let mail = open();
    let s = &mail.store;
    let a = account(s, "me@home.test");
    for email in [
        "noreply@shop.test",
        "no-reply@bank.test",
        "donotreply@x.test",
        "mailer-daemon@x.test",
        "bounce+123@lists.test",
        "news-noreply@x.test",
        "nora@x.test",
    ] {
        received(s, a, who(email, "Nobody Home"), 1);
    }
    assert_eq!(emails(s, "n"), ["nora@x.test"]);
    assert!(emails(s, "norep").is_empty());
    assert!(emails(s, "nobody").iter().all(|e| e == "nora@x.test"));
    assert_eq!(emails(s, "noreply"), ["noreply@shop.test"]);
    assert_eq!(emails(s, "no-reply@"), ["no-reply@bank.test"]);
    assert_eq!(emails(s, "mailer-daemon"), ["mailer-daemon@x.test"]);
    assert_eq!(emails(s, "bounce"), ["bounce+123@lists.test"]);
    assert_eq!(emails(s, "news-noreply"), ["news-noreply@x.test"]);
    assert!(emails(s, "news").is_empty());
}

#[test]
fn spam_trash_and_deleted_mail_do_not_count() {
    let mail = open();
    let s = &mail.store;
    let a = account(s, "me@home.test");
    let spam = who("spam@x.test", "");
    put(s, a, FolderRole::Spam, spam, Vec::new(), 1);
    put(
        s,
        a,
        FolderRole::Trash,
        who("sly@x.test", ""),
        Vec::new(),
        1,
    );
    let first = received(s, a, who("sam@x.test", "Sam"), 1);
    let second = received(s, a, who("sam@x.test", "Sam"), 2);
    assert_eq!(emails(s, "s"), ["sam@x.test"]);
    s.move_to_role(&[first], FolderRole::Trash).unwrap();
    assert_eq!(emails(s, "s"), ["sam@x.test"]);
    s.move_to_role(&[second], FolderRole::Spam).unwrap();
    assert!(emails(s, "s").is_empty());
    s.move_to(&[second], folder(s, a, FolderRole::Inbox))
        .unwrap();
    assert_eq!(emails(s, "s"), ["sam@x.test"]);
    s.delete_forever(&[first]).unwrap();
    s.write(|tx| Ok(tx.execute("DELETE FROM messages WHERE id=?1", [second])?))
        .unwrap();
    assert!(emails(s, "s").is_empty());
}

#[test]
fn removing_an_account_forgets_what_only_it_knew() {
    let mail = open();
    let s = &mail.store;
    let a = account(s, "me@home.test");
    let b = account(s, "me@work.test");
    received(s, a, who("kim@both.test", "Kim"), 1);
    received(s, b, who("kim@both.test", "Kim"), 1);
    received(s, b, who("kate@work.test", "Kate"), 1);
    assert_eq!(emails(s, "k").len(), 2);
    s.delete_account(b).unwrap();
    assert_eq!(emails(s, "k"), ["kim@both.test"]);
    s.delete_account(a).unwrap();
    assert!(emails(s, "k").is_empty());
    let left: i64 = s
        .read(|c| Ok(c.query_row("SELECT count(*) FROM people", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(left, 0);
}

#[test]
fn sending_counts_blind_copies() {
    let mail = open();
    let s = &mail.store;
    let a = account(s, "me@home.test");
    let draft = s
        .save_draft(&Draft {
            id: None,
            account: a,
            kind: ComposeKind::New,
            source: None,
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            subject: String::new(),
            text: String::new(),
            html: None,
            attachments: Vec::new(),
        })
        .unwrap();
    let copy = NewMessage {
        place: Placement {
            account: a,
            folder: 0,
            uid: None,
            unread: false,
            starred: false,
            gone: false,
            size: 10,
        },
        parsed: crate::mime::parse(
            b"Bcc: quiet@x.test\r\nFrom: me@home.test\r\nTo: Quin <quin@x.test>\r\n\r\nHi",
        ),
        has_attachments: false,
        raw: None,
    };
    s.draft_sent(draft, Some((copy, false))).unwrap();
    assert_eq!(emails(s, "qui"), ["quiet@x.test", "quin@x.test"]);
    assert!(emails(s, "me@").is_empty(), "the sender is not a recipient");
}

#[test]
fn mail_saved_by_the_version_before_is_read_in_batches() {
    let dir = std::env::temp_dir().join(format!("bemail-people-old-{}", random_hex()));
    fs::create_dir_all(&dir).unwrap();
    {
        let old = Connection::open(dir.join("mail.db")).unwrap();
        old.execute_batch(MIGRATIONS[0]).unwrap();
        old.execute_batch(
            "PRAGMA user_version=1;
             INSERT INTO accounts VALUES(1,'a','Me','me@home.test','me',3,'x',1,0,'x',1,0,1,NULL,15,1);
             INSERT INTO folders(id,account_id,remote,name,role) VALUES
               (1,1,'Inbox','Inbox',0),(2,1,'Sent','Sent',1),(3,1,'Junk','Junk',4);",
        )
        .unwrap();
        for (id, folder, from, to) in [
            (1, 1, "old@x.test", "me@home.test\t\n"),
            (2, 2, "me@home.test", "olga@x.test\tOlga\n"),
            (3, 3, "oscam@x.test", "me@home.test\t\n"),
            (4, 1, "omar@x.test", "me@home.test\t\n"),
            (5, 1, "omar@x.test", "me@home.test\t\n"),
        ] {
            old.execute(
                "INSERT INTO messages(id,account_id,folder_id,message_id,subject,base_subject,
                   from_name,from_email,to_list,cc_list,reply_list,date,unread,starred,has_attachments,size)
                 VALUES(?1,1,?2,'','','','',?3,?4,'','',?1,0,0,0,1)",
                rusqlite::params![id, folder, from, to],
            )
            .unwrap();
        }
    }
    let mail = Mail {
        store: Store::open(dir.clone()).unwrap(),
        dir,
    };
    let s = &mail.store;
    assert!(emails(s, "o").is_empty());
    // Newest first, and mail arriving meanwhile is counted once.
    assert!(s.index_people(2).unwrap());
    assert_eq!(emails(s, "o"), ["omar@x.test"]);
    received(s, 1, who("opal@x.test", ""), 0);
    while s.index_people(2).unwrap() {}
    assert_eq!(
        emails(s, "o"),
        ["olga@x.test", "opal@x.test", "omar@x.test", "old@x.test"]
    );
    assert!(!s.index_people(2).unwrap());
    let seen: i64 = s
        .read(|c| {
            Ok(c.query_row(
                "SELECT seen FROM people WHERE email='me@home.test'",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(seen, 4);
}
