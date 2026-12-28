//! Accounts and folders.

use rusqlite::{Connection, OptionalExtension, Row, params};

use super::Store;
use crate::api::{
    AccountId, AccountKind, AccountSettings, Folder, FolderId, FolderRole, Pop3Options, Result,
    Security, Server,
};

pub(crate) fn role_code(role: FolderRole) -> i64 {
    match role {
        FolderRole::Inbox => 0,
        FolderRole::Sent => 1,
        FolderRole::Drafts => 2,
        FolderRole::Archive => 3,
        FolderRole::Spam => 4,
        FolderRole::Trash => 5,
        FolderRole::Custom => 6,
    }
}

fn role_of(code: i64) -> FolderRole {
    match code {
        0 => FolderRole::Inbox,
        1 => FolderRole::Sent,
        2 => FolderRole::Drafts,
        3 => FolderRole::Archive,
        4 => FolderRole::Spam,
        5 => FolderRole::Trash,
        _ => FolderRole::Custom,
    }
}

fn kind_code(kind: AccountKind) -> i64 {
    match kind {
        AccountKind::Gmail => 0,
        AccountKind::Outlook => 1,
        AccountKind::Imap => 2,
        AccountKind::Pop3 => 3,
    }
}

fn security(code: i64) -> Security {
    if code == 0 {
        Security::Tls
    } else {
        Security::StartTls
    }
}

fn settings_from(r: &Row<'_>) -> rusqlite::Result<(AccountId, AccountSettings)> {
    let kind = match r.get::<_, i64>("kind")? {
        0 => AccountKind::Gmail,
        1 => AccountKind::Outlook,
        2 => AccountKind::Imap,
        _ => AccountKind::Pop3,
    };
    let server = |p: &str| -> rusqlite::Result<Server> {
        Ok(Server {
            host: r.get(format!("{p}_host").as_str())?,
            port: r.get(format!("{p}_port").as_str())?,
            security: security(r.get(format!("{p}_security").as_str())?),
        })
    };
    let pop3 = match r.get::<_, Option<bool>>("pop_leave")? {
        Some(leave_on_server) => Some(Pop3Options {
            leave_on_server,
            delete_after_days: r.get("pop_days")?,
        }),
        None => None,
    };
    Ok((
        r.get("id")?,
        AccountSettings {
            name: r.get("name")?,
            display_name: r.get("display_name")?,
            email: r.get("email")?,
            username: r.get("username")?,
            kind,
            incoming: server("in")?,
            outgoing: server("out")?,
            pop3,
            check_every_minutes: r.get("check_minutes")?,
            in_all_inboxes: r.get("in_all")?,
        },
    ))
}

/// A folder as the server lists it.
pub(crate) struct FolderInfo {
    pub remote: String,
    pub name: String,
    pub role: FolderRole,
    pub delimiter: String,
    pub selectable: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct FolderState {
    pub id: FolderId,
    pub account: AccountId,
    pub remote: String,
    pub role: FolderRole,
    pub uidvalidity: u32,
    pub uidnext: u32,
    pub modseq: u64,
    /// Messages on the server when the last complete sync ended, or -1.
    pub server_total: i64,
    pub synced: bool,
}

const FOLDER_STATE: &str = "SELECT id, account_id, remote, role, uidvalidity, uidnext, modseq, server_total, synced FROM folders";

fn folder_state(r: &Row<'_>) -> rusqlite::Result<FolderState> {
    Ok(FolderState {
        id: r.get(0)?,
        account: r.get(1)?,
        remote: r.get(2)?,
        role: role_of(r.get(3)?),
        uidvalidity: r.get(4)?,
        uidnext: r.get(5)?,
        modseq: r.get::<_, i64>(6)? as u64,
        server_total: r.get(7)?,
        synced: r.get(8)?,
    })
}

pub(crate) fn folder_by_id(c: &Connection, id: FolderId) -> Result<FolderState> {
    Ok(c.query_row(&format!("{FOLDER_STATE} WHERE id=?1"), [id], folder_state)?)
}

impl Store {
    pub fn insert_account(&self, s: &AccountSettings) -> Result<AccountId> {
        self.write(|tx| {
            tx.execute(
                "INSERT INTO accounts(name,display_name,email,username,kind,in_host,in_port,in_security,out_host,out_port,out_security,check_minutes,in_all) VALUES('','','','',0,'',0,0,'',0,0,0,0)",
                [],
            )?;
            let id = tx.last_insert_rowid();
            write_settings(tx, id, s)?;
            if s.kind == AccountKind::Pop3 {
                for (name, role) in [
                    ("Inbox", FolderRole::Inbox),
                    ("Sent", FolderRole::Sent),
                    ("Archive", FolderRole::Archive),
                    ("Spam", FolderRole::Spam),
                    ("Trash", FolderRole::Trash),
                ] {
                    tx.execute(
                        "INSERT INTO folders(account_id,remote,name,role,synced) VALUES(?1,?2,?2,?3,0)",
                        params![id, name, role_code(role)],
                    )?;
                }
            }
            Ok(id)
        })
    }

    pub fn account_settings(&self, id: AccountId) -> Result<AccountSettings> {
        self.read(|c| {
            Ok(
                c.query_row("SELECT * FROM accounts WHERE id=?1", [id], settings_from)?
                    .1,
            )
        })
    }

    pub fn all_settings(&self) -> Result<Vec<(AccountId, AccountSettings)>> {
        self.read(|c| {
            let rows = c
                .prepare_cached("SELECT * FROM accounts ORDER BY id")?
                .query_map([], settings_from)?
                .collect::<std::result::Result<_, _>>()?;
            Ok(rows)
        })
    }

    pub fn account_unread(&self, id: AccountId) -> Result<u32> {
        self.read(|c| {
            Ok(c.query_row(
                "SELECT count(*) FROM folders f JOIN messages m ON m.folder_id=f.id WHERE f.account_id=?1 AND f.role=0 AND m.unread=1 AND m.gone=0",
                [id],
                |r| r.get(0),
            )?)
        })
    }

    /// `remailbox` drops what was copied from an IMAP server, because it is another mailbox
    /// now. POP3 mail stays: this may be its only copy.
    pub fn update_account(
        &self,
        id: AccountId,
        s: &AccountSettings,
        remailbox: bool,
    ) -> Result<()> {
        self.write(|tx| {
            write_settings(tx, id, s)?;
            if remailbox && s.kind != AccountKind::Pop3 {
                tx.execute("DELETE FROM ops WHERE account_id=?1", [id])?;
                tx.execute("DELETE FROM folders WHERE account_id=?1", [id])?;
            }
            Ok(())
        })
    }

    pub fn delete_account(&self, id: AccountId) -> Result<()> {
        self.write(
            |tx| match tx.execute("DELETE FROM accounts WHERE id=?1", [id])? {
                0 => Err(crate::api::Error::NotFound),
                _ => Ok(()),
            },
        )
    }

    pub fn folders(&self) -> Result<Vec<Folder>> {
        self.read(|c| {
            let rows = c
                .prepare_cached(
                    "SELECT f.id, f.account_id, f.name, f.role,
                       (SELECT count(*) FROM messages m WHERE m.folder_id=f.id AND m.unread=1 AND m.gone=0),
                       (SELECT count(*) FROM messages m WHERE m.folder_id=f.id AND m.gone=0)
                     FROM folders f WHERE f.selectable=1 ORDER BY f.account_id, f.role, f.name COLLATE NOCASE",
                )?
                .query_map([], |r| {
                    Ok(Folder {
                        id: r.get(0)?,
                        account: r.get(1)?,
                        name: r.get(2)?,
                        role: role_of(r.get(3)?),
                        unread: r.get(4)?,
                        total: r.get(5)?,
                    })
                })?
                .collect::<std::result::Result<_, _>>()?;
            Ok(rows)
        })
    }

    /// Selectable folders, the inbox first.
    pub fn folder_states(&self, account: AccountId) -> Result<Vec<FolderState>> {
        self.read(|c| {
            let rows = c
                .prepare_cached(&format!(
                    "{FOLDER_STATE} WHERE account_id=?1 AND selectable=1 AND pending_create=0 ORDER BY role, name"
                ))?
                .query_map([account], folder_state)?
                .collect::<std::result::Result<_, _>>()?;
            Ok(rows)
        })
    }

    pub fn folder_state(&self, id: FolderId) -> Result<FolderState> {
        self.read(|c| folder_by_id(c, id))
    }

    /// Makes the local folders match the server's list.
    pub fn apply_folder_list(&self, account: AccountId, list: &[FolderInfo]) -> Result<bool> {
        self.write(|tx| {
            let before = tx.total_changes();
            for f in list {
                tx.execute(
                    "INSERT INTO folders(account_id,remote,name,role,delimiter,selectable) VALUES(?1,?2,?3,?4,?5,?6)
                     ON CONFLICT(account_id,remote) DO UPDATE SET name=?3, role=?4, delimiter=?5, selectable=?6, pending_create=0
                     WHERE name!=?3 OR role!=?4 OR delimiter!=?5 OR selectable!=?6 OR pending_create!=0",
                    params![account, f.remote, f.name, role_code(f.role), f.delimiter, f.selectable],
                )?;
            }
            // A list without an inbox is broken; do not delete anything because of it.
            if list.iter().any(|f| f.role == FolderRole::Inbox) {
                let old: Vec<(FolderId, String)> = tx
                    .prepare("SELECT id, remote FROM folders WHERE account_id=?1 AND pending_create=0")?
                    .query_map([account], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<std::result::Result<_, _>>()?;
                for (id, remote) in old {
                    let busy: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM ops WHERE folder_id=?1 OR dest_id=?1)
                         OR EXISTS(SELECT 1 FROM messages WHERE folder_id=?1 AND local_only=1)",
                        [id],
                        |r| r.get(0),
                    )?;
                    if !busy && !list.iter().any(|f| f.remote == remote) {
                        tx.execute("DELETE FROM folders WHERE id=?1", [id])?;
                    }
                }
            }
            Ok(tx.total_changes() != before)
        })
    }

    pub fn pending_folders(&self, account: AccountId) -> Result<Vec<(FolderId, String)>> {
        self.read(|c| {
            let rows = c
                .prepare("SELECT id, remote FROM folders WHERE account_id=?1 AND pending_create=1")?
                .query_map([account], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<std::result::Result<_, _>>()?;
            Ok(rows)
        })
    }

    pub fn folder_created(&self, id: FolderId) -> Result<()> {
        self.write(|tx| {
            tx.execute("UPDATE folders SET pending_create=0 WHERE id=?1", [id])?;
            Ok(())
        })
    }

    pub fn save_folder_state(&self, f: &FolderState) -> Result<()> {
        self.write(|tx| {
            tx.execute(
                "UPDATE folders SET uidvalidity=?2, uidnext=?3, modseq=?4, server_total=?5, synced=?6 WHERE id=?1",
                params![f.id, f.uidvalidity, f.uidnext, f.modseq as i64, f.server_total, f.synced],
            )?;
            Ok(())
        })
    }
}

pub(crate) fn find_role(
    c: &Connection,
    account: AccountId,
    role: FolderRole,
) -> Result<Option<FolderId>> {
    Ok(c.query_row(
        "SELECT id FROM folders WHERE account_id=?1 AND role=?2 AND selectable=1 ORDER BY length(remote), id LIMIT 1",
        params![account, role_code(role)],
        |r| r.get(0),
    )
    .optional()?)
}

fn write_settings(c: &Connection, id: AccountId, s: &AccountSettings) -> Result<()> {
    let sec = |s: Security| i64::from(s == Security::StartTls);
    c.execute(
        "UPDATE accounts SET name=?2,display_name=?3,email=?4,username=?5,kind=?6,in_host=?7,in_port=?8,in_security=?9,
         out_host=?10,out_port=?11,out_security=?12,pop_leave=?13,pop_days=?14,check_minutes=?15,in_all=?16 WHERE id=?1",
        params![
            id,
            s.name,
            s.display_name,
            s.email,
            s.username,
            kind_code(s.kind),
            s.incoming.host,
            s.incoming.port,
            sec(s.incoming.security),
            s.outgoing.host,
            s.outgoing.port,
            sec(s.outgoing.security),
            s.pop3.as_ref().map(|p| p.leave_on_server),
            s.pop3.as_ref().and_then(|p| p.delete_after_days),
            s.check_every_minutes,
            s.in_all_inboxes,
        ],
    )?;
    Ok(())
}
