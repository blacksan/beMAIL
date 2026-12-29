//! The local store: SQLite for everything that is listed or searched, one file per raw
//! message beside it. One connection writes; another reads, so lists stay quick while
//! mail arrives.

mod accounts;
#[cfg(test)]
mod bench;
mod drafts;
mod messages;
mod ops;
mod people;
#[cfg(test)]
mod people_tests;

pub(crate) use accounts::{FolderInfo, FolderState, role_code};
pub(crate) use drafts::{Outgoing, QueuedDraft};
pub(crate) use messages::{NewMessage, Placement};
pub(crate) use ops::{Op, OpKind};

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::api::{Error, Result, Timestamp};

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        match e {
            rusqlite::Error::QueryReturnedNoRows => Error::NotFound,
            e => Error::Storage(e.to_string()),
        }
    }
}

pub(crate) fn io_error(e: std::io::Error) -> Error {
    Error::Storage(e.to_string())
}

pub(crate) fn now() -> Timestamp {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as Timestamp)
}

pub(crate) fn random_hex() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("the system has a random number generator");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE accounts(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL, display_name TEXT NOT NULL, email TEXT NOT NULL, username TEXT NOT NULL,
  kind INTEGER NOT NULL,
  in_host TEXT NOT NULL, in_port INTEGER NOT NULL, in_security INTEGER NOT NULL,
  out_host TEXT NOT NULL, out_port INTEGER NOT NULL, out_security INTEGER NOT NULL,
  pop_leave INTEGER, pop_days INTEGER,
  check_minutes INTEGER NOT NULL, in_all INTEGER NOT NULL);
CREATE TABLE folders(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  account_id INTEGER NOT NULL REFERENCES accounts ON DELETE CASCADE,
  remote TEXT NOT NULL, name TEXT NOT NULL, role INTEGER NOT NULL, delimiter TEXT NOT NULL DEFAULT '',
  selectable INTEGER NOT NULL DEFAULT 1, pending_create INTEGER NOT NULL DEFAULT 0,
  uidvalidity INTEGER NOT NULL DEFAULT 0, uidnext INTEGER NOT NULL DEFAULT 0,
  modseq INTEGER NOT NULL DEFAULT 0, server_total INTEGER NOT NULL DEFAULT -1,
  synced INTEGER NOT NULL DEFAULT 0,
  UNIQUE(account_id, remote));
CREATE TABLE messages(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  account_id INTEGER NOT NULL REFERENCES accounts ON DELETE CASCADE,
  folder_id INTEGER NOT NULL REFERENCES folders ON DELETE CASCADE,
  uid INTEGER, message_id TEXT NOT NULL, thread_id INTEGER NOT NULL DEFAULT 0,
  subject TEXT NOT NULL, base_subject TEXT NOT NULL,
  from_name TEXT NOT NULL, from_email TEXT NOT NULL,
  to_list TEXT NOT NULL, cc_list TEXT NOT NULL, reply_list TEXT NOT NULL,
  date INTEGER NOT NULL, unread INTEGER NOT NULL, starred INTEGER NOT NULL,
  gone INTEGER NOT NULL DEFAULT 0, has_attachments INTEGER NOT NULL,
  preview TEXT NOT NULL DEFAULT '', size INTEGER NOT NULL,
  raw TEXT, body_text TEXT, body_html TEXT,
  local_only INTEGER NOT NULL DEFAULT 0);
CREATE UNIQUE INDEX messages_uid ON messages(folder_id, uid) WHERE uid IS NOT NULL;
CREATE INDEX messages_list ON messages(folder_id, gone, date, id);
CREATE INDEX messages_unread ON messages(folder_id) WHERE unread = 1 AND gone = 0;
CREATE INDEX messages_starred ON messages(date, id) WHERE starred = 1;
CREATE INDEX messages_message_id ON messages(account_id, message_id);
CREATE INDEX messages_thread ON messages(thread_id);
CREATE INDEX messages_subject ON messages(account_id, base_subject, date);
CREATE TABLE msg_refs(
  message INTEGER NOT NULL REFERENCES messages ON DELETE CASCADE,
  account_id INTEGER NOT NULL, ref TEXT NOT NULL);
CREATE INDEX msg_refs_ref ON msg_refs(account_id, ref);
CREATE INDEX msg_refs_message ON msg_refs(message);
CREATE TABLE attachments(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  message INTEGER NOT NULL REFERENCES messages ON DELETE CASCADE,
  part INTEGER NOT NULL, name TEXT NOT NULL, mime_type TEXT NOT NULL, size INTEGER NOT NULL);
CREATE INDEX attachments_message ON attachments(message);
CREATE VIRTUAL TABLE search USING fts5(sender, recipients, subject, body,
  content='', contentless_delete=1, tokenize='unicode61 remove_diacritics 2', prefix='2 3');
CREATE TABLE dead_files(name TEXT NOT NULL);
CREATE TRIGGER messages_deleted AFTER DELETE ON messages BEGIN
  DELETE FROM search WHERE rowid = old.id;
  INSERT INTO dead_files SELECT old.raw WHERE old.raw IS NOT NULL;
END;
CREATE TABLE ops(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  account_id INTEGER NOT NULL REFERENCES accounts ON DELETE CASCADE,
  kind INTEGER NOT NULL, message INTEGER NOT NULL, folder_id INTEGER NOT NULL,
  uid INTEGER, uidvalidity INTEGER NOT NULL, dest_id INTEGER NOT NULL DEFAULT 0,
  value INTEGER NOT NULL DEFAULT 0, message_id TEXT NOT NULL, size INTEGER NOT NULL,
  attempted INTEGER NOT NULL DEFAULT 0);
CREATE INDEX ops_uid ON ops(folder_id, uid);
CREATE INDEX ops_message ON ops(message);
CREATE TABLE pop_seen(
  account_id INTEGER NOT NULL REFERENCES accounts ON DELETE CASCADE,
  uidl TEXT NOT NULL, first_seen INTEGER NOT NULL, delete_wanted INTEGER NOT NULL DEFAULT 0,
  message INTEGER NOT NULL,
  PRIMARY KEY(account_id, uidl));
CREATE INDEX pop_seen_message ON pop_seen(message);
CREATE TABLE drafts(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  account_id INTEGER NOT NULL REFERENCES accounts ON DELETE CASCADE,
  kind INTEGER NOT NULL, source INTEGER,
  to_list TEXT NOT NULL, cc_list TEXT NOT NULL, bcc_list TEXT NOT NULL,
  subject TEXT NOT NULL, body_text TEXT NOT NULL, body_html TEXT, attachments BLOB NOT NULL,
  state INTEGER NOT NULL DEFAULT 0, token INTEGER NOT NULL DEFAULT 0,
  send_at INTEGER NOT NULL DEFAULT 0, attempts INTEGER NOT NULL DEFAULT 0,
  error TEXT, raw TEXT, message_id TEXT NOT NULL DEFAULT '', updated INTEGER NOT NULL);
"#,
    people::SCHEMA,
];

pub(crate) struct Store {
    writer: Mutex<Connection>,
    reader: Mutex<Connection>,
    pub dir: PathBuf,
    /// Held so that two engines never work on one directory, which would send mail twice.
    _lock: File,
}

#[cfg(unix)]
fn private(options: &mut fs::OpenOptions) -> &mut fs::OpenOptions {
    use std::os::unix::fs::OpenOptionsExt;
    options.mode(0o600)
}

#[cfg(not(unix))]
fn private(options: &mut fs::OpenOptions) -> &mut fs::OpenOptions {
    options
}

pub(crate) fn create_private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(io_error)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(io_error)?;
    }
    Ok(())
}

pub(crate) fn create_private_file(path: &Path) -> Result<File> {
    private(
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true),
    )
    .open(path)
    .map_err(io_error)
}

fn configure(connection: &Connection) -> Result<()> {
    connection.busy_timeout(Duration::from_secs(30))?;
    connection.pragma_update(None, "foreign_keys", true)?;
    // A committed message must survive a power cut: POP3 deletes it from the server.
    connection.pragma_update(None, "synchronous", "FULL")?;
    connection.set_prepared_statement_cache_capacity(64);
    Ok(())
}

impl Store {
    pub fn open(dir: PathBuf) -> Result<Self> {
        create_private_dir(&dir)?;
        let lock = private(
            fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false),
        )
        .open(dir.join("lock"))
        .map_err(io_error)?;
        // A lock just released can linger for a moment while another thread starts a
        // program, so ask a few times.
        let mut tries = 0;
        while lock.try_lock().is_err() {
            if tries == 20 {
                return Err(Error::Storage(
                    "this mail is already open in another window".into(),
                ));
            }
            tries += 1;
            std::thread::sleep(Duration::from_millis(50));
        }
        let tmp = dir.join("tmp");
        let _ = fs::remove_dir_all(&tmp);
        for sub in ["tmp", "mail", "out"] {
            create_private_dir(&dir.join(sub))?;
        }
        let path = dir.join("mail.db");
        // SQLite gives its -wal and -shm files the database's permissions.
        private(
            fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false),
        )
        .open(&path)
        .map_err(io_error)?;
        let writer = Connection::open(&path)?;
        configure(&writer)?;
        writer.pragma_update(None, "journal_mode", "WAL")?;
        let version: i64 = writer.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > MIGRATIONS.len() as i64 {
            return Err(Error::Storage(
                "the mail was saved by a newer version of beMAIL".into(),
            ));
        }
        for (i, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            writer.execute_batch(&format!(
                "BEGIN;{migration}PRAGMA user_version={};COMMIT;",
                i + 1
            ))?;
        }
        writer.execute(
            "INSERT OR IGNORE INTO meta VALUES('install', ?1)",
            [random_hex()],
        )?;
        let reader = Connection::open(&path)?;
        configure(&reader)?;
        let store = Self {
            writer: Mutex::new(writer),
            reader: Mutex::new(reader),
            dir,
            _lock: lock,
        };
        store.remove_dead_files()?;
        store.remove_orphans()?;
        Ok(store)
    }

    fn writer(&self) -> MutexGuard<'_, Connection> {
        self.writer.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn read<T>(&self, work: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        work(&self.reader.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Runs `work` in one transaction, then removes the files of deleted messages.
    pub fn write<T>(&self, work: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let value = {
            let mut connection = self.writer();
            let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let value = work(&tx)?;
            tx.commit()?;
            value
        };
        self.remove_dead_files()?;
        Ok(value)
    }

    fn remove_dead_files(&self) -> Result<()> {
        let connection = self.writer();
        let names: Vec<String> = connection
            .prepare_cached("SELECT name FROM dead_files")?
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        if names.is_empty() {
            return Ok(());
        }
        for name in names {
            let used: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM messages WHERE raw = ?1)",
                [&name],
                |r| r.get(0),
            )?;
            if !used {
                let _ = fs::remove_file(self.mail_path(&name));
            }
        }
        connection.execute("DELETE FROM dead_files", [])?;
        Ok(())
    }

    /// Files written just before a crash, never recorded in the database.
    fn remove_orphans(&self) -> Result<()> {
        let connection = self.writer();
        let used: std::collections::HashSet<String> = connection
            .prepare("SELECT raw FROM messages WHERE raw IS NOT NULL")?
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        for entry in fs::read_dir(self.dir.join("mail")).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            if !used.contains(entry.file_name().to_string_lossy().as_ref()) {
                let _ = fs::remove_file(entry.path());
            }
        }
        Ok(())
    }

    pub fn install_id(&self) -> Result<String> {
        self.read(|c| {
            Ok(
                c.query_row("SELECT value FROM meta WHERE key='install'", [], |r| {
                    r.get(0)
                })?,
            )
        })
    }

    /// A place to download into; [`Store::keep_file`] makes it permanent.
    pub fn temp_file(&self) -> Result<(PathBuf, File)> {
        let path = self.dir.join("tmp").join(random_hex());
        let file = create_private_file(&path)?;
        Ok((path, file))
    }

    /// Moves a downloaded message into the mail directory, safely on disk before the
    /// database mentions it. Returns its name.
    pub fn keep_file(&self, temp: &Path) -> Result<String> {
        File::options()
            .write(true)
            .open(temp)
            .and_then(|f| f.sync_all())
            .map_err(io_error)?;
        let name = format!("{}.eml", random_hex());
        fs::rename(temp, self.mail_path(&name)).map_err(io_error)?;
        #[cfg(unix)]
        File::open(self.dir.join("mail"))
            .and_then(|d| d.sync_all())
            .map_err(io_error)?;
        Ok(name)
    }

    pub fn save_bytes(&self, bytes: &[u8]) -> Result<String> {
        let (path, mut file) = self.temp_file()?;
        file.write_all(bytes).map_err(io_error)?;
        drop(file);
        self.keep_file(&path)
    }

    pub fn mail_path(&self, name: &str) -> PathBuf {
        self.dir.join("mail").join(name)
    }
}
