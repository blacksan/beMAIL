//! POP3. A message is deleted on the server only after it is committed here.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::api::{AccountId, Error, FolderId, MessageId, Pop3Options, Result, Security, Server};
use crate::auth::Credentials;
use crate::mime;
use crate::net::{Conn, Network};
use crate::store::{NewMessage, Placement, Store, io_error, now};

const MAX_MESSAGE: u64 = 200 * 1024 * 1024;

struct Session {
    conn: Conn,
}

impl Session {
    /// Sends a command; `Ok(false)` is `-ERR`.
    fn command(&mut self, line: &str) -> Result<(bool, String)> {
        self.conn
            .write(Zeroizing::new(format!("{line}\r\n")).as_bytes())?;
        self.status()
    }

    fn status(&mut self) -> Result<(bool, String)> {
        let line = String::from_utf8_lossy(&self.conn.read_line()?).into_owned();
        if let Some(rest) = line.strip_prefix("+OK") {
            Ok((true, rest.trim().to_owned()))
        } else if let Some(rest) = line.strip_prefix("-ERR") {
            Ok((false, rest.trim().to_owned()))
        } else {
            Err(Error::Server(
                "the mail server sent an unreadable answer".into(),
            ))
        }
    }

    /// The lines of a multi-line answer, up to the closing dot.
    fn lines(&mut self, out: &mut dyn Write) -> Result<()> {
        let mut size = 0u64;
        loop {
            let line = self.conn.read_line()?;
            if line == b"." {
                return Ok(());
            }
            let line = line.strip_prefix(b".").unwrap_or(&line);
            size += line.len() as u64 + 2;
            if size > MAX_MESSAGE {
                return Err(Error::Server("a message is too large".into()));
            }
            out.write_all(line)
                .and_then(|()| out.write_all(b"\r\n"))
                .map_err(io_error)?;
        }
    }

    fn open(
        network: &Network,
        server: &Server,
        cancel: Arc<AtomicBool>,
        creds: &Credentials,
    ) -> Result<Self> {
        let mut session = Self {
            conn: network.connect(server, cancel)?,
        };
        if !session.status()?.0 {
            return Err(Error::Server("the mail server is not ready".into()));
        }
        if server.security == Security::StartTls {
            if !session.command("STLS")?.0 {
                return Err(Error::Tls {
                    host: server.host.clone(),
                    reason: "the server does not offer encryption".into(),
                });
            }
            session.conn.start_tls()?;
        }
        debug_assert!(session.conn.is_tls());
        let Credentials::Password { user, password } = creds else {
            return Err(Error::Unsupported("Browser sign-in for POP3"));
        };
        let mut answer = session.command(&format!("USER {user}"))?;
        if answer.0 {
            answer = session.command(&Zeroizing::new(format!("PASS {}", password.expose())))?;
        }
        if answer.0 {
            return Ok(session);
        }
        // [IN-USE] and [SYS/TEMP] pass with time; anything else is the password.
        let text = answer.1.to_ascii_uppercase();
        if text.contains("[IN-USE]")
            || text.contains("[SYS/TEMP]")
            || text.contains("[LOGIN-DELAY]")
        {
            Err(Error::Server(creds.redact(&answer.1)))
        } else {
            Err(Error::Refused {
                host: server.host.clone(),
                reason: creds.redact(&answer.1),
            })
        }
    }

    fn number_list(&mut self, command: &str) -> Result<Option<Vec<(u32, String)>>> {
        if !self.command(command)?.0 {
            return Ok(None);
        }
        let mut raw = Vec::new();
        self.lines(&mut raw)?;
        Ok(Some(
            String::from_utf8_lossy(&raw)
                .lines()
                .filter_map(|l| {
                    let (n, rest) = l.split_once(' ')?;
                    Some((n.parse().ok()?, rest.trim().to_owned()))
                })
                .collect(),
        ))
    }
}

pub(crate) fn check(
    network: &Network,
    server: &Server,
    cancel: Arc<AtomicBool>,
    creds: &Credentials,
) -> Result<()> {
    let mut session = Session::open(network, server, cancel, creds)?;
    let _ = session.command("QUIT");
    Ok(())
}

fn hash(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(crate) struct Check<'a> {
    pub store: &'a Store,
    pub account: AccountId,
    pub inbox: FolderId,
    pub options: Pop3Options,
    pub progress: &'a mut dyn FnMut(u32, u32, &[MessageId]),
}

/// Downloads what is new, then deletes what the account's rules say.
pub(crate) fn sync(
    network: &Network,
    server: &Server,
    cancel: Arc<AtomicBool>,
    creds: &Credentials,
    check: Check<'_>,
) -> Result<()> {
    let Check {
        store,
        account,
        inbox,
        options,
        progress,
    } = check;
    let mut session = Session::open(network, server, cancel, creds)?;
    let listed: Vec<(u32, Option<String>)> = match session.number_list("UIDL")? {
        Some(ids) => ids.into_iter().map(|(n, id)| (n, Some(id))).collect(),
        // Without UIDL a message is known by a fingerprint of its headers.
        None => session
            .number_list("LIST")?
            .ok_or_else(|| Error::Server("the server cannot list the mailbox".into()))?
            .into_iter()
            .map(|(n, _)| (n, None))
            .collect(),
    };
    // The size is part of a message's identity: some servers give an old UIDL to new
    // mail, which must then not be taken for already downloaded.
    let sizes: std::collections::HashMap<u32, String> = session
        .number_list("LIST")?
        .ok_or_else(|| Error::Server("the server cannot list the mailbox".into()))?
        .into_iter()
        .collect();
    let mut messages = Vec::with_capacity(listed.len());
    let mut repeats = std::collections::HashMap::<String, u32>::new();
    for (number, id) in listed {
        let id = match id {
            Some(id) => id,
            None => {
                let mut head = Vec::new();
                // The whole message where the server cannot send just the headers.
                let found = session.command(&format!("TOP {number} 0"))?.0
                    || session.command(&format!("RETR {number}"))?.0;
                if !found {
                    continue;
                }
                session.lines(&mut head)?;
                format!("#{}", hash(&head))
            }
        };
        let size = sizes.get(&number).map_or("", String::as_str);
        let mut id = format!("{id}\u{1}{size}");
        // Two messages under one id are still two messages.
        let n = repeats.entry(id.clone()).or_default();
        *n += 1;
        if *n > 1 {
            id = format!("{id}\u{1}{n}");
        }
        messages.push((number, id));
    }

    let seen = store.pop_seen(account)?;
    let new: Vec<&(u32, String)> = messages
        .iter()
        .rev()
        .filter(|(_, id)| !seen.contains_key(id))
        .collect();
    let total = new.len() as u32;
    let mut done = 0;
    let mut fresh = Vec::new();
    for (number, uidl) in new {
        progress(done, total, &[]);
        if !session.command(&format!("RETR {number}"))?.0 {
            continue;
        }
        let (path, file) = store.temp_file()?;
        let mut out = std::io::BufWriter::new(file);
        session.lines(&mut out)?;
        out.flush().map_err(io_error)?;
        drop(out);
        let size = std::fs::metadata(&path).map_err(io_error)?.len();
        let name = store.keep_file(&path)?;
        let parsed = mime::parse(&std::fs::read(store.mail_path(&name)).map_err(io_error)?);
        let has_attachments = !parsed.attachments.is_empty();
        let id = store.add_pop(
            uidl,
            &NewMessage {
                place: Placement {
                    account,
                    folder: inbox,
                    uid: None,
                    unread: true,
                    starred: false,
                    gone: false,
                    size,
                },
                parsed,
                has_attachments,
                raw: Some(name),
            },
        )?;
        fresh.push(id);
        done += 1;
        if fresh.len() >= 20 {
            progress(done, total, &fresh);
            fresh.clear();
        }
    }
    if !fresh.is_empty() {
        progress(done, total, &fresh);
    }

    // Read again: the user may have deleted something while this ran.
    let seen = store.pop_seen(account)?;
    for (number, uidl) in &messages {
        let Some(&(first_seen, delete_wanted)) = seen.get(uidl) else {
            continue;
        };
        let expired = options
            .delete_after_days
            .is_some_and(|days| now() - first_seen >= i64::from(days) * 86_400);
        if (!options.leave_on_server || delete_wanted || expired)
            && !session.command(&format!("DELE {number}"))?.0
        {
            log::warn!("the POP3 server refused to delete a message");
        }
    }
    // Deletions happen at QUIT. If it fails, the next check asks again.
    if !session.command("QUIT")?.0 {
        return Err(Error::Server("the server did not finish the check".into()));
    }
    Ok(())
}
