//! Who the user's mail is with, for suggesting addresses. `people` holds one row per
//! account and address; `mail_people` says which messages it comes from, and triggers keep
//! the counts right as mail is deleted or moved. Spam, Trash and Drafts do not count.

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::Store;
use super::messages::decode_addresses;
use crate::api::{Address, Result, Timestamp};

pub(super) const SCHEMA: &str = r#"
CREATE TABLE people(
  id INTEGER PRIMARY KEY,
  account_id INTEGER NOT NULL REFERENCES accounts ON DELETE CASCADE,
  email TEXT NOT NULL, folded TEXT NOT NULL,
  machine INTEGER NOT NULL,
  name TEXT NOT NULL DEFAULT '', words TEXT NOT NULL DEFAULT '',
  name_weight INTEGER NOT NULL DEFAULT 0, name_date INTEGER NOT NULL DEFAULT 0,
  sent INTEGER NOT NULL DEFAULT 0, seen INTEGER NOT NULL DEFAULT 0,
  last INTEGER NOT NULL DEFAULT 0,
  UNIQUE(account_id, email));
CREATE TABLE mail_people(
  message INTEGER NOT NULL REFERENCES messages ON DELETE CASCADE,
  person INTEGER NOT NULL, sent INTEGER NOT NULL, counted INTEGER NOT NULL,
  PRIMARY KEY(message, person)) WITHOUT ROWID;
CREATE TRIGGER person_added AFTER INSERT ON mail_people WHEN new.counted BEGIN
  UPDATE people SET seen=seen+1, sent=sent+new.sent,
    last=max(last, (SELECT date FROM messages WHERE id=new.message)) WHERE id=new.person;
END;
CREATE TRIGGER person_removed AFTER DELETE ON mail_people WHEN old.counted BEGIN
  UPDATE people SET seen=seen-1, sent=sent-old.sent WHERE id=old.person;
END;
CREATE TRIGGER person_recounted AFTER UPDATE OF counted ON mail_people WHEN new.counted!=old.counted BEGIN
  UPDATE people SET seen=seen+CASE WHEN new.counted THEN 1 ELSE -1 END,
    sent=sent+CASE WHEN new.counted THEN new.sent ELSE -new.sent END,
    last=max(last, (SELECT date FROM messages WHERE id=new.message)) WHERE id=new.person;
END;
CREATE TRIGGER people_message_moved AFTER UPDATE OF folder_id, gone ON messages BEGIN
  UPDATE mail_people SET counted=(new.gone=0 AND
    (SELECT role FROM folders WHERE id=new.folder_id) NOT IN (2,4,5)) WHERE message=new.id;
END;
CREATE TRIGGER people_folder_role AFTER UPDATE OF role ON folders WHEN new.role!=old.role BEGIN
  UPDATE mail_people SET counted=(new.role NOT IN (2,4,5) AND
    (SELECT gone FROM messages WHERE id=mail_people.message)=0)
    WHERE message IN (SELECT id FROM messages WHERE folder_id=new.id);
END;
INSERT INTO meta SELECT 'people_todo', max(id) FROM messages HAVING max(id) IS NOT NULL;
"#;

/// Recency halves a correspondent's weight after this long.
const RECENT: f64 = 90.0 * 86400.0;

/// Lower case without accents, so that "jose" finds "José".
fn fold(text: &str) -> String {
    text.nfkd()
        .filter(|&c| !is_combining_mark(c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// The name from the start of each of its words on, each after a space.
fn words(name: &str) -> String {
    let name: String = fold(name).chars().take(100).collect();
    let mut inside = false;
    let mut out = String::new();
    for (at, c) in name.char_indices() {
        if c.is_alphanumeric() && !inside {
            out.push(' ');
            out.push_str(&name[at..]);
        }
        inside = c.is_alphanumeric();
    }
    out
}

/// For an address nobody reads, how much of it must be typed before it is suggested.
fn machine(folded: &str) -> usize {
    let local = folded.split('@').next().unwrap_or_default();
    let marked = [
        "noreply",
        "no-reply",
        "no_reply",
        "no.reply",
        "donotreply",
        "do-not-reply",
        "do_not_reply",
        "do.not.reply",
        "mailer-daemon",
    ]
    .iter()
    .filter_map(|m| local.find(m).map(|at| at + m.len()))
    .max();
    let end = marked.or_else(|| local.starts_with("bounce").then_some("bounce".len()));
    end.map_or(0, |end| local[..end].chars().count())
}

/// Everyone on one message.
pub(super) struct Mail<'a> {
    pub message: i64,
    pub account: i64,
    pub folder: i64,
    pub date: Timestamp,
    pub gone: bool,
    pub from: &'a Address,
    pub to: &'a [Address],
    pub cc: &'a [Address],
    pub bcc: &'a [Address],
    pub reply_to: &'a [Address],
}

pub(super) fn record(c: &Connection, mail: &Mail<'_>) -> Result<()> {
    let role: i64 = c
        .prepare_cached("SELECT role FROM folders WHERE id=?1")?
        .query_row([mail.folder], |r| r.get(0))?;
    let counted = !mail.gone && !matches!(role, 2 | 4 | 5);
    let written = role == 1
        || c.prepare_cached("SELECT EXISTS(SELECT 1 FROM accounts WHERE lower(email)=?1)")?
            .query_row([mail.from.email.to_lowercase()], |r| r.get(0))?;
    // Who wrote a message knows their own name best.
    let author = (!written).then_some((mail.from, 2));
    let replies = if written { &[] } else { mail.reply_to };
    let blind = if written { mail.bcc } else { &[] };
    let others = mail.to.iter().chain(mail.cc).chain(blind).chain(replies);
    for (address, weight) in author.into_iter().chain(others.map(|a| (a, 1))) {
        let email = address.email.trim().to_lowercase();
        if !email.contains('@') || email.contains(char::is_whitespace) {
            continue;
        }
        let folded = fold(&email);
        c.prepare_cached(
            "INSERT OR IGNORE INTO people(account_id,email,folded,machine) VALUES(?1,?2,?3,?4)",
        )?
        .execute(params![
            mail.account,
            email,
            folded,
            machine(&folded) as i64
        ])?;
        let person: i64 = c
            .prepare_cached("SELECT id FROM people WHERE account_id=?1 AND email=?2")?
            .query_row(params![mail.account, email], |r| r.get(0))?;
        let name = address.name.trim().trim_matches(['"', '\'']).trim();
        if counted && !name.is_empty() && !name.contains('@') {
            let words = words(name);
            c.prepare_cached(
                "UPDATE people SET name=?2, words=?3, name_weight=?4, name_date=?5
                 WHERE id=?1 AND (name_weight, name_date) < (?4, ?5)",
            )?
            .execute(params![person, name, words, weight, mail.date.max(0)])?;
        }
        c.prepare_cached("INSERT OR IGNORE INTO mail_people VALUES(?1,?2,?3,?4)")?
            .execute(params![mail.message, person, written, counted])?;
    }
    Ok(())
}

fn index_batch(tx: &Transaction<'_>, size: u32) -> Result<bool> {
    let todo: Option<i64> = tx
        .query_row(
            "SELECT CAST(value AS INTEGER) FROM meta WHERE key='people_todo'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let Some(todo) = todo else { return Ok(false) };
    let mut statement = tx.prepare_cached(
        "SELECT id,account_id,folder_id,date,gone,from_name,from_email,to_list,cc_list,reply_list
         FROM messages WHERE id<=?1 ORDER BY id DESC LIMIT ?2",
    )?;
    let mut rows = statement.query(params![todo, size])?;
    let (mut done, mut last) = (0, todo);
    while let Some(r) = rows.next()? {
        let list = |i| r.get::<_, String>(i).map(|t| decode_addresses(&t));
        last = r.get(0)?;
        done += 1;
        record(
            tx,
            &Mail {
                message: last,
                account: r.get(1)?,
                folder: r.get(2)?,
                date: r.get(3)?,
                gone: r.get(4)?,
                from: &Address {
                    name: r.get(5)?,
                    email: r.get(6)?,
                },
                to: &list(7)?,
                cc: &list(8)?,
                bcc: &[],
                reply_to: &list(9)?,
            },
        )?;
    }
    if done < size {
        tx.execute("DELETE FROM meta WHERE key='people_todo'", [])?;
        return Ok(false);
    }
    tx.execute(
        "UPDATE meta SET value=?1 WHERE key='people_todo'",
        [last - 1],
    )?;
    Ok(true)
}

impl Store {
    /// Takes in a batch of the mail saved before suggestions existed, newest first.
    /// `false` when none is left.
    pub fn index_people(&self, size: u32) -> Result<bool> {
        self.write(|tx| index_batch(tx, size))
    }

    /// Addresses that start with `prefix`, then names with a word that does. Within each,
    /// people written to come first, then the most frequent and recent.
    pub fn suggest_addresses(&self, prefix: &str, limit: usize) -> Result<Vec<Address>> {
        let prefix = fold(prefix.trim_start());
        if prefix.is_empty() {
            return Ok(Vec::new());
        }
        self.read(|c| {
            let found = c
                .prepare_cached(
                    "SELECT email,
                       substr(max(printf('%d%012d', name_weight, name_date) || name), 14),
                       min(instr(folded, ?1) != 1) AS by_name
                     FROM people
                     WHERE seen>0 AND (instr(folded, ?1)=1 OR instr(words, ?2)>0)
                       AND (machine=0 OR (instr(folded, ?1)=1 AND ?3>=machine))
                     GROUP BY email
                     ORDER BY by_name, sum(sent)>0 DESC,
                       (sum(seen) + 2.0*sum(sent)) / (1.0 + max(?4 - max(last), 0) / ?5) DESC,
                       email
                     LIMIT ?6",
                )?
                .query_map(
                    params![
                        prefix,
                        format!(" {prefix}"),
                        prefix.chars().count() as i64,
                        super::now(),
                        RECENT,
                        limit.min(100) as i64,
                    ],
                    |r| {
                        Ok(Address {
                            email: r.get(0)?,
                            name: r.get(1)?,
                        })
                    },
                )?
                .collect::<std::result::Result<_, _>>()?;
            Ok(found)
        })
    }
}
