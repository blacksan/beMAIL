//! SQLite + FTS5 mail store. Every method may block; call it off the UI thread.

mod seed;
#[cfg(test)]
mod tests;

use std::path::Path;

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};

pub use seed::{SEED_VERSION, Seed, seed};

pub const ACCOUNTS: [(&str, &str, &str); 4] = [
    ("Personal", "Gmail", "personal@example.com"),
    ("Work", "Outlook", "work@example.com"),
    ("Studio", "IMAP", "hello@example.org"),
    ("Old mailbox", "POP3", "old@example.net"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Scope {
    #[default]
    AllInboxes,
    Starred,
    Drafts,
    Outbox,
    Inbox(u8),
    AllMail(u8),
    Contracts(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Chip {
    #[default]
    All,
    Unread,
    Work,
    Personal,
}

#[derive(Clone, Default, Debug)]
pub struct ViewQuery {
    pub scope: Scope,
    pub chip: Chip,
    pub search: String,
    pub oldest_first: bool,
}

/// What one list row needs.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: i64,
    pub sender: String,
    pub colour: u32,
    pub subject: String,
    pub preview: String,
    pub time: String,
    pub unread: bool,
    pub attachment: bool,
    pub starred: bool,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub row: Row,
    pub account: u8,
    pub email: String,
    pub to_line: String,
    pub body: String,
    pub html: Option<String>,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Counts {
    pub unread_inboxes: i64,
    pub starred: i64,
    pub drafts: i64,
    pub outbox: i64,
    pub unread_by_account: [i64; 4],
}

const ROW_COLUMNS: &str =
    "id, sender, colour, subject, preview, time_label, unread, attachment, starred";

fn read_row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        id: r.get(0)?,
        sender: r.get(1)?,
        colour: r.get(2)?,
        subject: r.get(3)?,
        preview: r.get(4)?,
        time: r.get(5)?,
        unread: r.get(6)?,
        attachment: r.get(7)?,
        starred: r.get(8)?,
    })
}

/// Turns typed text into an FTS5 prefix query, or `None` when there is nothing to match.
fn fts_query(text: &str) -> Option<String> {
    let terms: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\"*"))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            conn: Connection::open(path)?,
        })
    }

    pub fn total(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT count(*) FROM messages", [], |r| r.get(0))?)
    }

    /// Ids of every message in the view, newest first. Ids rise with time, so
    /// ordering by id is ordering by date.
    pub fn ids(&self, query: &ViewQuery) -> Result<Vec<i64>> {
        let mut clauses: Vec<String> = Vec::new();
        let mut args: Vec<String> = Vec::new();
        match query.scope {
            Scope::AllInboxes => clauses.push("folder = 'inbox'".into()),
            Scope::Starred => clauses.push("starred = 1 AND folder NOT IN ('spam','trash')".into()),
            Scope::Drafts => clauses.push("folder = 'drafts'".into()),
            Scope::Outbox => clauses.push("folder = 'outbox'".into()),
            Scope::Inbox(a) => clauses.push(format!("folder = 'inbox' AND account = {a}")),
            Scope::AllMail(a) => clauses.push(format!(
                "account = {a} AND folder NOT IN ('spam','trash','drafts','outbox')"
            )),
            Scope::Contracts(a) => clauses.push(format!("folder = 'contracts' AND account = {a}")),
        }
        match query.chip {
            Chip::All => {}
            Chip::Unread => clauses.push("unread = 1".into()),
            Chip::Work => clauses.push("account = 1".into()),
            Chip::Personal => clauses.push("account = 0".into()),
        }
        if let Some(fts) = fts_query(&query.search) {
            clauses.push("id IN (SELECT rowid FROM search WHERE search MATCH ?)".into());
            args.push(fts);
        }
        let order = if query.oldest_first { "ASC" } else { "DESC" };
        let sql = format!(
            "SELECT id FROM messages WHERE {} ORDER BY id {order}",
            clauses.join(" AND ")
        );
        let mut statement = self.conn.prepare_cached(&sql)?;
        let ids = statement
            .query_map(params_from_iter(args), |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        Ok(ids)
    }

    /// One page of rows, in the order of `ids`.
    pub fn rows(&self, ids: &[i64]) -> Result<Vec<Row>> {
        let mut statement = self
            .conn
            .prepare_cached(&format!("SELECT {ROW_COLUMNS} FROM messages WHERE id = ?"))?;
        ids.iter()
            .map(|id| Ok(statement.query_row([id], read_row)?))
            .collect()
    }

    pub fn message(&self, id: i64) -> Result<Option<Message>> {
        let sql = format!(
            "SELECT {ROW_COLUMNS}, account, email, to_line, body, html FROM messages WHERE id = ?"
        );
        Ok(self
            .conn
            .query_row(&sql, [id], |r| {
                Ok(Message {
                    row: read_row(r)?,
                    account: r.get(9)?,
                    email: r.get(10)?,
                    to_line: r.get(11)?,
                    body: r.get(12)?,
                    html: r.get(13)?,
                })
            })
            .optional()?)
    }

    pub fn mark_read(&self, id: i64) -> Result<()> {
        self.conn
            .execute("UPDATE messages SET unread = 0 WHERE id = ?", [id])?;
        Ok(())
    }

    pub fn move_to(&self, id: i64, folder: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE messages SET folder = ? WHERE id = ?",
            params![folder, id],
        )?;
        Ok(())
    }

    pub fn counts(&self) -> Result<Counts> {
        let one = |sql: &str| -> Result<i64> { Ok(self.conn.query_row(sql, [], |r| r.get(0))?) };
        let mut counts = Counts {
            unread_inboxes: one(
                "SELECT count(*) FROM messages WHERE unread = 1 AND folder = 'inbox'",
            )?,
            starred: one(
                "SELECT count(*) FROM messages WHERE starred = 1 AND folder NOT IN ('spam','trash')",
            )?,
            drafts: one("SELECT count(*) FROM messages WHERE folder = 'drafts'")?,
            outbox: one("SELECT count(*) FROM messages WHERE folder = 'outbox'")?,
            unread_by_account: [0; 4],
        };
        let mut statement = self.conn.prepare_cached(
            "SELECT account, count(*) FROM messages WHERE unread = 1 AND folder = 'inbox' GROUP BY account",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let account: usize = row.get(0)?;
            if let Some(slot) = counts.unread_by_account.get_mut(account) {
                *slot = row.get(1)?;
            }
        }
        Ok(counts)
    }
}
