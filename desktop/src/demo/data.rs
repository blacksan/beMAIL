//! The made-up mail. All names are fictional and addresses use example domains.

use bemail_engine::*;
use jiff::Zoned;

use super::{Options, State, Stored};

pub const HOSTILE_SUBJECT: &str = "HTML: hostile content test";

const PEOPLE: [(&str, &str); 8] = [
    ("Achieng Otieno", "achieng@example.com"),
    ("Daniel Mwangi", "daniel@example.com"),
    ("Leila Hassan", "leila@example.com"),
    ("Tomás Rivera", "tomas@example.com"),
    ("Wanjiru Kamau", "wanjiru@example.com"),
    ("Samuel Kiprono", "samuel@example.com"),
    ("Ines Duarte", "ines@example.com"),
    ("Peter Njoroge", "peter@example.com"),
];

const SCENES: [&[u8]; 3] = [
    include_bytes!("../../assets/samples/scene-0.png"),
    include_bytes!("../../assets/samples/scene-1.png"),
    include_bytes!("../../assets/samples/scene-2.png"),
];

const VENUE_BODY: &str = "Hi,\n\nHere are the shots from this morning. The garden side gets the best light after four, so I would set the tables there and keep the terrace for music.\n\nThe floor plan is attached too. Can you confirm the headcount by Wednesday?\n\nAchieng";

#[derive(Clone, Copy)]
struct Mock {
    from: &'static str,
    subject: &'static str,
    preview: &'static str,
    /// Minutes before "now".
    age: i64,
    unread: bool,
    attachment: bool,
    starred: bool,
    account: usize,
}

const fn mock(
    from: &'static str,
    subject: &'static str,
    preview: &'static str,
    age: i64,
    flags: u8,
    account: usize,
) -> Mock {
    Mock {
        from,
        subject,
        preview,
        age,
        unread: flags & 1 != 0,
        attachment: flags & 2 != 0,
        starred: flags & 4 != 0,
        account,
    }
}

const DAY: i64 = 24 * 60;

#[rustfmt::skip]
const MOCKS: [Mock; 14] = [
    mock("Achieng Otieno", "Venue photos for Saturday", "Here are the shots from this morning. The garden side gets the best light after four.", 3, 3, 0),
    mock("Daniel Mwangi", "Budget review moved to Thursday", "Same room, 10:00. Please bring the revised figures for the second quarter.", 45, 1, 1),
    mock("Harbour Books", "Your order is ready to collect", "We are holding it at the front desk until Friday evening.", 140, 0, 0),
    mock("Leila Hassan", "Re: Draft contract, section 4", "Marked up the two clauses we talked about. The rest reads well to me.", 250, 6, 1),
    mock("Tomás Rivera", "Translations for the spring guide", "Spanish and Portuguese are done. French will follow on Wednesday.", DAY, 2, 1),
    mock("Northline Rail", "Receipt for trip 4471", "Thank you for travelling with us. Your receipt is attached.", DAY + 60, 2, 3),
    mock("Wanjiru Kamau", "Choir rehearsal times", "We start half an hour earlier this week, so 17:30 at the hall.", 2 * DAY, 4, 0),
    mock("Print Room", "Proofs are ready", "Two versions attached. Tell us which stock you prefer.", 2 * DAY + 90, 2, 1),
    mock("Samuel Kiprono", "Lift maintenance on Friday", "The east lift is out from 09:00 to 13:00.", 3 * DAY, 0, 1),
    mock("Garden Club", "Seed swap, bring a friend", "Tables open at ten. Tea and cake as usual.", 3 * DAY + 50, 0, 0),
    mock("Ines Duarte", "Notes from the workshop", "Attached, with the photos of the boards.", 4 * DAY, 2, 2),
    mock("City Library", "Two loans due soon", "You can renew both online until Sunday.", 4 * DAY + 30, 0, 0),
    mock("Peter Njoroge", "Re: Van for the weekend", "Yes, it is free. Keys are with the front desk.", 5 * DAY, 4, 1),
    mock("Studio Nine", "Colour samples are in", "Come by any afternoon to pick one.", 5 * DAY + 20, 0, 2),
];

fn person(name: &str) -> Address {
    let email = PEOPLE
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, e)| e.to_string())
        .unwrap_or_else(|| {
            let slug: String = name
                .chars()
                .filter(|c| c.is_ascii_alphabetic())
                .collect::<String>()
                .to_ascii_lowercase();
            format!("hello@{slug}.example.com")
        });
    Address {
        name: name.into(),
        email,
    }
}

fn server(host: &str, port: u16) -> Server {
    Server {
        host: host.into(),
        port,
        security: Security::Tls,
    }
}

fn account(
    state: &mut State,
    name: &str,
    email: &str,
    kind: AccountKind,
    options: &Options,
) -> AccountId {
    let id = state.id();
    let domain = email.rsplit('@').next().unwrap_or("example.com");
    let pop = kind == AccountKind::Pop3;
    let now = crate::format::now();
    state.accounts.push(Account {
        id,
        settings: AccountSettings {
            name: name.into(),
            display_name: "Alex Example".into(),
            email: email.into(),
            username: email.into(),
            kind,
            incoming: if pop {
                server(&format!("pop.{domain}"), 995)
            } else {
                server(&format!("imap.{domain}"), 993)
            },
            outgoing: server(&format!("smtp.{domain}"), 465),
            pop3: pop.then_some(Pop3Options {
                leave_on_server: true,
                delete_after_days: Some(14),
            }),
            check_every_minutes: 10,
            in_all_inboxes: true,
        },
        state: if options.offline {
            SyncState::Offline { since: now - 600 }
        } else {
            SyncState::UpToDate { at: now }
        },
        unread: 0,
    });
    id
}

#[allow(clippy::too_many_arguments)]
fn add(
    state: &mut State,
    account: AccountId,
    folder: FolderId,
    from: Address,
    subject: &str,
    preview: &str,
    text: &str,
    date: Timestamp,
) -> MessageId {
    let id = state.id();
    let own = state
        .account(account)
        .map(|a| a.settings.email.clone())
        .unwrap_or_default();
    state.messages.insert(
        id,
        Stored {
            thread: id,
            message: Message {
                row: MessageRow {
                    id,
                    account,
                    from,
                    subject: subject.into(),
                    preview: preview.into(),
                    date,
                    unread: false,
                    starred: false,
                    has_attachments: false,
                },
                folder,
                to: vec![Address {
                    name: "Alex Example".into(),
                    email: own,
                }],
                cc: Vec::new(),
                reply_to: Vec::new(),
                text: text.into(),
                html: None,
                attachments: Vec::new(),
            },
        },
    );
    id
}

fn attach(state: &mut State, message: MessageId, name: &str, mime: &str, bytes: &[u8]) {
    let id = state.id();
    state.files.insert(id, bytes.to_vec());
    if let Some(stored) = state.messages.get_mut(&message) {
        stored.message.row.has_attachments = true;
        stored.message.attachments.push(Attachment {
            id,
            name: name.into(),
            mime_type: mime.into(),
            size: bytes.len() as u64,
        });
    }
}

/// Seconds since local midnight, so the newest messages still read as today.
fn since_midnight() -> i64 {
    let now = Zoned::now();
    i64::from(now.hour()) * 3600 + i64::from(now.minute()) * 60
}

pub(super) fn fill(state: &mut State, options: &Options) {
    let accounts = [
        account(
            state,
            "Personal",
            "personal@example.com",
            AccountKind::Gmail,
            options,
        ),
        account(
            state,
            "Work",
            "work@example.com",
            AccountKind::Outlook,
            options,
        ),
        account(
            state,
            "Studio",
            "hello@example.org",
            AccountKind::Imap,
            options,
        ),
        account(
            state,
            "Old mailbox",
            "old@example.net",
            AccountKind::Pop3,
            options,
        ),
    ];
    super::calendar::fill(state, &accounts, options);
    for (ix, id) in accounts.into_iter().enumerate() {
        state.folder_for(id, FolderRole::Inbox);
        if ix < 3 {
            state.folder_for(id, FolderRole::Sent);
            state.folder_for(id, FolderRole::Archive);
            state.folder_for(id, FolderRole::Spam);
            state.folder_for(id, FolderRole::Trash);
        }
    }
    let contracts = state.id();
    state.folders.push(Folder {
        id: contracts,
        account: accounts[1],
        name: "Contracts".into(),
        role: FolderRole::Custom,
        unread: 0,
        total: 0,
    });

    let now = crate::format::now();
    // Keep the four newest on today's date even shortly after midnight.
    let squeeze = (since_midnight() as f64 / (260. * 60.)).min(1.);
    let at = |age: i64| {
        if age < DAY {
            now - ((age * 60) as f64 * squeeze) as i64
        } else {
            now - age * 60
        }
    };

    for (ix, m) in MOCKS.iter().enumerate() {
        let account = accounts[m.account];
        let inbox = state.folder_for(account, FolderRole::Inbox);
        let text = if ix == 0 {
            VENUE_BODY.to_string()
        } else {
            format!(
                "Hi,\n\n{}\n\n{}",
                m.preview,
                m.from.split(' ').next().unwrap_or(m.from)
            )
        };
        let id = add(
            state,
            account,
            inbox,
            person(m.from),
            m.subject,
            m.preview,
            &text,
            at(m.age),
        );
        if let Some(stored) = state.messages.get_mut(&id) {
            stored.message.row.unread = m.unread;
            stored.message.row.starred = m.starred;
            if ix == 0 {
                stored
                    .message
                    .to
                    .extend([person("Wanjiru Kamau"), person("Leila Hassan")]);
            }
        }
        if ix == 0 {
            for (k, scene) in SCENES.iter().enumerate() {
                let names = ["Garden.png", "Lawn.png", "Terrace.png"];
                attach(state, id, names[k], "image/png", scene);
            }
            attach(
                state,
                id,
                "Floor plan.pdf",
                "application/pdf",
                &floor_plan(),
            );
            let older = [
                (
                    "Leila Hassan",
                    "I can bring the speakers",
                    "Two of them, and the long cable.",
                    DAY + 200,
                ),
                (
                    "Wanjiru Kamau",
                    "Saturday works for everyone",
                    "Shall we say doors at three?",
                    2 * DAY + 300,
                ),
            ];
            for (from, subject, preview, age) in older {
                let other = add(
                    state,
                    account,
                    inbox,
                    person(from),
                    subject,
                    preview,
                    preview,
                    at(age),
                );
                if let Some(stored) = state.messages.get_mut(&other) {
                    stored.thread = id;
                    stored.message.folder = state
                        .folders
                        .iter()
                        .find(|f| f.account == account && f.role == FolderRole::Archive)
                        .map_or(inbox, |f| f.id);
                }
            }
        } else if m.attachment {
            attach(
                state,
                id,
                "Attachment.pdf",
                "application/pdf",
                &floor_plan(),
            );
        }
    }

    samples(state, &accounts, &options.beacon, at(5 * DAY + 100));

    let archive = state.folder_for(accounts[1], FolderRole::Custom);
    for (k, subject) in ["Contract v2 for signing", "Signed: cleaning services"]
        .iter()
        .enumerate()
    {
        let text = "Attached for your records.";
        add(
            state,
            accounts[1],
            archive,
            person("Leila Hassan"),
            subject,
            text,
            text,
            at((6 + k as i64) * DAY),
        );
    }

    // Older mail, for the long list.
    const TOPICS: [&str; 8] = [
        "Minutes",
        "Invoice",
        "Delivery schedule",
        "Rota",
        "Newsletter",
        "Booking",
        "Reminder",
        "Question about the order",
    ];
    for k in 0..options.bulk {
        let (name, _) = PEOPLE[(k * 5 + 3) % PEOPLE.len()];
        let account = accounts[k % accounts.len()];
        let inbox = state.folder_for(account, FolderRole::Inbox);
        let topic = TOPICS[(k * 7) % TOPICS.len()];
        let subject = format!("{topic} {}", k + 1);
        let preview = format!(
            "About the {}. Let me know what you think.",
            topic.to_lowercase()
        );
        let date = now - (6 * DAY + 200 + k as i64 * 97) * 60;
        add(
            state,
            account,
            inbox,
            person(name),
            &subject,
            &preview,
            &preview,
            date,
        );
    }

    let id = state.id();
    state.drafts.insert(
        id,
        Draft {
            id: Some(id),
            account: accounts[0],
            kind: ComposeKind::New,
            source: None,
            to: vec![person("Wanjiru Kamau")],
            cc: Vec::new(),
            bcc: Vec::new(),
            subject: "Programme for the concert".into(),
            text: "Hi Wanjiru,\n\nHere is a first go at the running order.".into(),
            html: None,
            attachments: Vec::new(),
        },
    );
}

fn samples(state: &mut State, accounts: &[AccountId; 4], beacon: &str, newest: Timestamp) {
    let beacon = if beacon.is_empty() {
        "http://tracker.example.com"
    } else {
        beacon
    };
    let samples: [(&str, &str, &str, usize, String); 5] = [
        (
            "Allotment Letter",
            "HTML: seed swap newsletter",
            "The autumn seed swap is on. Bring what you have spare.",
            0,
            include_str!("../../assets/samples/newsletter.html").into(),
        ),
        (
            "Corner Hardware",
            "HTML: receipt 20-1187",
            "Paid by card on 14 December. Total 19.05.",
            0,
            include_str!("../../assets/samples/receipt.html").into(),
        ),
        (
            "Hall Bookings",
            "HTML: wide room timetable",
            "Room bookings for the next two weeks.",
            1,
            include_str!("../../assets/samples/wide.html").into(),
        ),
        (
            "Unknown Sender",
            HOSTILE_SUBJECT,
            "Script, tracking pixel, form, iframe and meta refresh.",
            2,
            include_str!("../../assets/samples/hostile.html").replace("{{BEACON}}", beacon),
        ),
        (
            "Lantern Project",
            "HTML: release 4.2 with style blocks",
            "Search is faster, and lists keep their place.",
            1,
            include_str!("../../assets/samples/styled.html").into(),
        ),
    ];
    for (k, (from, subject, preview, ix, html)) in samples.into_iter().enumerate() {
        let account = accounts[ix];
        let inbox = state.folder_for(account, FolderRole::Inbox);
        let text = crate::html::to_text(&html);
        let date = newest - k as i64 * 60;
        let id = add(
            state,
            account,
            inbox,
            person(from),
            subject,
            preview,
            &text,
            date,
        );
        if let Some(stored) = state.messages.get_mut(&id) {
            stored.message.html = Some(html);
        }
    }
}

/// A one-page PDF, built so the saved attachment opens.
fn floor_plan() -> Vec<u8> {
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Kids[3 0 R]/Count 1>>",
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]>>",
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (ix, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj{body}endobj\n", ix + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(b"xref\n0 4\n0000000000 65535 f \n");
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer<</Size 4/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

pub(super) fn welcome(state: &mut State, account: AccountId) -> MessageId {
    let inbox = state.folder_for(account, FolderRole::Inbox);
    let text = "This demo account is ready.";
    let from = Address {
        name: "beMAIL demo".into(),
        email: "demo@example.com".into(),
    };
    let id = add(
        state,
        account,
        inbox,
        from,
        "Welcome",
        text,
        text,
        crate::format::now(),
    );
    if let Some(stored) = state.messages.get_mut(&id) {
        stored.message.row.unread = true;
    }
    id
}

pub(super) fn arrival(state: &mut State, account: AccountId) -> MessageId {
    let inbox = state.folder_for(account, FolderRole::Inbox);
    let text = "Just checking the time for Saturday. Three o'clock?";
    let id = add(
        state,
        account,
        inbox,
        person("Wanjiru Kamau"),
        "Saturday time",
        text,
        text,
        crate::format::now(),
    );
    if let Some(stored) = state.messages.get_mut(&id) {
        stored.message.row.unread = true;
    }
    id
}

/// The message as it sits in the outbox, then in sent mail.
pub(super) fn outgoing(state: &mut State, from: &AccountSettings, draft: &Draft) -> MessageId {
    let folder = state.folder_for(draft.account, FolderRole::Drafts);
    let preview: String = draft
        .text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(120)
        .collect();
    let sender = Address {
        name: from.display_name.clone(),
        email: from.email.clone(),
    };
    let thread = draft
        .source
        .and_then(|id| state.messages.get(&id))
        .map(|m| m.thread);
    let id = add(
        state,
        draft.account,
        folder,
        sender,
        &draft.subject,
        &preview,
        &draft.text,
        crate::format::now(),
    );
    if let Some(stored) = state.messages.get_mut(&id) {
        stored.message.to = draft.to.clone();
        stored.message.cc = draft.cc.clone();
        if let Some(thread) = thread {
            stored.thread = thread;
        }
    }
    id
}

/// The avatar colours `design/mock_gen.py` gives these people.
pub fn colour(address: &Address) -> Option<u32> {
    // Every demo address is in a domain reserved for examples.
    let demo = [".com", ".org", ".net"]
        .iter()
        .any(|end| address.email.ends_with(&format!("example{end}")));
    let colour = match address.name.as_str() {
        "Achieng Otieno" | "Ines Duarte" => 0x5B3FA8,
        "Daniel Mwangi" | "Samuel Kiprono" => 0x14606B,
        "Harbour Books" | "Peter Njoroge" => 0x8A2D3B,
        "Leila Hassan" | "Garden Club" => 0x3E5A2A,
        "Tom\u{e1}s Rivera" => 0x2B3A67,
        "Northline Rail" | "Studio Nine" => 0x4A2E1F,
        "Wanjiru Kamau" => 0x5C2450,
        "Print Room" | "City Library" => 0x1F3B57,
        _ => return None,
    };
    demo.then_some(colour)
}
