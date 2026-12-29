//! Messages: saving, listing, searching and threading.

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params, params_from_iter};

use super::accounts::{find_role, role_code};
use super::{Store, people};
use crate::api::{
    Address, Attachment, AttachmentId, Counts, Error, FolderId, FolderRole, Message, MessageId,
    MessageRow, Query, Result, Scope,
};
use crate::mime::{self, Parsed};

pub(crate) fn encode_addresses(list: &[Address]) -> String {
    list.iter()
        .map(|a| {
            format!(
                "{}\t{}\n",
                mime::one_line(&a.email),
                mime::one_line(&a.name)
            )
        })
        .collect()
}

pub(crate) fn decode_addresses(text: &str) -> Vec<Address> {
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(email, name)| Address {
            email: email.into(),
            name: name.into(),
        })
        .collect()
}

pub(crate) struct Placement {
    pub account: i64,
    pub folder: FolderId,
    pub uid: Option<u32>,
    pub unread: bool,
    pub starred: bool,
    /// Flagged `\Deleted` on the server: kept but not shown.
    pub gone: bool,
    pub size: u64,
}

pub(crate) struct NewMessage {
    pub place: Placement,
    pub parsed: Parsed,
    pub has_attachments: bool,
    /// The raw message's file name, if the whole message has been downloaded.
    pub raw: Option<String>,
}

fn search_text(c: &Connection, id: MessageId, p: &Parsed) -> Result<()> {
    let people = |list: &[Address]| {
        list.iter()
            .map(|a| format!("{} {}", a.name, a.email))
            .collect::<Vec<_>>()
            .join(" ")
    };
    c.prepare_cached("DELETE FROM search WHERE rowid=?1")?
        .execute([id])?;
    let body: String = p.text.chars().take(2_000_000).collect();
    c.prepare_cached(
        "INSERT INTO search(rowid,sender,recipients,subject,body) VALUES(?1,?2,?3,?4,?5)",
    )?
    .execute(params![
        id,
        format!("{} {}", p.from.name, p.from.email),
        format!("{} {}", people(&p.to), people(&p.cc)),
        p.subject,
        body
    ])?;
    Ok(())
}

/// Records a downloaded body on an existing row.
fn set_body(c: &Connection, id: MessageId, p: &Parsed, raw: &str) -> Result<()> {
    c.execute(
        "UPDATE messages SET raw=?2, body_text=?3, body_html=?4, preview=?5, has_attachments=?6 WHERE id=?1",
        params![id, raw, p.text, p.html, mime::preview(&p.text), !p.attachments.is_empty()],
    )?;
    c.execute("DELETE FROM attachments WHERE message=?1", [id])?;
    for a in &p.attachments {
        c.prepare_cached(
            "INSERT INTO attachments(message,part,name,mime_type,size) VALUES(?1,?2,?3,?4,?5)",
        )?
        .execute(params![id, a.part, a.name, a.mime_type, a.size as i64])?;
    }
    search_text(c, id, p)
}

fn assign_thread(
    tx: &Transaction<'_>,
    id: MessageId,
    account: i64,
    p: &Parsed,
    date: i64,
) -> Result<()> {
    let mut threads: Vec<i64> = Vec::new();
    let collect = |threads: &mut Vec<i64>, sql: &str, value: &str| -> Result<()> {
        let found = tx
            .prepare_cached(sql)?
            .query_map(params![account, value, id], |r| r.get::<_, i64>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        threads.extend(found);
        Ok(())
    };
    const BY_ID: &str =
        "SELECT DISTINCT thread_id FROM messages WHERE account_id=?1 AND message_id=?2 AND id!=?3";
    const BY_REF: &str = "SELECT DISTINCT m.thread_id FROM msg_refs r JOIN messages m ON m.id=r.message WHERE r.account_id=?1 AND r.ref=?2 AND m.id!=?3";
    if !p.message_id.is_empty() {
        collect(&mut threads, BY_ID, &p.message_id)?;
        collect(&mut threads, BY_REF, &p.message_id)?;
    }
    for reference in &p.references {
        collect(&mut threads, BY_ID, reference)?;
        // Two replies to a message we do not have belong together.
        collect(&mut threads, BY_REF, reference)?;
    }
    let (base, reply) = mime::base_subject(&p.subject);
    // Subject alone is weak evidence: only for replies, soon after, between the same people.
    if threads.is_empty() && reply && !base.is_empty() {
        let near = tx
            .prepare_cached(
                "SELECT thread_id, from_email, to_list FROM messages WHERE account_id=?1 AND base_subject=?2
                 AND date BETWEEN ?3 AND ?4 AND id!=?5 ORDER BY date DESC LIMIT 20",
            )?
            .query_map(
                params![account, base, date - 30 * 86400, date + 30 * 86400, id],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
            )?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let wrote_to = |email: &str, list: &[Address]| {
            !email.is_empty() && list.iter().any(|a| a.email.eq_ignore_ascii_case(email))
        };
        if let Some((thread, ..)) = near.iter().find(|(_, from, to)| {
            wrote_to(from, &p.to)
                || wrote_to(&p.from.email, &decode_addresses(to))
                || (!from.is_empty() && from.eq_ignore_ascii_case(&p.from.email))
        }) {
            threads.push(*thread);
        }
    }
    threads.sort_unstable();
    threads.dedup();
    let thread = threads.first().copied().unwrap_or(id);
    for other in threads.iter().skip(1) {
        tx.execute(
            "UPDATE messages SET thread_id=?1 WHERE thread_id=?2",
            params![thread, other],
        )?;
    }
    tx.execute(
        "UPDATE messages SET thread_id=?1 WHERE id=?2",
        params![thread, id],
    )?;
    Ok(())
}

pub(crate) fn insert(tx: &Transaction<'_>, m: &NewMessage) -> Result<MessageId> {
    let p = &m.parsed;
    let place = &m.place;
    let date = p.date.unwrap_or_else(super::now);
    tx.prepare_cached(
        "INSERT INTO messages(account_id,folder_id,uid,message_id,subject,base_subject,from_name,from_email,
         to_list,cc_list,reply_list,date,unread,starred,gone,has_attachments,size)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
    )?
    .execute(params![
        place.account,
        place.folder,
        place.uid,
        p.message_id,
        p.subject,
        mime::base_subject(&p.subject).0,
        p.from.name,
        p.from.email,
        encode_addresses(&p.to),
        encode_addresses(&p.cc),
        encode_addresses(&p.reply_to),
        date,
        place.unread,
        place.starred,
        place.gone,
        m.has_attachments,
        place.size as i64,
    ])?;
    let id = tx.last_insert_rowid();
    for reference in &p.references {
        tx.prepare_cached("INSERT INTO msg_refs VALUES(?1,?2,?3)")?
            .execute(params![id, place.account, reference])?;
    }
    assign_thread(tx, id, place.account, p, date)?;
    people::record(
        tx,
        &people::Mail {
            message: id,
            account: place.account,
            folder: place.folder,
            date,
            gone: place.gone,
            from: &p.from,
            to: &p.to,
            cc: &p.cc,
            bcc: &p.bcc,
            reply_to: &p.reply_to,
        },
    )?;
    match &m.raw {
        Some(raw) => set_body(tx, id, p, raw)?,
        None => search_text(tx, id, p)?,
    }
    Ok(id)
}

const ROW: &str = "SELECT id,account_id,from_name,from_email,subject,preview,date,unread,starred,has_attachments FROM messages";

fn row(r: &Row<'_>) -> rusqlite::Result<MessageRow> {
    Ok(MessageRow {
        id: r.get(0)?,
        account: r.get(1)?,
        from: Address {
            name: r.get(2)?,
            email: r.get(3)?,
        },
        subject: r.get(4)?,
        preview: r.get(5)?,
        date: r.get(6)?,
        unread: r.get(7)?,
        starred: r.get(8)?,
        has_attachments: r.get(9)?,
    })
}

/// The words of a search, each matching the start of a word.
fn match_expression(search: &str) -> String {
    search
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(20)
        .map(|w| format!("\"{w}\"*"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) struct Location {
    pub account: i64,
    pub folder: FolderId,
    pub uid: Option<u32>,
    pub uidvalidity: u32,
    pub raw: Option<String>,
    pub message_id: String,
    pub size: u64,
}

pub(crate) fn location(c: &Connection, id: MessageId) -> Result<Option<Location>> {
    Ok(c.prepare_cached(
        "SELECT m.account_id,m.folder_id,m.uid,f.uidvalidity,m.raw,m.message_id,m.size
         FROM messages m JOIN folders f ON f.id=m.folder_id WHERE m.id=?1",
    )?
    .query_row([id], |r| {
        Ok(Location {
            account: r.get(0)?,
            folder: r.get(1)?,
            uid: r.get(2)?,
            uidvalidity: r.get(3)?,
            raw: r.get(4)?,
            message_id: r.get(5)?,
            size: r.get::<_, i64>(6)? as u64,
        })
    })
    .optional()?)
}

impl Store {
    pub fn location(&self, id: MessageId) -> Result<Location> {
        self.read(|c| location(c, id)?.ok_or(Error::NotFound))
    }

    /// Records the downloaded body of a message that had only headers. `false` if the
    /// message went away meanwhile.
    pub fn save_body(&self, id: MessageId, parsed: &Parsed, raw: &str) -> Result<bool> {
        self.write(|tx| {
            match location(tx, id)? {
                None => {
                    tx.execute("INSERT INTO dead_files VALUES(?1)", [raw])?;
                    return Ok(false);
                }
                // Downloaded twice at once: the first stays, so attachment ids do too.
                Some(l) if l.raw.is_some() => {
                    tx.execute("INSERT INTO dead_files VALUES(?1)", [raw])?;
                    return Ok(true);
                }
                Some(_) => {}
            }
            set_body(tx, id, parsed, raw)?;
            Ok(true)
        })
    }

    pub fn list(&self, query: &Query) -> Result<Vec<MessageId>> {
        let direction = if query.oldest_first { "ASC" } else { "DESC" };
        let mut sql = String::new();
        let mut values: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        let outbox = query.scope == Scope::Outbox;
        if outbox {
            return self.outbox_ids(query);
        }
        sql.push_str("SELECT id FROM messages WHERE gone=0");
        match query.scope {
            Scope::AllInboxes => {
                sql.push_str(" AND folder_id IN (SELECT f.id FROM folders f JOIN accounts a ON a.id=f.account_id WHERE f.role=0");
                if query.account.is_none() {
                    sql.push_str(" AND a.in_all=1");
                } else {
                    sql.push_str(" AND a.id=?");
                    values.push(Box::new(query.account));
                }
                sql.push(')');
            }
            Scope::Starred => {
                sql.push_str(" AND starred=1 AND folder_id NOT IN (SELECT id FROM folders WHERE role IN (?,?))");
                values.push(Box::new(role_code(FolderRole::Spam)));
                values.push(Box::new(role_code(FolderRole::Trash)));
            }
            Scope::Folder(folder) => {
                sql.push_str(" AND folder_id=?");
                values.push(Box::new(folder));
            }
            Scope::Outbox => unreachable!("handled above"),
        }
        if let Some(account) = query.account {
            sql.push_str(" AND account_id=?");
            values.push(Box::new(account));
        }
        if query.unread_only {
            sql.push_str(" AND unread=1");
        }
        if !query.search.trim().is_empty() {
            let expression = match_expression(&query.search);
            if expression.is_empty() {
                return Ok(Vec::new());
            }
            sql.push_str(" AND id IN (SELECT rowid FROM search WHERE search MATCH ?)");
            values.push(Box::new(expression));
        }
        sql.push_str(&format!(" ORDER BY date {direction}, id {direction}"));
        self.read(|c| {
            let ids = c
                .prepare_cached(&sql)?
                .query_map(params_from_iter(values.iter().map(|v| v.as_ref())), |r| {
                    r.get(0)
                })?
                .collect::<std::result::Result<_, _>>()?;
            Ok(ids)
        })
    }

    pub fn rows(&self, ids: &[MessageId]) -> Result<Vec<MessageRow>> {
        self.read(|c| {
            let mut statement = c.prepare_cached(&format!("{ROW} WHERE id=?1 AND gone=0"))?;
            let mut out = Vec::with_capacity(ids.len());
            for &id in ids {
                if id < 0 {
                    out.extend(super::drafts::outbox_row(c, -id)?);
                } else if let Some(r) = statement.query_row([id], row).optional()? {
                    out.push(r);
                }
            }
            Ok(out)
        })
    }

    pub fn message(&self, id: MessageId) -> Result<Message> {
        self.read(|c| {
            if id < 0 {
                return super::drafts::outbox_message(c, -id);
            }
            let row = c.query_row(&format!("{ROW} WHERE id=?1 AND gone=0"), [id], row)?;
            let mut message = c.query_row(
                "SELECT folder_id,to_list,cc_list,reply_list,body_text,body_html FROM messages WHERE id=?1",
                [id],
                |r| {
                    Ok(Message {
                        row: row.clone(),
                        folder: r.get(0)?,
                        to: decode_addresses(&r.get::<_, String>(1)?),
                        cc: decode_addresses(&r.get::<_, String>(2)?),
                        reply_to: decode_addresses(&r.get::<_, String>(3)?),
                        text: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                        html: r.get(5)?,
                        attachments: Vec::new(),
                    })
                },
            )?;
            message.attachments = c
                .prepare_cached("SELECT id,name,mime_type,size FROM attachments WHERE message=?1 ORDER BY id")?
                .query_map([id], |r| {
                    Ok(Attachment {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        mime_type: r.get(2)?,
                        size: r.get::<_, i64>(3)? as u64,
                    })
                })?
                .collect::<std::result::Result<_, _>>()?;
            Ok(message)
        })
    }

    /// The message an attachment belongs to, and its part number.
    pub fn attachment(&self, id: AttachmentId) -> Result<(MessageId, u32)> {
        self.read(|c| {
            Ok(c.query_row(
                "SELECT message,part FROM attachments WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?)
        })
    }

    pub fn conversation(&self, id: MessageId) -> Result<Vec<MessageRow>> {
        self.read(|c| {
            let (thread, account, own, folder): (i64, i64, String, FolderId) = c.query_row(
                "SELECT thread_id,account_id,message_id,folder_id FROM messages WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
            let found = c
                .prepare_cached(
                    "SELECT m.id, m.message_id FROM messages m JOIN folders f ON f.id=m.folder_id
                     WHERE m.thread_id=?1 AND m.account_id=?2 AND m.id!=?3 AND m.gone=0
                     AND (f.role NOT IN (4,5) OR m.folder_id=?4)
                     ORDER BY m.date DESC, m.id DESC",
                )?
                .query_map(params![thread, account, id, folder], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let mut seen = std::collections::HashSet::from([own]);
            let mut statement = c.prepare_cached(&format!("{ROW} WHERE id=?1"))?;
            let mut out = Vec::new();
            for (other, message_id) in found {
                // The same mail can sit in several folders.
                if message_id.is_empty() || seen.insert(message_id) {
                    out.push(statement.query_row([other], row)?);
                }
            }
            Ok(out)
        })
    }

    pub fn counts(&self) -> Result<Counts> {
        self.read(|c| {
            Ok(c.query_row(
                "SELECT
                  (SELECT count(*) FROM folders f JOIN accounts a ON a.id=f.account_id JOIN messages m ON m.folder_id=f.id
                   WHERE f.role=0 AND a.in_all=1 AND m.unread=1 AND m.gone=0),
                  (SELECT count(*) FROM messages m JOIN folders f ON f.id=m.folder_id WHERE m.starred=1 AND m.gone=0 AND f.role NOT IN (4,5)),
                  (SELECT count(*) FROM drafts WHERE state=0),
                  (SELECT count(*) FROM drafts WHERE state!=0)",
                [],
                |r| {
                    Ok(Counts {
                        all_inboxes_unread: r.get(0)?,
                        starred: r.get(1)?,
                        drafts: r.get(2)?,
                        outbox: r.get(3)?,
                    })
                },
            )?)
        })
    }

    pub fn role_folder(&self, account: i64, role: FolderRole) -> Result<Option<FolderId>> {
        self.read(|c| find_role(c, account, role))
    }
}
