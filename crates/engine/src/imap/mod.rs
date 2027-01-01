//! An IMAP4rev1 client with the extensions beMAIL uses. It never fetches without PEEK and
//! never sends a plain EXPUNGE.

mod parse;
pub(crate) mod sync;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use crate::api::{Error, Result, Security, Server, Timestamp};
use crate::auth::{self, Credentials};
use crate::net::{Conn, Network};
pub(crate) use parse::{Answer, Response, Status, Value};

pub(crate) enum Part {
    Text(Zeroizing<String>),
    Literal(Zeroizing<Vec<u8>>),
}

pub(crate) fn text(s: impl Into<String>) -> Part {
    Part::Text(Zeroizing::new(s.into()))
}

/// A quoted string, or a literal for anything quoting cannot carry.
pub(crate) fn string(s: &str) -> Part {
    if s.len() < 500 && s.bytes().all(|b| (0x20..0x7f).contains(&b)) {
        text(format!(
            "\"{}\"",
            s.replace('\\', "\\\\").replace('"', "\\\"")
        ))
    } else {
        Part::Literal(Zeroizing::new(s.as_bytes().to_vec()))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Selected {
    pub exists: u32,
    pub uidvalidity: u32,
    pub uidnext: u32,
    /// 0 if the server does not keep modification sequences.
    pub modseq: u64,
}

#[derive(Default)]
pub(crate) struct Fetched {
    pub uid: Option<u32>,
    pub flags: Option<Vec<String>>,
    pub internal_date: Option<Timestamp>,
    pub size: u64,
    pub structure: Option<Value>,
    pub body: Option<Value>,
}

impl Fetched {
    pub fn has_flag(&self, flag: &str) -> bool {
        self.flags
            .as_ref()
            .is_some_and(|f| f.iter().any(|x| x.eq_ignore_ascii_case(flag)))
    }
}

pub(crate) struct Client {
    conn: Conn,
    next_tag: u32,
    capabilities: HashSet<String>,
    /// Where large downloads go.
    spool: PathBuf,
}

fn server_error(answer: &Answer, creds: Option<&Credentials>) -> Error {
    let text = match creds {
        Some(c) => c.redact(&answer.text),
        None => answer
            .text
            .chars()
            .filter(|c| !c.is_control())
            .take(200)
            .collect(),
    };
    Error::Server(text)
}

impl Client {
    pub fn has(&self, capability: &str) -> bool {
        self.capabilities.contains(capability)
    }

    pub fn can_move(&self) -> bool {
        self.has("MOVE")
    }

    pub fn condstore(&self) -> bool {
        self.has("CONDSTORE") || self.has("QRESYNC")
    }

    /// Sends a command and returns the tagged answer, whatever it is. Untagged data and
    /// untagged OK codes go to `each`.
    pub fn execute(
        &mut self,
        parts: Vec<Part>,
        mut each: impl FnMut(Vec<Value>) -> Result<()>,
    ) -> Result<Answer> {
        self.next_tag += 1;
        let tag = format!("b{}", self.next_tag);
        let mut pending = Zeroizing::new(format!("{tag} ").into_bytes());
        for (i, part) in parts.into_iter().enumerate() {
            if i > 0 {
                pending.push(b' ');
            }
            match part {
                Part::Text(t) => pending.extend_from_slice(t.as_bytes()),
                Part::Literal(bytes) => {
                    pending.extend_from_slice(format!("{{{}}}\r\n", bytes.len()).as_bytes());
                    self.conn.write(&pending)?;
                    pending.clear();
                    // Wait to be asked for it.
                    loop {
                        match parse::response(&mut self.conn, &self.spool)? {
                            Response::Continue => break,
                            Response::Tagged(t, answer) if t == tag => return Ok(answer),
                            other => self.other(other, &mut each)?,
                        }
                    }
                    self.conn.write(&bytes)?;
                }
            }
        }
        pending.extend_from_slice(b"\r\n");
        self.conn.write(&pending)?;
        loop {
            match parse::response(&mut self.conn, &self.spool)? {
                Response::Tagged(t, answer) if t == tag => return Ok(answer),
                other => self.other(other, &mut each)?,
            }
        }
    }

    fn other(
        &mut self,
        response: Response,
        each: &mut impl FnMut(Vec<Value>) -> Result<()>,
    ) -> Result<()> {
        match response {
            Response::Untagged(values) => each(values),
            Response::State(a) if a.status == Status::Bye => {
                Err(self.conn.error("the server ended the session"))
            }
            Response::State(a) if !a.code.is_empty() => {
                let mut values = vec![Value::Atom("OK".into())];
                values.extend(a.code);
                each(values)
            }
            _ => Ok(()),
        }
    }

    /// Like [`Client::execute`], but anything other than OK is an error. A refusal that
    /// may pass with time counts as a connection problem, so it is retried.
    pub fn run(
        &mut self,
        parts: Vec<Part>,
        each: impl FnMut(Vec<Value>) -> Result<()>,
    ) -> Result<Answer> {
        let answer = self.execute(parts, each)?;
        self.expect_ok(answer)
    }

    pub fn expect_ok(&self, answer: Answer) -> Result<Answer> {
        if answer.status == Status::Ok {
            return Ok(answer);
        }
        let temporary = answer.code.first().is_some_and(|c| {
            ["UNAVAILABLE", "INUSE", "LIMIT", "SERVERBUG"]
                .iter()
                .any(|w| c.is(w))
        });
        Err(if temporary {
            self.conn.error("the server is busy")
        } else {
            server_error(&answer, None)
        })
    }

    fn simple(&mut self, command: &str) -> Result<Answer> {
        self.run(vec![text(command)], |_| Ok(()))
    }

    fn read_capabilities(&mut self) -> Result<()> {
        let mut found = HashSet::new();
        self.run(vec![text("CAPABILITY")], |values| {
            if values.first().is_some_and(|v| v.is("CAPABILITY")) {
                found.extend(
                    values[1..]
                        .iter()
                        .filter_map(Value::atom)
                        .map(str::to_ascii_uppercase),
                );
            }
            Ok(())
        })?;
        self.capabilities = found;
        Ok(())
    }

    /// Connects and signs in over TLS.
    pub fn connect(
        network: &Network,
        server: &Server,
        cancel: Arc<AtomicBool>,
        creds: &Credentials,
        spool: PathBuf,
    ) -> Result<Self> {
        let conn = network.connect(server, cancel)?;
        let mut client = Self {
            conn,
            next_tag: 0,
            capabilities: HashSet::new(),
            spool,
        };
        let greeting = match parse::response(&mut client.conn, &client.spool)? {
            Response::State(a) if matches!(a.status, Status::Ok | Status::Preauth) => a.status,
            _ => return Err(client.conn.error("the mail server is not ready")),
        };
        let insecure = |reason: &str| Error::Tls {
            host: server.host.clone(),
            reason: reason.into(),
        };
        client.read_capabilities()?;
        if server.security == Security::StartTls {
            if greeting == Status::Preauth || !client.has("STARTTLS") {
                return Err(insecure("the server does not offer encryption"));
            }
            client.simple("STARTTLS")?;
            client.conn.start_tls()?;
            client.read_capabilities()?;
        }
        debug_assert!(client.conn.is_tls());
        if greeting != Status::Preauth {
            client.sign_in(creds)?;
            client.read_capabilities()?;
        }
        if client.has("QRESYNC") && client.has("ENABLE") {
            client.simple("ENABLE QRESYNC")?;
        }
        Ok(client)
    }

    /// An `AUTHENTICATE` with its one response, sent at once if the server allows.
    fn sasl(&mut self, mechanism: &str, response: &str) -> Result<Answer> {
        if self.has("SASL-IR") {
            return self.execute(
                vec![text(format!("AUTHENTICATE {mechanism} {response}"))],
                |_| Ok(()),
            );
        }
        self.next_tag += 1;
        let tag = format!("b{}", self.next_tag);
        self.conn
            .write(format!("{tag} AUTHENTICATE {mechanism}\r\n").as_bytes())?;
        let mut sent = false;
        loop {
            match parse::response(&mut self.conn, &self.spool)? {
                Response::Continue => {
                    // A second request carries XOAUTH2's error; an empty line ends it.
                    let line = if sent { "" } else { response };
                    sent = true;
                    self.conn
                        .write(Zeroizing::new(format!("{line}\r\n")).as_bytes())?;
                }
                Response::Tagged(t, answer) if t == tag => return Ok(answer),
                other => self.other(other, &mut |_| Ok(()))?,
            }
        }
    }

    fn sign_in(&mut self, creds: &Credentials) -> Result<()> {
        let answer = match creds {
            Credentials::XOAuth2 { user, token } => {
                self.sasl("XOAUTH2", &auth::sasl_xoauth2(user, token.expose()))?
            }
            Credentials::Password { user, password } => {
                if self.has("AUTH=PLAIN") {
                    self.sasl("PLAIN", &auth::sasl_plain(user, password.expose()))?
                } else if self.has("LOGINDISABLED") {
                    return Err(Error::Server(
                        "the server offers no way to sign in that beMAIL knows".into(),
                    ));
                } else {
                    self.execute(
                        vec![text("LOGIN"), string(user), string(password.expose())],
                        |_| Ok(()),
                    )?
                }
            }
        };
        match answer.status {
            Status::Ok => Ok(()),
            _ if answer.code.first().is_some_and(|c| c.is("UNAVAILABLE")) => {
                Err(self.conn.error("sign-in is unavailable for the moment"))
            }
            _ => Err(Error::Refused {
                host: self.conn.host.clone(),
                reason: creds.redact(&answer.text),
            }),
        }
    }

    pub fn logout(&mut self) {
        let _ = self.execute(vec![text("LOGOUT")], |_| Ok(()));
    }

    pub fn select(&mut self, mailbox: &str) -> Result<Selected> {
        let mut selected = Selected::default();
        let mut counted = false;
        let mut parts = vec![text("SELECT"), string(mailbox)];
        if self.condstore() {
            parts.push(text("(CONDSTORE)"));
        }
        let answer = self.execute(parts, |values| {
            if values.len() >= 2 && values[1].is("EXISTS") {
                if let Some(n) = values[0].number() {
                    selected.exists = n;
                    counted = true;
                }
            } else if values.first().is_some_and(|v| v.is("OK")) {
                // The code of an untagged OK, spread out after it.
                let number = values.get(2).and_then(Value::number::<u64>);
                match (values.get(1).and_then(Value::atom), number) {
                    (Some(a), Some(n)) if a.eq_ignore_ascii_case("UIDVALIDITY") => {
                        selected.uidvalidity = n as u32
                    }
                    (Some(a), Some(n)) if a.eq_ignore_ascii_case("UIDNEXT") => {
                        selected.uidnext = n as u32
                    }
                    (Some(a), Some(n)) if a.eq_ignore_ascii_case("HIGHESTMODSEQ") => {
                        selected.modseq = n
                    }
                    _ => {}
                }
            }
            Ok(())
        })?;
        self.expect_ok(answer)?;
        // Without a count an empty folder and a broken answer look the same.
        if !counted {
            return Err(self
                .conn
                .error("the server did not say how many messages there are"));
        }
        if selected.uidvalidity == 0 {
            return Err(Error::Server("the folder has no UIDVALIDITY".into()));
        }
        Ok(selected)
    }

    /// The uids that match. An answer without a SEARCH line is an error, never "none".
    pub fn search(&mut self, criteria: Vec<Part>) -> Result<Vec<u32>> {
        let mut found = None;
        let mut parts = vec![text("UID SEARCH")];
        parts.extend(criteria);
        self.run(parts, |values| {
            if values.first().is_some_and(|v| v.is("SEARCH")) {
                let uids = found.get_or_insert_with(Vec::new);
                uids.extend(values[1..].iter().filter_map(Value::number::<u32>));
            }
            Ok(())
        })?;
        found.ok_or_else(|| self.conn.error("the server did not answer a search"))
    }

    /// `UID FETCH`; `vanished` receives the uids QRESYNC reports as expunged.
    pub fn fetch(
        &mut self,
        command: String,
        mut each: impl FnMut(Fetched) -> Result<()>,
        mut vanished: impl FnMut(u32, u32),
    ) -> Result<()> {
        self.run(vec![text(command)], |mut values| {
            if values.len() >= 3 && values[0].is("VANISHED") {
                if let Some(set) = values[2].atom() {
                    for range in set.split(',') {
                        let (a, b) = range.split_once(':').unwrap_or((range, range));
                        if let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>()) {
                            vanished(a.min(b), a.max(b));
                        }
                    }
                }
            } else if values.len() >= 3
                && values[1].is("FETCH")
                && let Some(Value::List(items)) = values.pop()
            {
                each(fetched(items))?;
            }
            Ok(())
        })?;
        Ok(())
    }

    pub fn hurry_with(&mut self, hurry: Arc<AtomicBool>) {
        self.conn.hurry_with(hurry);
    }

    /// Waits for the selected folder to change, at most `limit`, or until `wake` is set.
    pub fn idle(&mut self, limit: Duration, wake: &AtomicBool) -> Result<bool> {
        self.next_tag += 1;
        let tag = format!("b{}", self.next_tag);
        self.conn.write(format!("{tag} IDLE\r\n").as_bytes())?;
        let mut changed = false;
        let news = |values: &[Value]| {
            values
                .get(1)
                .is_some_and(|v| v.is("EXISTS") || v.is("EXPUNGE") || v.is("FETCH"))
                || values.first().is_some_and(|v| v.is("VANISHED"))
        };
        loop {
            match parse::response(&mut self.conn, &self.spool)? {
                Response::Continue => break,
                Response::Untagged(v) => changed |= news(&v),
                Response::Tagged(t, answer) if t == tag => {
                    self.expect_ok(answer)?;
                    return Err(self.conn.error("the server would not wait for mail"));
                }
                _ => {}
            }
        }
        let began = Instant::now();
        while !changed && !wake.load(Ordering::SeqCst) && began.elapsed() < limit {
            if let Some(line) = self.conn.poll_line()? {
                match parse::response_from(&mut self.conn, line, &self.spool)? {
                    Response::Untagged(v) => changed |= news(&v),
                    Response::State(a) if a.status == Status::Bye => {
                        return Err(self.conn.error("the server ended the session"));
                    }
                    _ => {}
                }
            }
        }
        self.conn.write(b"DONE\r\n")?;
        loop {
            match parse::response(&mut self.conn, &self.spool)? {
                Response::Tagged(t, answer) if t == tag => {
                    self.expect_ok(answer)?;
                    return Ok(changed);
                }
                Response::Untagged(v) => changed |= news(&v),
                _ => {}
            }
        }
    }
}

fn fetched(items: Vec<Value>) -> Fetched {
    let mut out = Fetched::default();
    let mut items = items.into_iter();
    while let (Some(name), Some(value)) = (items.next(), items.next()) {
        let Some(name) = name.atom().map(str::to_ascii_uppercase) else {
            continue;
        };
        match name.as_str() {
            "UID" => out.uid = value.number(),
            "FLAGS" => {
                out.flags = value.list().map(|l| {
                    l.iter()
                        .filter_map(|v| v.atom().map(str::to_owned))
                        .collect()
                });
            }
            "INTERNALDATE" => out.internal_date = value.string().and_then(|s| internal_date(&s)),
            "RFC822.SIZE" => out.size = value.number().unwrap_or(0),
            "BODYSTRUCTURE" => out.structure = Some(value),
            n if n.starts_with("BODY[") => out.body = Some(value),
            _ => {}
        }
    }
    out
}

/// `17-Jul-1996 02:44:25 -0700`
fn internal_date(text: &str) -> Option<Timestamp> {
    let mut words = text.split_whitespace();
    let mut date = words.next()?.split('-');
    let day: i64 = date.next()?.parse().ok()?;
    let month_name = date.next()?;
    let month = 1 + [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|m| m.eq_ignore_ascii_case(month_name))? as i64;
    let year: i64 = date.next()?.parse().ok()?;
    let mut time = words.next()?.split(':').map(|p| p.parse::<i64>().ok());
    let (h, m, s) = (time.next()??, time.next()??, time.next()??);
    let zone: i64 = words.next()?.parse().ok()?;
    let offset = (zone / 100) * 3600 + (zone % 100) * 60;
    // Days since 1970, counting years from March.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(days * 86_400 + h * 3600 + m * 60 + s - offset)
}

/// Uids as `1:3,7`.
pub(crate) fn uid_set(uids: &[u32]) -> String {
    let mut sorted = uids.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut out = String::new();
    let mut i = 0;
    while i < sorted.len() {
        let start = sorted[i];
        let mut end = start;
        while sorted.get(i + 1) == Some(&(end.wrapping_add(1))) {
            i += 1;
            end = sorted[i];
        }
        if !out.is_empty() {
            out.push(',');
        }
        out.push_str(&start.to_string());
        if end != start {
            out.push_str(&format!(":{end}"));
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_and_sets() {
        assert_eq!(
            super::internal_date("17-Jul-1996 02:44:25 -0700"),
            Some(837_596_665)
        );
        assert_eq!(super::internal_date(" 1-Jan-1970 03:00:00 +0300"), Some(0));
        assert_eq!(super::uid_set(&[7, 1, 2, 3, 9, 10]), "1:3,7,9:10");
    }
}
