//! The user's changes, applied here at once and queued for the server, and the parts of
//! syncing that must not undo them.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use super::Store;
use super::accounts::{find_role, folder_by_id, role_code};
use super::messages::{NewMessage, insert, location};
use crate::api::{AccountId, Error, FolderId, FolderRole, MessageId, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpKind {
    Read,
    Star,
    Move,
    Delete,
    Append,
}

impl OpKind {
    fn code(self) -> i64 {
        match self {
            Self::Read => 0,
            Self::Star => 1,
            Self::Move => 2,
            Self::Delete => 3,
            Self::Append => 4,
        }
    }

    fn of(code: i64) -> Self {
        match code {
            0 => Self::Read,
            1 => Self::Star,
            2 => Self::Move,
            3 => Self::Delete,
            _ => Self::Append,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Op {
    pub id: i64,
    pub kind: OpKind,
    pub message: MessageId,
    /// Where the message is on the server.
    pub folder: FolderId,
    pub uid: Option<u32>,
    pub uidvalidity: u32,
    pub dest: FolderId,
    pub value: bool,
    pub message_id: String,
    pub size: u64,
    /// A copy or upload may already have reached the server.
    pub attempted: bool,
}

fn is_pop(c: &Connection, account: AccountId) -> Result<bool> {
    let kind: i64 = c.query_row("SELECT kind FROM accounts WHERE id=?1", [account], |r| {
        r.get(0)
    })?;
    Ok(kind == 3)
}

/// Where the server has the message: a queued move has not happened there yet.
fn server_place(
    c: &Connection,
    id: MessageId,
    folder: FolderId,
    uid: Option<u32>,
    uidvalidity: u32,
) -> Result<(FolderId, Option<u32>, u32)> {
    let moved: Option<(FolderId, u32)> = c
        .query_row(
            "SELECT dest_id, 0 FROM ops WHERE message=?1 AND kind=2 ORDER BY id DESC LIMIT 1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(match moved {
        // Its uid there is filled in when the move has been made.
        Some((dest, _)) => (dest, None, 0),
        None => (folder, uid, uidvalidity),
    })
}

#[allow(clippy::too_many_arguments)]
fn queue(
    tx: &Transaction<'_>,
    account: AccountId,
    kind: OpKind,
    message: MessageId,
    place: (FolderId, Option<u32>, u32),
    dest: FolderId,
    value: bool,
    message_id: &str,
    size: u64,
) -> Result<()> {
    tx.prepare_cached(
        "INSERT INTO ops(account_id,kind,message,folder_id,uid,uidvalidity,dest_id,value,message_id,size)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
    )?
    .execute(params![
        account,
        kind.code(),
        message,
        place.0,
        place.1,
        place.2,
        dest,
        value,
        message_id,
        size as i64
    ])?;
    Ok(())
}

impl Store {
    /// Sets read or starred. Returns the accounts touched.
    pub fn set_flag(&self, ids: &[MessageId], kind: OpKind, value: bool) -> Result<Vec<AccountId>> {
        let (column, stored) = match kind {
            OpKind::Read => ("unread", !value),
            _ => ("starred", value),
        };
        self.write(|tx| {
            let mut accounts = Vec::new();
            for &id in ids {
                let Some(l) = location(tx, id)? else { continue };
                let changed = tx.execute(
                    &format!("UPDATE messages SET {column}=?2 WHERE id=?1 AND {column}!=?2"),
                    params![id, stored],
                )?;
                if changed == 0 {
                    continue;
                }
                if !accounts.contains(&l.account) {
                    accounts.push(l.account);
                }
                if !is_pop(tx, l.account)? {
                    let place = server_place(tx, id, l.folder, l.uid, l.uidvalidity)?;
                    queue(
                        tx,
                        l.account,
                        kind,
                        id,
                        place,
                        0,
                        value,
                        &l.message_id,
                        l.size,
                    )?;
                }
            }
            Ok(accounts)
        })
    }

    fn move_one(tx: &Transaction<'_>, id: MessageId, dest: FolderId) -> Result<Option<AccountId>> {
        let Some(l) = location(tx, id)? else {
            return Ok(None);
        };
        if l.folder == dest {
            return Ok(None);
        }
        let target = folder_by_id(tx, dest)?;
        if target.account != l.account {
            return Err(Error::Unsupported("Moving mail between accounts"));
        }
        if !is_pop(tx, l.account)? {
            let place = server_place(tx, id, l.folder, l.uid, l.uidvalidity)?;
            queue(
                tx,
                l.account,
                OpKind::Move,
                id,
                place,
                dest,
                false,
                &l.message_id,
                l.size,
            )?;
        }
        tx.execute(
            "UPDATE messages SET folder_id=?2, uid=NULL WHERE id=?1",
            params![id, dest],
        )?;
        Ok(Some(l.account))
    }

    pub fn move_to(&self, ids: &[MessageId], dest: FolderId) -> Result<Vec<AccountId>> {
        self.write(|tx| {
            folder_by_id(tx, dest)?;
            let mut accounts = Vec::new();
            for &id in ids {
                if let Some(a) = Self::move_one(tx, id, dest)?
                    && !accounts.contains(&a)
                {
                    accounts.push(a);
                }
            }
            Ok(accounts)
        })
    }

    pub fn move_to_role(&self, ids: &[MessageId], role: FolderRole) -> Result<Vec<AccountId>> {
        self.write(|tx| {
            let mut accounts = Vec::new();
            for &id in ids {
                let Some(l) = location(tx, id)? else { continue };
                let dest = match find_role(tx, l.account, role)? {
                    Some(f) => f,
                    None => create_role_folder(tx, l.account, role)?,
                };
                if Self::move_one(tx, id, dest)?.is_some() && !accounts.contains(&l.account) {
                    accounts.push(l.account);
                }
            }
            Ok(accounts)
        })
    }

    pub fn delete_forever(&self, ids: &[MessageId]) -> Result<Vec<AccountId>> {
        self.write(|tx| {
            let mut accounts = Vec::new();
            for &id in ids {
                let Some(l) = location(tx, id)? else { continue };
                if is_pop(tx, l.account)? {
                    tx.execute("UPDATE pop_seen SET delete_wanted=1 WHERE message=?1", [id])?;
                } else {
                    let place = server_place(tx, id, l.folder, l.uid, l.uidvalidity)?;
                    // A mail that only exists here yet needs no expunge unless its upload
                    // or move is still queued.
                    queue(
                        tx,
                        l.account,
                        OpKind::Delete,
                        id,
                        place,
                        0,
                        false,
                        &l.message_id,
                        l.size,
                    )?;
                }
                tx.execute("DELETE FROM messages WHERE id=?1", [id])?;
                if !accounts.contains(&l.account) {
                    accounts.push(l.account);
                }
            }
            Ok(accounts)
        })
    }

    /// The folder and uid under which the server has a message right now.
    pub fn server_place_of(&self, id: MessageId) -> Result<(FolderId, Option<u32>, u32)> {
        self.read(|c| {
            let l = location(c, id)?.ok_or(Error::NotFound)?;
            let waiting = c
                .query_row(
                    "SELECT folder_id,uid,uidvalidity FROM ops WHERE message=?1 AND kind=2 ORDER BY id LIMIT 1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            Ok(waiting.unwrap_or((l.folder, l.uid, l.uidvalidity)))
        })
    }

    /// A message's id and the ids it refers to, for replying.
    pub fn thread_headers(&self, id: MessageId) -> Result<(String, Vec<String>)> {
        self.read(|c| {
            let message_id = location(c, id)?.ok_or(Error::NotFound)?.message_id;
            let references = c
                .prepare_cached("SELECT ref FROM msg_refs WHERE message=?1 ORDER BY rowid")?
                .query_map([id], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            Ok((message_id, references))
        })
    }

    pub fn next_op(&self, account: AccountId) -> Result<Option<Op>> {
        self.read(|c| {
            Ok(c.query_row(
                "SELECT id,kind,message,folder_id,uid,uidvalidity,dest_id,value,message_id,size,attempted
                 FROM ops WHERE account_id=?1 ORDER BY id LIMIT 1",
                [account],
                |r| {
                    Ok(Op {
                        id: r.get(0)?,
                        kind: OpKind::of(r.get(1)?),
                        message: r.get(2)?,
                        folder: r.get(3)?,
                        uid: r.get(4)?,
                        uidvalidity: r.get(5)?,
                        dest: r.get(6)?,
                        value: r.get(7)?,
                        message_id: r.get(8)?,
                        size: r.get::<_, i64>(9)? as u64,
                        attempted: r.get(10)?,
                    })
                },
            )
            .optional()?)
        })
    }

    pub fn op_attempted(&self, id: i64) -> Result<()> {
        self.write(|tx| {
            tx.execute("UPDATE ops SET attempted=1 WHERE id=?1", [id])?;
            Ok(())
        })
    }

    pub fn finish_op(&self, id: i64) -> Result<()> {
        self.write(|tx| {
            tx.execute("DELETE FROM ops WHERE id=?1", [id])?;
            Ok(())
        })
    }

    /// A move or upload is done and the server said which uid the message has there.
    pub fn op_placed(&self, op: &Op, uidvalidity: u32, uid: u32) -> Result<()> {
        self.write(|tx| {
            tx.execute("DELETE FROM ops WHERE id=?1", [op.id])?;
            tx.execute(
                "UPDATE ops SET uid=?3, uidvalidity=?4 WHERE message=?1 AND folder_id=?2 AND uid IS NULL",
                params![op.message, op.dest, uid, uidvalidity],
            )?;
            let same: bool = tx.query_row(
                "SELECT uidvalidity=?2 FROM folders WHERE id=?1",
                params![op.dest, uidvalidity],
                |r| r.get(0),
            )?;
            if same {
                tx.execute(
                    "UPDATE OR IGNORE messages SET uid=?3 WHERE id=?1 AND folder_id=?2 AND uid IS NULL",
                    params![op.message, op.dest, uid],
                )?;
            }
            Ok(())
        })
    }

    /// The server will not take the sent copy: it stays on this device.
    pub fn keep_local(&self, op: &Op) -> Result<()> {
        self.write(|tx| {
            tx.execute("DELETE FROM ops WHERE id=?1", [op.id])?;
            tx.execute("UPDATE messages SET local_only=1 WHERE id=?1", [op.message])?;
            Ok(())
        })
    }

    /// The server refused a change. Put things back the way the server has them; the next
    /// sync reads the rest.
    pub fn revert_op(&self, op: &Op) -> Result<()> {
        self.write(|tx| {
            tx.execute("DELETE FROM ops WHERE id=?1", [op.id])?;
            if op.kind == OpKind::Move {
                // Later changes to the same message assumed this one.
                tx.execute("DELETE FROM ops WHERE message=?1", [op.message])?;
                match op.uid {
                    Some(uid) => {
                        tx.execute(
                            "UPDATE OR REPLACE messages SET folder_id=?2, uid=?3 WHERE id=?1",
                            params![op.message, op.folder, uid],
                        )?;
                    }
                    None => {
                        tx.execute(
                            "DELETE FROM messages WHERE id=?1 AND uid IS NULL",
                            [op.message],
                        )?;
                    }
                }
            }
            tx.execute(
                "UPDATE folders SET modseq=0, server_total=-1, uidnext=0 WHERE id IN (?1,?2)",
                params![op.folder, op.dest],
            )?;
            Ok(())
        })
    }

    /// Forgets what was copied from a folder whose uids no longer mean anything.
    pub fn reset_folder(&self, folder: FolderId) -> Result<()> {
        self.write(|tx| {
            // Queued changes name messages by the old uids: applying them could hit the
            // wrong mail. A queued move's local copy goes too; the server still has it.
            tx.execute(
                "DELETE FROM messages WHERE uid IS NULL AND id IN
                 (SELECT message FROM ops WHERE folder_id=?1 AND uid IS NOT NULL AND kind=2)",
                [folder],
            )?;
            tx.execute("DELETE FROM ops WHERE folder_id=?1 AND uid IS NOT NULL", [folder])?;
            tx.execute("DELETE FROM messages WHERE folder_id=?1 AND uid IS NOT NULL", [folder])?;
            tx.execute(
                "UPDATE folders SET uidvalidity=0, uidnext=0, modseq=0, server_total=-1, synced=0 WHERE id=?1",
                [folder],
            )?;
            Ok(())
        })
    }

    pub fn local_uids(&self, folder: FolderId) -> Result<HashSet<u32>> {
        self.read(|c| {
            let uids = c
                .prepare_cached("SELECT uid FROM messages WHERE folder_id=?1 AND uid IS NOT NULL")?
                .query_map([folder], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            Ok(uids)
        })
    }

    /// Uids that a queued move or delete is about to take out of the folder.
    pub fn leaving_uids(&self, folder: FolderId) -> Result<HashSet<u32>> {
        self.read(|c| {
            let uids = c
                .prepare_cached(
                    "SELECT uid FROM ops WHERE folder_id=?1 AND uid IS NOT NULL AND kind IN (2,3)",
                )?
                .query_map([folder], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            Ok(uids)
        })
    }

    /// The server no longer has these.
    pub fn remove_uids(&self, folder: FolderId, uids: &[u32]) -> Result<()> {
        self.write(|tx| {
            for uid in uids {
                tx.prepare_cached("DELETE FROM messages WHERE folder_id=?1 AND uid=?2")?
                    .execute(params![folder, uid])?;
            }
            Ok(())
        })
    }

    /// Adds newly seen mail in one transaction, returning the ids that are really new.
    pub fn add_from_server(&self, batch: &[NewMessage]) -> Result<Vec<(MessageId, u32)>> {
        self.write(|tx| {
            let mut added = Vec::new();
            for m in batch {
                let Some(uid) = m.place.uid else { continue };
                let taken: bool = tx
                    .prepare_cached(
                        "SELECT EXISTS(SELECT 1 FROM messages WHERE folder_id=?1 AND uid=?2)
                         OR EXISTS(SELECT 1 FROM ops WHERE folder_id=?1 AND uid=?2 AND kind IN (2,3))",
                    )?
                    .query_row(params![m.place.folder, uid], |r| r.get(0))?;
                if taken {
                    continue;
                }
                // A message moved or sent from here, now showing up with its uid.
                let placeholder: Option<MessageId> = if m.parsed.message_id.is_empty() {
                    None
                } else {
                    tx.prepare_cached(
                        "SELECT id FROM messages WHERE account_id=?1 AND message_id=?2 AND folder_id=?3 AND uid IS NULL AND size=?4",
                    )?
                    .query_row(
                        params![m.place.account, m.parsed.message_id, m.place.folder, m.place.size as i64],
                        |r| r.get(0),
                    )
                    .optional()?
                };
                match placeholder {
                    Some(id) => {
                        tx.execute("UPDATE messages SET uid=?2 WHERE id=?1", params![id, uid])?;
                    }
                    None => added.push((insert(tx, m)?, uid)),
                }
            }
            Ok(added)
        })
    }

    /// Takes the server's flags, except where a queued change is newer.
    pub fn apply_flags(&self, folder: FolderId, flags: &[(u32, bool, bool, bool)]) -> Result<bool> {
        self.write(|tx| {
            let mut changed = 0;
            for &(uid, unread, starred, gone) in flags {
                changed += tx
                    .prepare_cached(
                        "UPDATE messages SET
                           unread=CASE WHEN EXISTS(SELECT 1 FROM ops WHERE message=messages.id AND kind=0) THEN unread ELSE ?3 END,
                           starred=CASE WHEN EXISTS(SELECT 1 FROM ops WHERE message=messages.id AND kind=1) THEN starred ELSE ?4 END,
                           gone=?5
                         WHERE folder_id=?1 AND uid=?2 AND (unread!=?3 OR starred!=?4 OR gone!=?5)",
                    )?
                    .execute(params![folder, uid, unread, starred, gone])?;
            }
            Ok(changed > 0)
        })
    }

    pub fn drop_placeholders_needed(&self, folder: FolderId) -> Result<bool> {
        self.read(|c| {
            Ok(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM messages WHERE folder_id=?1 AND uid IS NULL AND local_only=0
                 AND NOT EXISTS(SELECT 1 FROM ops WHERE message=messages.id))",
                [folder],
                |r| r.get(0),
            )?)
        })
    }

    /// Drops copies left from moves and uploads that are done but could not be matched: a
    /// complete sync of the folder has just shown what the server really holds.
    pub fn drop_placeholders(&self, folder: FolderId) -> Result<bool> {
        self.write(|tx| {
            Ok(tx.execute(
                "DELETE FROM messages WHERE folder_id=?1 AND uid IS NULL AND local_only=0
                 AND NOT EXISTS(SELECT 1 FROM ops WHERE message=messages.id)",
                [folder],
            )? > 0)
        })
    }

    /// Messages without a body, newest first, for the background download.
    pub fn without_body(
        &self,
        folder: FolderId,
        newest: u32,
        max_size: u64,
    ) -> Result<Vec<(MessageId, u32)>> {
        self.read(|c| {
            let rows = c
                .prepare_cached(
                    "SELECT id, uid FROM (SELECT id, uid, raw, size FROM messages
                       WHERE folder_id=?1 AND gone=0 ORDER BY date DESC, id DESC LIMIT ?2)
                     WHERE raw IS NULL AND uid IS NOT NULL AND size<=?3",
                )?
                .query_map(params![folder, newest, max_size as i64], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<std::result::Result<_, _>>()?;
            Ok(rows)
        })
    }

    pub fn pop_seen(
        &self,
        account: AccountId,
    ) -> Result<std::collections::HashMap<String, (i64, bool)>> {
        self.read(|c| {
            let rows = c
                .prepare_cached(
                    "SELECT uidl,first_seen,delete_wanted FROM pop_seen WHERE account_id=?1",
                )?
                .query_map([account], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
                .collect::<std::result::Result<_, _>>()?;
            Ok(rows)
        })
    }

    /// Stores a POP3 message and the fact that it has been downloaded, together.
    pub fn add_pop(&self, uidl: &str, m: &NewMessage) -> Result<MessageId> {
        self.write(|tx| {
            let id = insert(tx, m)?;
            tx.execute(
                "INSERT INTO pop_seen(account_id,uidl,first_seen,message) VALUES(?1,?2,?3,?4)",
                params![m.place.account, uidl, super::now(), id],
            )?;
            Ok(id)
        })
    }
}

pub(crate) fn create_role_folder(
    tx: &Transaction<'_>,
    account: AccountId,
    role: FolderRole,
) -> Result<FolderId> {
    let name = match role {
        FolderRole::Archive => "Archive",
        FolderRole::Spam => "Junk",
        FolderRole::Trash => "Trash",
        FolderRole::Sent => "Sent",
        FolderRole::Drafts => "Drafts",
        FolderRole::Inbox | FolderRole::Custom => {
            return Err(Error::Invalid {
                field: "folder",
                reason: "there is no such special folder".into(),
            });
        }
    };
    // Some servers keep every folder below the inbox.
    let inside_inbox: Option<String> = tx.query_row(
        "SELECT CASE WHEN count(*)>0 AND count(*)=sum(upper(substr(remote,1,5))='INBOX' AND length(delimiter)=1 AND substr(remote,6,1)=delimiter)
         THEN max(delimiter) END FROM folders WHERE account_id=?1 AND role!=0",
        [account],
        |r| r.get(0),
    )?;
    let remote = match inside_inbox {
        Some(d) => format!("INBOX{d}{name}"),
        None => name.to_owned(),
    };
    let pending = !is_pop(tx, account)?;
    tx.execute(
        "INSERT INTO folders(account_id,remote,name,role,pending_create) VALUES(?1,?2,?3,?4,?5)
         ON CONFLICT(account_id,remote) DO UPDATE SET role=?4, selectable=1",
        params![account, remote, name, role_code(role), pending],
    )?;
    Ok(tx.query_row(
        "SELECT id FROM folders WHERE account_id=?1 AND remote=?2",
        params![account, remote],
        |r| r.get(0),
    )?)
}
