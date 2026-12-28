//! IMAP's answers as a tree of atoms, strings and lists. Large strings go to disk.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::api::{Error, Result};
use crate::net::Conn;
use crate::store::{create_private_file, io_error, random_hex};

/// Strings longer than this are written to a file instead of held in memory.
const SPOOL_FROM: u64 = 256 * 1024;
const MAX_LITERAL: u64 = 200 * 1024 * 1024;
const MAX_IN_MEMORY: usize = 64 * 1024 * 1024;
const MAX_DEPTH: usize = 100;

#[derive(Debug)]
pub(crate) struct Spooled(pub PathBuf);

impl Drop for Spooled {
    fn drop(&mut self) {
        // Already gone if it was moved into the mail directory.
        let _ = std::fs::remove_file(&self.0);
    }
}

#[derive(Debug)]
pub(crate) enum Value {
    Atom(String),
    Text(Vec<u8>),
    File(Spooled),
    List(Vec<Value>),
}

impl Value {
    pub fn atom(&self) -> Option<&str> {
        match self {
            Self::Atom(a) => Some(a),
            _ => None,
        }
    }

    /// An atom or a string, but not NIL.
    pub fn string(&self) -> Option<String> {
        match self {
            Self::Atom(a) if a.eq_ignore_ascii_case("NIL") => None,
            Self::Atom(a) => Some(a.clone()),
            Self::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
            _ => None,
        }
    }

    pub fn number<T: std::str::FromStr>(&self) -> Option<T> {
        self.atom().and_then(|a| a.parse().ok())
    }

    pub fn list(&self) -> Option<&[Value]> {
        match self {
            Self::List(l) => Some(l),
            _ => None,
        }
    }

    pub fn is(&self, word: &str) -> bool {
        self.atom().is_some_and(|a| a.eq_ignore_ascii_case(word))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Ok,
    No,
    Bad,
    Bye,
    Preauth,
}

pub(crate) struct Answer {
    pub status: Status,
    /// What was inside `[...]`.
    pub code: Vec<Value>,
    pub text: String,
}

pub(crate) enum Response {
    Untagged(Vec<Value>),
    State(Answer),
    Tagged(String, Answer),
    Continue,
}

fn broken(conn: &Conn) -> Error {
    conn.error("the server sent an unreadable answer")
}

/// The length if the line ends in a literal marker.
fn literal(rest: &[u8]) -> Option<u64> {
    let inner = rest.strip_prefix(b"{")?.strip_suffix(b"}")?;
    let inner = inner.strip_suffix(b"+").unwrap_or(inner);
    std::str::from_utf8(inner).ok()?.parse().ok()
}

/// Parses values until the line ends, following literals onto later lines.
fn values(conn: &mut Conn, mut line: Vec<u8>, spool: &Path) -> Result<Vec<Value>> {
    let mut stack: Vec<Vec<Value>> = vec![Vec::new()];
    let mut at = 0;
    let mut in_memory = line.len();
    while at < line.len() {
        let value = match line[at] {
            b' ' => {
                at += 1;
                continue;
            }
            b'(' => {
                if stack.len() > MAX_DEPTH {
                    return Err(broken(conn));
                }
                stack.push(Vec::new());
                at += 1;
                continue;
            }
            b')' => {
                at += 1;
                if stack.len() < 2 {
                    return Err(broken(conn));
                }
                Value::List(stack.pop().unwrap_or_default())
            }
            b'"' => {
                let mut text = Vec::new();
                at += 1;
                loop {
                    match line.get(at) {
                        Some(b'"') => break,
                        Some(b'\\') => {
                            at += 1;
                            text.push(*line.get(at).ok_or_else(|| broken(conn))?);
                        }
                        Some(&b) => text.push(b),
                        None => return Err(broken(conn)),
                    }
                    at += 1;
                }
                at += 1;
                Value::Text(text)
            }
            b'{' if literal(&line[at..]).is_some() => {
                let size = literal(&line[at..]).unwrap_or_default();
                if size > MAX_LITERAL {
                    return Err(conn.error("a message is too large"));
                }
                let value = if size > SPOOL_FROM {
                    let path = spool.join(random_hex());
                    let spooled = Spooled(path);
                    let mut file = create_private_file(&spooled.0)?;
                    conn.read_to(&mut file, size)?;
                    file.flush().map_err(io_error)?;
                    Value::File(spooled)
                } else {
                    in_memory += size as usize;
                    let mut bytes = Vec::with_capacity(size as usize);
                    conn.read_to(&mut bytes, size)?;
                    Value::Text(bytes)
                };
                line = conn.read_line()?;
                in_memory += line.len();
                if in_memory > MAX_IN_MEMORY {
                    return Err(conn.error("the server sent too much at once"));
                }
                at = 0;
                value
            }
            _ => {
                let start = at;
                let mut brackets = 0;
                while let Some(&b) = line.get(at) {
                    match b {
                        b'[' => brackets += 1,
                        b']' if brackets > 0 => brackets -= 1,
                        b' ' | b'(' | b')' if brackets == 0 => break,
                        _ => {}
                    }
                    at += 1;
                }
                Value::Atom(String::from_utf8_lossy(&line[start..at]).into_owned())
            }
        };
        if let Some(top) = stack.last_mut() {
            top.push(value);
        }
    }
    if stack.len() != 1 {
        return Err(broken(conn));
    }
    Ok(stack.pop().unwrap_or_default())
}

/// `[CODE args] free text`
fn answer(conn: &mut Conn, status: Status, rest: &str, spool: &Path) -> Result<Answer> {
    let mut code = Vec::new();
    let mut text = rest.trim();
    if let Some(inner) = text.strip_prefix('[')
        && let Some(end) = inner.find(']')
    {
        // A code never carries a literal; an odd one is only ignored.
        let piece = &inner[..end];
        if !piece.ends_with('}') {
            code = values(conn, piece.as_bytes().to_vec(), spool).unwrap_or_default();
        }
        text = inner[end + 1..].trim();
    }
    Ok(Answer {
        status,
        code,
        text: text.to_owned(),
    })
}

fn status_word(word: &str) -> Option<Status> {
    match word.to_ascii_uppercase().as_str() {
        "OK" => Some(Status::Ok),
        "NO" => Some(Status::No),
        "BAD" => Some(Status::Bad),
        "BYE" => Some(Status::Bye),
        "PREAUTH" => Some(Status::Preauth),
        _ => None,
    }
}

pub(crate) fn response_from(conn: &mut Conn, line: Vec<u8>, spool: &Path) -> Result<Response> {
    if line.first() == Some(&b'+') {
        return Ok(Response::Continue);
    }
    let space = line
        .iter()
        .position(|&b| b == b' ')
        .ok_or_else(|| broken(conn))?;
    let tag = String::from_utf8_lossy(&line[..space]).into_owned();
    let rest = &line[space + 1..];
    let word_end = rest.iter().position(|&b| b == b' ').unwrap_or(rest.len());
    if let Some(status) = status_word(&String::from_utf8_lossy(&rest[..word_end])) {
        let text = String::from_utf8_lossy(&rest[word_end..]).into_owned();
        let answer = answer(conn, status, &text, spool)?;
        return Ok(if tag == "*" {
            Response::State(answer)
        } else {
            Response::Tagged(tag, answer)
        });
    }
    if tag != "*" {
        return Err(broken(conn));
    }
    Ok(Response::Untagged(values(conn, rest.to_vec(), spool)?))
}

pub(crate) fn response(conn: &mut Conn, spool: &Path) -> Result<Response> {
    let line = conn.read_line()?;
    response_from(conn, line, spool)
}
