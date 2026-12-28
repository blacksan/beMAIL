//! Drafts and the outbox. A draft is queued (1) until the sender takes it, and marked as
//! sending (2) just before the server is told the message is complete. A draft found in
//! that state after a crash may have been delivered, so it is never sent again by itself.

use std::fs;
use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, Row, params};

use super::accounts::find_role;
use super::messages::{NewMessage, decode_addresses, encode_addresses, insert};
use super::ops::create_role_folder;
use super::{Store, create_private_dir, io_error};
use crate::api::{
    AccountId, ComposeKind, Draft, DraftId, Error, FolderRole, Message, MessageId, MessageRow,
    Query, Result, Timestamp,
};
use crate::mime;

pub(crate) struct QueuedDraft {
    pub id: DraftId,
    pub account: AccountId,
    pub token: i64,
    pub send_at: Timestamp,
    pub attempts: u32,
    pub draft: Draft,
}

/// The built message of a queued draft.
pub(crate) struct Outgoing {
    pub bytes: Vec<u8>,
    pub message_id: String,
}

const COLUMNS: &str = "id,account_id,kind,source,to_list,cc_list,bcc_list,subject,body_text,body_html,attachments,token,send_at,attempts,message_id,state,updated,error";

fn encode_paths(paths: &[PathBuf]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in paths {
        #[cfg(unix)]
        out.extend_from_slice(std::os::unix::ffi::OsStrExt::as_bytes(p.as_os_str()));
        #[cfg(not(unix))]
        out.extend_from_slice(p.to_string_lossy().as_bytes());
        out.push(0);
    }
    out
}

fn decode_paths(bytes: &[u8]) -> Vec<PathBuf> {
    bytes
        .split(|&b| b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| {
            #[cfg(unix)]
            return PathBuf::from(<std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(p));
            #[cfg(not(unix))]
            return PathBuf::from(String::from_utf8_lossy(p).into_owned());
        })
        .collect()
}

fn queued(r: &Row<'_>) -> rusqlite::Result<QueuedDraft> {
    let kind = match r.get::<_, i64>(2)? {
        1 => ComposeKind::Reply,
        2 => ComposeKind::ReplyAll,
        3 => ComposeKind::Forward,
        _ => ComposeKind::New,
    };
    Ok(QueuedDraft {
        id: r.get(0)?,
        account: r.get(1)?,
        token: r.get(11)?,
        send_at: r.get(12)?,
        attempts: r.get(13)?,
        draft: Draft {
            id: Some(r.get(0)?),
            account: r.get(1)?,
            kind,
            source: r.get(3)?,
            to: decode_addresses(&r.get::<_, String>(4)?),
            cc: decode_addresses(&r.get::<_, String>(5)?),
            bcc: decode_addresses(&r.get::<_, String>(6)?),
            subject: r.get(7)?,
            text: r.get(8)?,
            html: r.get(9)?,
            attachments: decode_paths(&r.get::<_, Vec<u8>>(10)?),
        },
    })
}

fn state_of(c: &Connection, id: DraftId) -> Result<Option<i64>> {
    Ok(
        c.query_row("SELECT state FROM drafts WHERE id=?1", [id], |r| r.get(0))
            .optional()?,
    )
}

pub(crate) fn outbox_row(c: &Connection, id: DraftId) -> Result<Option<MessageRow>> {
    Ok(c.query_row(
        "SELECT d.account_id,a.display_name,a.email,d.subject,d.body_text,d.updated,length(d.attachments)
         FROM drafts d JOIN accounts a ON a.id=d.account_id WHERE d.id=?1 AND d.state!=0",
        [id],
        |r| {
            Ok(MessageRow {
                id: -id,
                account: r.get(0)?,
                from: crate::api::Address {
                    name: r.get(1)?,
                    email: r.get(2)?,
                },
                subject: r.get(3)?,
                preview: mime::preview(&r.get::<_, String>(4)?),
                date: r.get(5)?,
                unread: false,
                starred: false,
                has_attachments: r.get::<_, i64>(6)? > 0,
            })
        },
    )
    .optional()?)
}

pub(crate) fn outbox_message(c: &Connection, id: DraftId) -> Result<Message> {
    let row = outbox_row(c, id)?.ok_or(Error::NotFound)?;
    let d = c.query_row(
        &format!("SELECT {COLUMNS} FROM drafts WHERE id=?1"),
        [id],
        queued,
    )?;
    Ok(Message {
        row,
        folder: 0,
        to: d.draft.to,
        cc: d.draft.cc,
        reply_to: Vec::new(),
        text: d.draft.text,
        html: d.draft.html,
        attachments: Vec::new(),
    })
}

impl Store {
    pub fn outbox_ids(&self, query: &Query) -> Result<Vec<MessageId>> {
        let needle = query.search.trim().to_lowercase();
        let direction = if query.oldest_first { "ASC" } else { "DESC" };
        if query.unread_only {
            return Ok(Vec::new());
        }
        self.read(|c| {
            let found = c
                .prepare_cached(&format!(
                    "SELECT {COLUMNS} FROM drafts WHERE state!=0 ORDER BY updated {direction}, id {direction}"
                ))?
                .query_map([], queued)?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(found
                .into_iter()
                .filter(|d| query.account.is_none_or(|a| a == d.account))
                .filter(|d| {
                    needle.is_empty()
                        || d.draft.subject.to_lowercase().contains(&needle)
                        || d.draft.text.to_lowercase().contains(&needle)
                })
                .map(|d| -d.id)
                .collect())
        })
    }

    pub fn save_draft(&self, d: &Draft) -> Result<DraftId> {
        self.write(|tx| {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM accounts WHERE id=?1)",
                [d.account],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(Error::NotFound);
            }
            let id = match d.id {
                Some(id) => match state_of(tx, id)? {
                    None => return Err(Error::NotFound),
                    Some(0) => id,
                    Some(_) => {
                        return Err(Error::Invalid {
                            field: "draft",
                            reason: "it is being sent".into(),
                        });
                    }
                },
                None => {
                    tx.execute(
                        "INSERT INTO drafts(account_id,kind,to_list,cc_list,bcc_list,subject,body_text,attachments,updated)
                         VALUES(?1,0,'','','','','',x'',0)",
                        [d.account],
                    )?;
                    tx.last_insert_rowid()
                }
            };
            let kind = match d.kind {
                ComposeKind::New => 0,
                ComposeKind::Reply => 1,
                ComposeKind::ReplyAll => 2,
                ComposeKind::Forward => 3,
            };
            tx.execute(
                "UPDATE drafts SET account_id=?2,kind=?3,source=?4,to_list=?5,cc_list=?6,bcc_list=?7,subject=?8,
                 body_text=?9,body_html=?10,attachments=?11,updated=?12,error=NULL WHERE id=?1",
                params![
                    id,
                    d.account,
                    kind,
                    d.source,
                    encode_addresses(&d.to),
                    encode_addresses(&d.cc),
                    encode_addresses(&d.bcc),
                    d.subject,
                    d.text,
                    d.html,
                    encode_paths(&d.attachments),
                    super::now(),
                ],
            )?;
            Ok(id)
        })
    }

    pub fn drafts(&self) -> Result<Vec<Draft>> {
        self.read(|c| {
            let found = c
                .prepare_cached(&format!(
                    "SELECT {COLUMNS} FROM drafts WHERE state=0 ORDER BY updated DESC, id DESC"
                ))?
                .query_map([], queued)?
                .map(|r| r.map(|q| q.draft))
                .collect::<std::result::Result<_, _>>()?;
            Ok(found)
        })
    }

    pub fn draft_error(&self, id: DraftId) -> Result<Option<String>> {
        self.read(|c| Ok(c.query_row("SELECT error FROM drafts WHERE id=?1", [id], |r| r.get(0))?))
    }

    fn draft_dir(&self, id: DraftId) -> PathBuf {
        self.dir.join("out").join(id.to_string())
    }

    pub fn delete_draft(&self, id: DraftId) -> Result<()> {
        self.write(|tx| {
            if state_of(tx, id)? == Some(2) {
                return Err(Error::Invalid {
                    field: "draft",
                    reason: "it is being sent".into(),
                });
            }
            tx.execute("DELETE FROM drafts WHERE id=?1", [id])?;
            Ok(())
        })?;
        let _ = fs::remove_dir_all(self.draft_dir(id));
        Ok(())
    }

    /// Removes the files of drafts that no longer exist.
    pub fn clean_outbox_files(&self) -> Result<()> {
        for entry in fs::read_dir(self.dir.join("out")).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            let keep = match entry.file_name().to_string_lossy().parse::<i64>() {
                Ok(id) => self.read(|c| state_of(c, id))?.is_some(),
                Err(_) => false,
            };
            if !keep {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
        Ok(())
    }

    /// Copies the attachments, so that the message no longer depends on files that may
    /// change, and returns where the copies are.
    pub fn keep_attachments(&self, id: DraftId, paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
        let base = self.draft_dir(id);
        create_private_dir(&base)?;
        let fresh = base.join(super::random_hex());
        let mut out = Vec::new();
        for (i, path) in paths.iter().enumerate() {
            let invalid = |reason: String| Error::Invalid {
                field: "attachments",
                reason,
            };
            let name = path
                .file_name()
                .ok_or_else(|| invalid("that is not a file".into()))?;
            let dir = fresh.join(i.to_string());
            create_private_dir(&fresh)?;
            create_private_dir(&dir)?;
            let to = dir.join(name);
            let mut from = fs::File::open(path)
                .map_err(|e| invalid(format!("{}: {e}", name.to_string_lossy())))?;
            let mut file = super::create_private_file(&to)?;
            std::io::copy(&mut from, &mut file).map_err(io_error)?;
            file.sync_all().map_err(io_error)?;
            out.push(to);
        }
        Ok(out)
    }

    /// Freezes the built message and puts the draft in the outbox.
    pub fn queue_draft(
        &self,
        id: DraftId,
        outgoing: &Outgoing,
        attachments: &[PathBuf],
        send_at: Timestamp,
    ) -> Result<()> {
        let dir = self.draft_dir(id);
        create_private_dir(&dir)?;
        let temp = dir.join("message.tmp");
        let mut file = super::create_private_file(&temp)?;
        std::io::Write::write_all(&mut file, &outgoing.bytes)
            .and_then(|()| file.sync_all())
            .map_err(io_error)?;
        fs::rename(&temp, dir.join("message.eml")).map_err(io_error)?;
        self.write(|tx| {
            let changed = tx.execute(
                "UPDATE drafts SET state=1, token=token+1, send_at=?2, attempts=0, error=NULL, message_id=?3, attachments=?4, updated=?5
                 WHERE id=?1 AND state=0",
                params![id, send_at, outgoing.message_id, encode_paths(attachments), super::now()],
            )?;
            if changed == 0 {
                return Err(Error::Invalid {
                    field: "draft",
                    reason: "it is already being sent".into(),
                });
            }
            Ok(())
        })?;
        // Older attachment copies are no longer referred to.
        for entry in fs::read_dir(&dir).map_err(io_error)?.flatten() {
            let path = entry.path();
            if path.is_dir() && !attachments.iter().any(|a| a.starts_with(&path)) {
                let _ = fs::remove_dir_all(path);
            }
        }
        Ok(())
    }

    pub fn outgoing_bytes(&self, id: DraftId) -> Result<Vec<u8>> {
        fs::read(self.draft_dir(id).join("message.eml")).map_err(io_error)
    }

    pub fn next_queued(&self) -> Result<Option<QueuedDraft>> {
        self.read(|c| {
            Ok(c.query_row(
                &format!("SELECT {COLUMNS} FROM drafts WHERE state=1 ORDER BY send_at, id LIMIT 1"),
                [],
                queued,
            )
            .optional()?)
        })
    }

    /// Whether mail is on its way out right now.
    pub fn outbox_busy(&self) -> Result<bool> {
        self.read(|c| {
            Ok(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM drafts WHERE state=2 OR (state=1 AND send_at<=?1))",
                [super::now()],
                |r| r.get(0),
            )?)
        })
    }

    /// Makes queued mail due now, such as when the user asks for a sync.
    pub fn hurry_retries(&self) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE drafts SET send_at=?1 WHERE state=1 AND attempts>0 AND send_at>?1",
                [super::now()],
            )?;
            Ok(())
        })
    }

    /// The point of no return. `false` if the user took the message back.
    pub fn begin_data(&self, id: DraftId, token: i64) -> Result<bool> {
        self.write(|tx| {
            Ok(tx.execute(
                "UPDATE drafts SET state=2 WHERE id=?1 AND token=?2 AND state=1",
                params![id, token],
            )? == 1)
        })
    }

    pub fn retry_draft(
        &self,
        id: DraftId,
        token: i64,
        send_at: Timestamp,
        attempts: u32,
        error: &Error,
    ) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE drafts SET state=1, send_at=?3, attempts=?4, error=?5 WHERE id=?1 AND token=?2 AND state!=0",
                params![id, token, send_at, attempts, error.to_string()],
            )?;
            Ok(())
        })
    }

    /// Back to drafts, with the reason. `false` if it was not in the outbox any more.
    pub fn fail_draft(&self, id: DraftId, token: i64, error: &str) -> Result<bool> {
        self.write(|tx| {
            Ok(tx.execute(
                "UPDATE drafts SET state=0, token=token+1, error=?3, updated=?4 WHERE id=?1 AND token=?2 AND state!=0",
                params![id, token, error, super::now()],
            )? == 1)
        })
    }

    pub fn cancel_send(&self, id: DraftId) -> Result<bool> {
        self.write(|tx| match state_of(tx, id)? {
            None | Some(2) => Ok(false),
            Some(0) => Ok(true),
            Some(_) => {
                tx.execute("UPDATE drafts SET state=0, token=token+1 WHERE id=?1", [id])?;
                Ok(true)
            }
        })
    }

    /// The server took the message: record the copy in Sent and drop the draft, in one go.
    pub fn draft_sent(&self, id: DraftId, copy: Option<(NewMessage, bool)>) -> Result<()> {
        self.write(|tx| {
            if let Some((mut message, upload)) = copy {
                let account = message.place.account;
                let folder = match find_role(tx, account, FolderRole::Sent)? {
                    Some(f) => f,
                    None => create_role_folder(tx, account, FolderRole::Sent)?,
                };
                message.place.folder = folder;
                let row = insert(tx, &message)?;
                if upload {
                    tx.execute(
                        "INSERT INTO ops(account_id,kind,message,folder_id,uidvalidity,dest_id,message_id,size) VALUES(?1,4,?2,?3,0,?3,?4,?5)",
                        params![account, row, folder, message.parsed.message_id, message.place.size as i64],
                    )?;
                }
            }
            tx.execute("DELETE FROM drafts WHERE id=?1", [id])?;
            Ok(())
        })?;
        let _ = fs::remove_dir_all(self.draft_dir(id));
        Ok(())
    }

    /// Drafts that were being sent when the engine last stopped.
    pub fn recover_sending(&self, error: &str) -> Result<Vec<(AccountId, String)>> {
        self.write(|tx| {
            let found = tx
                .prepare("SELECT account_id,subject FROM drafts WHERE state=2")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            tx.execute(
                "UPDATE drafts SET state=0, token=token+1, error=?1 WHERE state=2",
                [error],
            )?;
            Ok(found)
        })
    }
}
