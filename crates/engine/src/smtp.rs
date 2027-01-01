//! Submission. The one thing that must never happen is sending a message twice, so every
//! failure says whether the server can have accepted it.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use zeroize::Zeroizing;

use crate::api::{Error, Result, Security, Server};
use crate::auth::{self, Credentials};
use crate::net::{Conn, Network};

pub(crate) enum Outcome {
    Sent,
    /// Certainly not accepted; worth trying again.
    Retry(Error),
    /// Certainly not accepted, and trying again will not help.
    Failed(Error),
    /// The message was handed over and no answer came.
    Unknown,
    /// The user took it back before it was complete.
    Cancelled,
}

struct Reply {
    code: u16,
    lines: Vec<String>,
}

impl Reply {
    fn text(&self) -> String {
        format!("{} {}", self.code, self.lines.join(" "))
    }
}

fn reply(conn: &mut Conn) -> Result<Reply> {
    let mut lines = Vec::new();
    loop {
        let line = String::from_utf8_lossy(&conn.read_line()?).into_owned();
        let code = line
            .get(..3)
            .and_then(|c| c.parse().ok())
            .ok_or_else(|| Error::Server("the mail server sent an unreadable answer".into()))?;
        lines.push(line.get(4..).unwrap_or_default().to_owned());
        if line.as_bytes().get(3) != Some(&b'-') {
            return Ok(Reply { code, lines });
        }
        if lines.len() > 200 {
            return Err(Error::Server("the mail server's answer never ended".into()));
        }
    }
}

fn command(conn: &mut Conn, line: &str) -> Result<Reply> {
    conn.write(Zeroizing::new(format!("{line}\r\n")).as_bytes())?;
    reply(conn)
}

/// A failed step, before the message was complete.
enum Refused {
    Retry(Error),
    Failed(Error),
}

impl From<Error> for Refused {
    fn from(e: Error) -> Self {
        match e {
            Error::Connect { .. } | Error::Server(_) => Self::Retry(e),
            e => Self::Failed(e),
        }
    }
}

fn refused(what: &str, r: &Reply, creds: &Credentials) -> Refused {
    let error = Error::Server(format!("{what}: {}", creds.redact(&r.text())));
    if (500..600).contains(&r.code) {
        Refused::Failed(error)
    } else {
        Refused::Retry(error)
    }
}

fn extensions(conn: &mut Conn, creds: &Credentials) -> std::result::Result<Vec<String>, Refused> {
    // An address literal, so that the computer's name is not given away.
    let r = command(conn, "EHLO [127.0.0.1]")?;
    if r.code != 250 {
        return Err(refused("The server refused the greeting", &r, creds));
    }
    Ok(r.lines.iter().map(|l| l.to_ascii_uppercase()).collect())
}

/// Connects and signs in over TLS.
fn open(
    network: &Network,
    server: &Server,
    cancel: Arc<AtomicBool>,
    creds: &Credentials,
) -> std::result::Result<(Conn, Vec<String>), Refused> {
    let mut conn = network.connect(server, cancel)?;
    let greeting = reply(&mut conn)?;
    if greeting.code != 220 {
        return Err(refused("The server is not ready", &greeting, creds));
    }
    let mut offered = extensions(&mut conn, creds)?;
    if server.security == Security::StartTls {
        if !offered.iter().any(|e| e == "STARTTLS") {
            return Err(Refused::Failed(Error::Tls {
                host: server.host.clone(),
                reason: "the server does not offer encryption".into(),
            }));
        }
        let r = command(&mut conn, "STARTTLS")?;
        if r.code != 220 {
            return Err(refused("The server could not start encryption", &r, creds));
        }
        conn.start_tls()?;
        offered = extensions(&mut conn, creds)?;
    }
    debug_assert!(conn.is_tls());
    let mechanisms: Vec<&str> = offered
        .iter()
        .filter(|e| e.starts_with("AUTH ") || e.starts_with("AUTH="))
        .flat_map(|e| e[5..].split_whitespace())
        .collect();
    let r = match creds {
        Credentials::XOAuth2 { user, token } => {
            let response = auth::sasl_xoauth2(user, token.expose());
            command(
                &mut conn,
                &Zeroizing::new(format!("AUTH XOAUTH2 {}", *response)),
            )?
        }
        Credentials::Password { user, password } => {
            if mechanisms.contains(&"PLAIN") {
                let response = auth::sasl_plain(user, password.expose());
                command(
                    &mut conn,
                    &Zeroizing::new(format!("AUTH PLAIN {}", *response)),
                )?
            } else if mechanisms.contains(&"LOGIN") {
                let mut r = command(&mut conn, "AUTH LOGIN")?;
                if r.code == 334 {
                    r = command(&mut conn, &auth::base64(user))?;
                }
                if r.code == 334 {
                    r = command(&mut conn, &auth::base64(password.expose()))?;
                }
                r
            } else {
                return Err(Refused::Failed(Error::Server(
                    "the server offers no way to sign in that beMAIL knows".into(),
                )));
            }
        }
    };
    match r.code {
        235 => Ok((conn, offered)),
        400..500 => Err(Refused::Retry(Error::Server(creds.redact(&r.text())))),
        _ => Err(Refused::Failed(Error::Refused {
            host: server.host.clone(),
            reason: creds.redact(&r.text()),
        })),
    }
}

/// Signs in and leaves, changing nothing.
pub(crate) fn check(
    network: &Network,
    server: &Server,
    cancel: Arc<AtomicBool>,
    creds: &Credentials,
) -> Result<()> {
    match open(network, server, cancel, creds) {
        Ok((mut conn, _)) => {
            let _ = command(&mut conn, "QUIT");
            Ok(())
        }
        Err(Refused::Retry(e) | Refused::Failed(e)) => Err(e),
    }
}

/// CRLF line ends and doubled leading dots, so the content cannot end the message early.
fn dot_stuff(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 64 + 2);
    let mut at_start = true;
    let mut bytes = data.iter().copied().peekable();
    while let Some(b) = bytes.next() {
        match b {
            b'\r' | b'\n' => {
                if b == b'\r' && bytes.peek() == Some(&b'\n') {
                    bytes.next();
                }
                out.extend_from_slice(b"\r\n");
                at_start = true;
            }
            _ => {
                if at_start && b == b'.' {
                    out.push(b'.');
                }
                out.push(b);
                at_start = false;
            }
        }
    }
    if !at_start {
        out.extend_from_slice(b"\r\n");
    }
    out
}

pub(crate) struct Envelope<'a> {
    pub from: &'a str,
    pub recipients: &'a [String],
    pub data: &'a [u8],
}

/// Sends one message. `commit` is called just before the end of the data: after it
/// returns `true` the message must be treated as possibly delivered.
pub(crate) fn submit(
    network: &Network,
    server: &Server,
    cancel: Arc<AtomicBool>,
    creds: &Credentials,
    envelope: &Envelope<'_>,
    commit: &mut dyn FnMut() -> Result<bool>,
) -> Outcome {
    let prepare = || -> std::result::Result<Conn, Refused> {
        let (mut conn, offered) = open(network, server, cancel, creds)?;
        let data = dot_stuff(envelope.data);
        if let Some(limit) = offered
            .iter()
            .find_map(|e| e.strip_prefix("SIZE ")?.trim().parse::<usize>().ok())
            && limit > 0
            && data.len() > limit
        {
            return Err(Refused::Failed(Error::Server(format!(
                "the message is larger than the {} MB the server accepts",
                limit / 1_000_000
            ))));
        }
        let body_type = if offered.iter().any(|e| e == "8BITMIME") && !data.is_ascii() {
            " BODY=8BITMIME"
        } else {
            ""
        };
        let r = command(
            &mut conn,
            &format!("MAIL FROM:<{}>{body_type}", envelope.from),
        )?;
        if r.code != 250 {
            return Err(refused("The sender was refused", &r, creds));
        }
        // All or nobody: a partly sent message could only be completed by sending again.
        for to in envelope.recipients {
            let r = command(&mut conn, &format!("RCPT TO:<{to}>"))?;
            if r.code != 250 && r.code != 251 {
                return Err(refused(&format!("{to} was refused"), &r, creds));
            }
        }
        let r = command(&mut conn, "DATA")?;
        if r.code != 354 {
            return Err(refused("The server refused the message", &r, creds));
        }
        conn.write(&data)?;
        Ok(conn)
    };
    let mut conn = match prepare() {
        Ok(conn) => conn,
        Err(Refused::Retry(e)) => return Outcome::Retry(e),
        Err(Refused::Failed(e)) => return Outcome::Failed(e),
    };
    match commit() {
        Ok(true) => {}
        Ok(false) => return Outcome::Cancelled,
        Err(e) => return Outcome::Retry(e),
    }
    // From here a lost connection leaves the outcome unknown.
    if conn.write(b".\r\n").is_err() {
        return Outcome::Unknown;
    }
    let Ok(r) = reply(&mut conn) else {
        return Outcome::Unknown;
    };
    let outcome = match r.code {
        250 => Outcome::Sent,
        400..500 => Outcome::Retry(Error::Server(creds.redact(&r.text()))),
        500..600 => Outcome::Failed(Error::Server(creds.redact(&r.text()))),
        _ => Outcome::Unknown,
    };
    let _ = command(&mut conn, "QUIT");
    outcome
}

#[cfg(test)]
mod tests {
    #[test]
    fn dots_and_line_ends() {
        assert_eq!(
            super::dot_stuff(b".a\nb\r.\r\nMAIL"),
            b"..a\r\nb\r\n..\r\nMAIL\r\n"
        );
    }
}
