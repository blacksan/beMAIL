//! Deterministic sample mail. All names are fictional and addresses use example domains.

use std::path::Path;

use anyhow::Result;
use rusqlite::{Connection, params};

use crate::samples;

/// Bump when the generated data or schema changes, so cached files are rebuilt.
pub const SEED_VERSION: u32 = 1;

pub struct Seed<'a> {
    pub count: usize,
    /// Base URL the hostile sample points its trackers at.
    pub beacon: &'a str,
}

struct Mail<'a> {
    sender: &'a str,
    colour: u32,
    subject: &'a str,
    preview: &'a str,
    time: String,
    unread: bool,
    attachment: bool,
    starred: bool,
    account: u8,
    folder: &'a str,
    to_line: &'a str,
    body: String,
    html: Option<String>,
}

type Mock = (
    &'static str,
    u32,
    &'static str,
    &'static str,
    &'static str,
    u8,
    u8,
);

// sender, colour, subject, preview, time, flags (1 unread, 2 attachment, 4 starred), account
#[rustfmt::skip]
const FIRST: [Mock; 8] = [
    ("Achieng Otieno", 0x5B3FA8, "Venue photos for Saturday", "Here are the shots from this morning. The garden side gets the best light after four.", "17:42", 3, 0),
    ("Daniel Mwangi", 0x14606B, "Budget review moved to Thursday", "Same room, 10:00. Please bring the revised figures for the second quarter.", "16:20", 1, 1),
    ("Harbour Books", 0x8A2D3B, "Your order is ready to collect", "We are holding it at the front desk until Friday evening.", "14:05", 0, 0),
    ("Leila Hassan", 0x3E5A2A, "Re: Draft contract, section 4", "Marked up the two clauses we talked about. The rest reads well to me.", "11:38", 6, 1),
    ("Tomás Rivera", 0x2B3A67, "Translations for the spring guide", "Spanish and Portuguese are done. French will follow on Wednesday.", "Sun", 2, 1),
    ("Northline Rail", 0x4A2E1F, "Receipt for trip 4471", "Thank you for travelling with us. Your receipt is attached.", "Sun", 2, 3),
    ("Wanjiru Kamau", 0x5C2450, "Choir rehearsal times", "We start half an hour earlier this week, so 17:30 at the hall.", "Sat", 4, 0),
    ("Print Room", 0x1F3B57, "Proofs are ready", "Two versions attached. Tell us which stock you prefer.", "Sat", 2, 1),
];

#[rustfmt::skip]
const SECOND: [Mock; 6] = [
    ("Samuel Kiprono", 0x14606B, "Lift maintenance on Friday", "The east lift is out from 09:00 to 13:00.", "Fri", 0, 1),
    ("Garden Club", 0x3E5A2A, "Seed swap, bring a friend", "Tables open at ten. Tea and cake as usual.", "Fri", 0, 0),
    ("Ines Duarte", 0x5B3FA8, "Notes from the workshop", "Attached, with the photos of the boards.", "Thu", 2, 2),
    ("City Library", 0x1F3B57, "Two loans due soon", "You can renew both online until Sunday.", "Thu", 0, 0),
    ("Peter Njoroge", 0x8A2D3B, "Re: Van for the weekend", "Yes, it is free. Keys are with the front desk.", "Wed", 4, 1),
    ("Studio Nine", 0x4A2E1F, "Colour samples are in", "Come by any afternoon to pick one.", "Wed", 0, 2),
];

const VENUE_BODY: &str = "Hi,\n\nHere are the shots from this morning. The garden side gets the best light after four, so I would set the tables there and keep the terrace for music.\n\nThe floor plan is attached too. Can you confirm the headcount by Wednesday?\n\nAchieng";

fn mock(m: &Mock) -> Mail<'static> {
    let (sender, colour, subject, preview, time, flags, account) = *m;
    let venue = subject == "Venue photos for Saturday";
    let first_name = sender.split(' ').next().unwrap_or(sender);
    Mail {
        sender,
        colour,
        subject,
        preview,
        time: time.into(),
        unread: flags & 1 != 0,
        attachment: flags & 2 != 0,
        starred: flags & 4 != 0,
        account,
        folder: "inbox",
        to_line: if venue {
            "to you, Wanjiru Kamau and Leila Hassan"
        } else {
            "to you"
        },
        body: if venue {
            VENUE_BODY.into()
        } else {
            format!("Hi,\n\n{preview}\n\n{first_name}")
        },
        html: None,
    }
}

struct Rng(u64);

impl Rng {
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    fn below(&mut self, n: usize) -> usize {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as usize % n
    }
}

const PEOPLE: [&str; 20] = [
    "Amina Wekesa",
    "Brian Ouma",
    "Chiara Bassi",
    "Diego Salas",
    "Esther Njeri",
    "Farid Noor",
    "Grace Atieno",
    "Hugo Lindqvist",
    "Imani Cole",
    "Jonas Weber",
    "Keiko Mori",
    "Liam Byrne",
    "Mercy Chebet",
    "Nikhil Rao",
    "Olga Petrova",
    "Paulo Seixas",
    "Rahel Tesfaye",
    "Sofia Marin",
    "Victor Barasa",
    "Zanele Dube",
];
const COLOURS: [u32; 8] = [
    0x5B3FA8, 0x14606B, 0x8A2D3B, 0x3E5A2A, 0x2B3A67, 0x4A2E1F, 0x5C2450, 0x1F3B57,
];
const TOPICS: [&str; 16] = [
    "Quarterly figures",
    "Delivery schedule",
    "Meeting notes",
    "Invoice",
    "Travel plans",
    "Site visit",
    "Design review",
    "Class timetable",
    "Insurance renewal",
    "Parking permits",
    "Newsletter draft",
    "Equipment booking",
    "Guest list",
    "Menu options",
    "Server move",
    "Volunteer rota",
];
const LEADS: [&str; 8] = [
    "Update on",
    "Question about",
    "Re:",
    "Reminder:",
    "Changes to",
    "Plan for",
    "Fwd:",
    "Notes on",
];
const SENTENCES: [&str; 10] = [
    "Could you look at this before the end of the week?",
    "I have attached the latest version for you.",
    "The dates moved by two days, everything else stands.",
    "Let me know if the afternoon suits you better.",
    "We can go through it together on Monday.",
    "The supplier confirmed the order this morning.",
    "No action needed, this is only for your records.",
    "Please send your changes to the whole group.",
    "I booked the small room for an hour.",
    "Thanks again for your help with this.",
];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn generated(rng: &mut Rng, age: usize) -> (usize, Mail<'static>, String) {
    let person = rng.below(PEOPLE.len());
    let subject = format!("{} {}", rng.pick(&LEADS), rng.pick(&TOPICS).to_lowercase());
    let preview = format!("{} {}", rng.pick(&SENTENCES), rng.pick(&SENTENCES));
    let account = rng.below(4) as u8;
    let folder = match rng.below(100) {
        0..=2 if account == 1 => "contracts",
        3..=4 => "archive",
        _ => "inbox",
    };
    // About 60 messages a day, walking back from early December.
    let day = age / 60;
    let (month, date) = (11 - (day / 28) % 12, 28 - day % 28);
    let year = 2026 - day / (28 * 12);
    let time = if year == 2026 {
        format!("{date} {}", MONTHS[month])
    } else {
        format!("{} {year}", MONTHS[month])
    };
    let mail = Mail {
        sender: PEOPLE[person],
        colour: COLOURS[person % COLOURS.len()],
        subject: "",
        preview: "",
        time,
        unread: false,
        attachment: rng.below(8) == 0,
        starred: false,
        account,
        folder,
        to_line: "to you",
        body: format!(
            "Hi,\n\n{preview}\n\n{}",
            PEOPLE[person].split(' ').next().unwrap_or_default()
        ),
        html: None,
    };
    (person, mail, format!("{subject}\u{1f}{preview}"))
}

fn address(sender: &str) -> String {
    let local: String = sender
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '.' })
        .collect();
    format!("{local}@example.com")
}

/// Creates the database at `path`, replacing any file there.
pub fn seed(path: &Path, options: &Seed) -> Result<()> {
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    let mut conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;
         CREATE TABLE messages (
           id INTEGER PRIMARY KEY, account INTEGER, folder TEXT, sender TEXT, email TEXT,
           colour INTEGER, subject TEXT, preview TEXT, time_label TEXT, unread INTEGER,
           attachment INTEGER, starred INTEGER, to_line TEXT, body TEXT, html TEXT);
         CREATE VIRTUAL TABLE search USING fts5(
           sender, subject, body, content='messages', content_rowid='id',
           tokenize=\"unicode61 remove_diacritics 2\", prefix='2 3');",
    )?;

    let mut head: Vec<Mail> = FIRST.iter().map(mock).collect();
    head.extend(samples::all(options.beacon).into_iter().map(|s| Mail {
        sender: s.sender,
        colour: s.colour,
        subject: s.subject,
        preview: s.preview,
        time: s.time.into(),
        unread: false,
        attachment: false,
        starred: false,
        account: s.account,
        folder: "inbox",
        to_line: "to you",
        body: crate::html::to_text(&s.html),
        html: Some(s.html),
    }));
    head.extend(SECOND.iter().map(mock));
    // One draft so the Drafts view has something in it.
    head.push(Mail {
        folder: "drafts",
        ..mock(&(
            "Me",
            0x2B3A67,
            "Draft: seating plan",
            "Two long tables by the wall.",
            "Wed",
            0,
            0,
        ))
    });

    let total = options.count.max(head.len());
    let fill = total - head.len();
    let tx = conn.transaction()?;
    {
        let mut insert = tx.prepare(
            "INSERT INTO messages VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
        )?;
        let mut put = |id: usize, m: &Mail| -> rusqlite::Result<usize> {
            insert.execute(params![
                id as i64,
                m.account,
                m.folder,
                m.sender,
                address(m.sender),
                m.colour,
                m.subject,
                m.preview,
                m.time,
                m.unread,
                m.attachment,
                m.starred,
                m.to_line,
                m.body,
                m.html,
            ])
        };
        // Highest id is newest: generated mail first, then the hand-written head in reverse.
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        for id in 1..=fill {
            let (_, mail, text) = generated(&mut rng, fill - id + 300);
            let (subject, preview) = text.split_once('\u{1f}').unwrap_or((&text, ""));
            put(
                id,
                &Mail {
                    subject,
                    preview,
                    ..mail
                },
            )?;
        }
        for (i, mail) in head.iter().rev().enumerate() {
            put(fill + i + 1, mail)?;
        }
    }
    tx.commit()?;
    conn.execute_batch(
        "INSERT INTO search(search) VALUES ('rebuild');
         CREATE INDEX by_folder ON messages(folder, account);
         CREATE INDEX unread_rows ON messages(unread, folder, account) WHERE unread = 1;",
    )?;
    conn.pragma_update(None, "user_version", SEED_VERSION)?;
    Ok(())
}
