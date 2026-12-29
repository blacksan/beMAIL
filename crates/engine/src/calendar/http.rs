//! Just enough HTTP/1.1 for CalDAV, over TLS only. The password goes only to the
//! calendar's own host or its domain, never to another and never unencrypted.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use zeroize::{Zeroize, Zeroizing};

use crate::api::{Error, Result, Secret, Security, Server};
use crate::net::{Conn, Network};

const MAX_BODY: usize = 24 * 1024 * 1024;
const MAX_HEADERS: usize = 100;
const MAX_REDIRECTS: usize = 5;
/// For one answer, however slowly it trickles in.
const DEADLINE: Duration = Duration::from_secs(180);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub host: String,
    pub port: u16,
    /// Percent-encoded, starting with `/`.
    pub path: String,
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
}

/// Encodes what may not stand in a request line; what is already encoded stays.
fn tidy(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_graphic() && !b"\"<>\\^`{|}".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl Url {
    /// Only `https`, without a name or password in it.
    pub fn parse(text: &str) -> Option<Url> {
        let text = text.trim();
        let rest = text
            .get(..8)
            .filter(|s| s.eq_ignore_ascii_case("https://"))
            .map(|_| &text[8..])?;
        let rest = rest.split(['?', '#']).next()?;
        let (authority, path) = match rest.find('/') {
            Some(at) => (&rest[..at], &rest[at..]),
            None => (rest, "/"),
        };
        if authority.contains('@') {
            return None;
        }
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().ok().filter(|p| *p != 0)?),
            None => (authority, 443),
        };
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        valid_host(&host).then(|| Url {
            host,
            port,
            path: tidy(path),
        })
    }

    /// A `Location` or `href` as seen from here. `None` for anything but `https`.
    pub fn join(&self, href: &str) -> Option<Url> {
        let href = href.trim();
        if href.contains("://") {
            return Url::parse(href);
        }
        if let Some(rest) = href.strip_prefix("//") {
            return Url::parse(&format!("https://{rest}"));
        }
        let path = if href.starts_with('/') {
            href.to_owned()
        } else {
            let base = self.path.rfind('/').map_or("/", |at| &self.path[..=at]);
            format!("{base}{href}")
        };
        let path = path.split(['?', '#']).next().unwrap_or("/");
        Some(Url {
            path: tidy(path),
            ..self.clone()
        })
    }

    pub fn with_path(&self, path: &str) -> Url {
        Url {
            path: tidy(path),
            ..self.clone()
        }
    }

    pub fn text(&self) -> String {
        if self.port == 443 {
            format!("https://{}{}", self.host, self.path)
        } else {
            format!("https://{}:{}{}", self.host, self.port, self.path)
        }
    }
}

/// The domain a host belongs to, or the host itself where that cannot be told. A short
/// list stands in for the public suffix list: it errs towards the whole host.
fn domain(host: &str) -> &str {
    if host.parse::<std::net::IpAddr>().is_ok() {
        return host;
    }
    let labels: Vec<&str> = host.split('.').collect();
    let n = labels.len();
    if n < 3 {
        return host;
    }
    let common = [
        "ac", "co", "com", "edu", "go", "gov", "me", "ne", "net", "or", "org", "sc",
    ];
    let keep = if labels[n - 1].len() == 2 && common.contains(&labels[n - 2]) {
        3
    } else {
        2
    };
    if n <= keep {
        return host;
    }
    // One label off the front at most: `a.b.example.com` belongs to `b.example.com`.
    &host[labels[0].len() + 1..]
}

/// Whether a password meant for `origin` may be sent to `target`.
pub fn same_domain(origin: &str, target: &str) -> bool {
    let under = |base: &str| {
        target == base
            || (base.contains('.')
                && base.parse::<std::net::IpAddr>().is_err()
                && target.ends_with(&format!(".{base}")))
    };
    under(origin) || under(domain(origin))
}

#[derive(Debug, Default)]
pub struct Response {
    pub status: u16,
    /// Names in lower case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    close: bool,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// What a response is read from.
trait Wire {
    fn line(&mut self) -> Result<Vec<u8>>;
    fn exact(&mut self, out: &mut Vec<u8>, n: usize) -> Result<()>;
    fn rest(&mut self, limit: usize) -> Vec<u8>;
    fn fault(&self, reason: &str) -> Error;
}

impl Wire for Conn {
    fn line(&mut self) -> Result<Vec<u8>> {
        self.read_line()
    }

    fn exact(&mut self, out: &mut Vec<u8>, n: usize) -> Result<()> {
        out.flush().ok();
        self.read_to(out, n as u64)
    }

    fn rest(&mut self, limit: usize) -> Vec<u8> {
        self.read_to_end(limit)
    }

    fn fault(&self, reason: &str) -> Error {
        self.error(reason)
    }
}

fn read_exact(wire: &mut dyn Wire, out: &mut Vec<u8>, mut n: usize, began: Instant) -> Result<()> {
    if out.len().saturating_add(n) > MAX_BODY {
        return Err(wire.fault("the answer is too large"));
    }
    while n > 0 {
        if began.elapsed() > DEADLINE {
            return Err(wire.fault("it did not answer in time"));
        }
        let step = n.min(64 * 1024);
        wire.exact(out, step)?;
        n -= step;
    }
    Ok(())
}

fn read_response(wire: &mut dyn Wire, head: bool) -> Result<Response> {
    let began = Instant::now();
    let mut response = Response::default();
    loop {
        let line = String::from_utf8_lossy(&wire.line()?).into_owned();
        let mut parts = line.split_whitespace();
        let version = parts.next().unwrap_or_default();
        if !version.starts_with("HTTP/1.") {
            return Err(wire.fault("it is not a web server"));
        }
        response.status = parts
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| wire.fault("its answer could not be read"))?;
        response.close = version == "HTTP/1.0";
        response.headers.clear();
        loop {
            let line = wire.line()?;
            if line.is_empty() {
                break;
            }
            if response.headers.len() >= MAX_HEADERS || line.len() > 16 * 1024 {
                return Err(wire.fault("its answer could not be read"));
            }
            let line = String::from_utf8_lossy(&line);
            if let Some((name, value)) = line.split_once(':') {
                response
                    .headers
                    .push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
            }
        }
        // "100 Continue" and the like come before the answer.
        if response.status >= 200 {
            break;
        }
        if began.elapsed() > DEADLINE {
            return Err(wire.fault("it did not answer in time"));
        }
    }
    if let Some(connection) = response.header("connection") {
        if connection.eq_ignore_ascii_case("close") {
            response.close = true;
        } else if connection.eq_ignore_ascii_case("keep-alive") {
            response.close = false;
        }
    }
    if head || matches!(response.status, 204 | 304) {
        return Ok(response);
    }
    let chunked = response
        .header("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
    let length = response.header("content-length").map(str::to_owned);
    let mut body = Vec::new();
    if chunked {
        loop {
            let line = String::from_utf8_lossy(&wire.line()?).into_owned();
            let size = line.split(';').next().unwrap_or_default().trim();
            let size = usize::from_str_radix(size, 16)
                .map_err(|_| wire.fault("its answer could not be read"))?;
            if size == 0 {
                break;
            }
            read_exact(wire, &mut body, size, began)?;
            if !wire.line()?.is_empty() {
                return Err(wire.fault("its answer could not be read"));
            }
        }
        // Trailers.
        for _ in 0..MAX_HEADERS {
            if wire.line()?.is_empty() {
                break;
            }
        }
    } else if let Some(length) = length {
        let length = length
            .parse()
            .map_err(|_| wire.fault("its answer could not be read"))?;
        read_exact(wire, &mut body, length, began)?;
    } else {
        body = wire.rest(MAX_BODY + 1);
        if body.len() > MAX_BODY {
            return Err(wire.fault("the answer is too large"));
        }
        response.close = true;
    }
    response.body = body;
    Ok(response)
}

/// A status in words.
pub fn status_error(status: u16) -> Error {
    let words = match status {
        401 => return Error::Auth,
        403 => "the calendar does not allow this",
        404 | 410 => return Error::NotFound,
        405 | 501 => "the calendar does not allow this here",
        409 => "the calendar refused it because it clashes with what is there",
        412 => "it was changed on the server",
        413 | 507 => "there is no room for it on the server",
        429 => "the server is busy; try again later",
        500..=599 => "the server has a problem; try again later",
        _ => "the calendar answered in a way beMAIL does not understand",
    };
    Error::Server(format!("{words} ({status})"))
}

/// A connection kept open between uses.
pub struct Parked((String, u16, Conn));

/// One account's calendar server.
pub struct Http<'a> {
    network: &'a Network,
    cancel: Arc<AtomicBool>,
    /// The `Authorization` value.
    login: Zeroizing<String>,
    /// The host the password is meant for.
    origin: String,
    /// The password is only sent once asked for.
    asked: bool,
    conn: Option<(String, u16, Conn)>,
}

impl<'a> Http<'a> {
    pub fn new(
        network: &'a Network,
        cancel: Arc<AtomicBool>,
        username: &str,
        secret: &Secret,
        origin: &str,
    ) -> Result<Self> {
        if username.contains(['\r', '\n', ':']) || secret.expose().contains(['\r', '\n']) {
            return Err(Error::Auth);
        }
        let mut pair = format!("{username}:{}", secret.expose());
        let header = Zeroizing::new(format!("Basic {}", STANDARD.encode(&pair)));
        pair.zeroize();
        Ok(Self {
            network,
            cancel,
            login: header,
            origin: origin.to_ascii_lowercase(),
            asked: false,
            conn: None,
        })
    }

    /// Without a name or password: never sends any.
    pub fn anonymous(network: &'a Network, cancel: Arc<AtomicBool>, origin: &str) -> Self {
        Self {
            network,
            cancel,
            login: Zeroizing::default(),
            origin: origin.to_ascii_lowercase(),
            asked: false,
            conn: None,
        }
    }

    /// The open connection, to go on with later.
    pub fn park(self) -> Option<Parked> {
        self.conn.map(Parked)
    }

    pub fn resume(&mut self, mut parked: Parked, cancel: Arc<AtomicBool>) {
        parked.0.2.cancel_with(cancel);
        self.conn = Some(parked.0);
    }

    fn allowed(&self, url: &Url) -> Result<()> {
        if same_domain(&self.origin, &url.host) {
            Ok(())
        } else {
            Err(Error::Server(
                "the calendar pointed to another domain, which was not followed".into(),
            ))
        }
    }

    /// One request. The password goes with it only if [`Self::send`] was asked for it.
    pub fn once(
        &mut self,
        method: &str,
        url: &Url,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<Response> {
        self.allowed(url)?;
        let reused = self
            .conn
            .as_ref()
            .is_some_and(|(h, p, _)| *h == url.host && *p == url.port);
        if !reused {
            let server = Server {
                host: url.host.clone(),
                port: url.port,
                security: Security::Tls,
            };
            let conn = self.network.connect(&server, self.cancel.clone())?;
            // TLS or nothing: the request below carries the password.
            if !conn.is_tls() {
                return Err(conn.error("the connection is not encrypted"));
            }
            self.conn = Some((url.host.clone(), url.port, conn));
        }
        let host = if url.port == 443 {
            url.host.clone()
        } else {
            format!("{}:{}", url.host, url.port)
        };
        let mut request = Zeroizing::new(format!(
            "{method} {} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: beMAIL\r\nContent-Length: {}\r\n",
            url.path,
            body.len()
        ));
        for (name, value) in headers {
            if value.contains(['\r', '\n']) {
                return Err(Error::Server("the calendar gave an odd name".into()));
            }
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        if self.asked {
            request.push_str("Authorization: ");
            request.push_str(&self.login);
            request.push_str("\r\n");
        }
        request.push_str("\r\n");
        request.push_str(body);
        let Some((_, _, conn)) = self.conn.as_mut() else {
            return Err(Error::NotFound);
        };
        let result = conn
            .write(request.as_bytes())
            .and_then(|()| read_response(conn, method == "HEAD"));
        match result {
            Ok(response) => {
                if response.close {
                    self.conn = None;
                }
                Ok(response)
            }
            Err(e) => {
                self.conn = None;
                // A kept connection the server has since closed. Changes are guarded by
                // entity tags, so sending again cannot do them twice.
                if reused {
                    self.once(method, url, headers, body)
                } else {
                    Err(e)
                }
            }
        }
    }

    /// Sends, signs in when asked and follows redirects. Returns the final address too.
    pub fn send(
        &mut self,
        method: &str,
        url: &Url,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<(Response, Url)> {
        let mut url = url.clone();
        for _ in 0..=MAX_REDIRECTS {
            let mut response = self.once(method, &url, headers, body)?;
            if response.status == 401 && !self.asked {
                let basic = response.headers.iter().any(|(k, v)| {
                    k == "www-authenticate" && v.to_ascii_lowercase().contains("basic")
                });
                if basic {
                    self.asked = true;
                    response = self.once(method, &url, headers, body)?;
                }
            }
            if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
                return Ok((response, url));
            }
            url = response
                .header("location")
                .and_then(|l| url.join(l))
                .ok_or_else(|| Error::Server("the calendar pointed to an unsafe address".into()))?;
        }
        Err(Error::Server("the calendar redirected too often".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bytes<'a>(&'a [u8]);

    impl Wire for Bytes<'_> {
        fn line(&mut self) -> Result<Vec<u8>> {
            let end = self.0.iter().position(|&b| b == b'\n');
            let end = end.ok_or_else(|| self.fault("closed"))?;
            let line = self.0[..end].strip_suffix(b"\r").unwrap_or(&self.0[..end]);
            self.0 = &self.0[end + 1..];
            Ok(line.to_vec())
        }

        fn exact(&mut self, out: &mut Vec<u8>, n: usize) -> Result<()> {
            if n > self.0.len() {
                return Err(self.fault("closed"));
            }
            out.extend_from_slice(&self.0[..n]);
            self.0 = &self.0[n..];
            Ok(())
        }

        fn rest(&mut self, limit: usize) -> Vec<u8> {
            self.0[..self.0.len().min(limit)].to_vec()
        }

        fn fault(&self, reason: &str) -> Error {
            Error::Server(reason.into())
        }
    }

    fn read(text: &str) -> Result<Response> {
        read_response(&mut Bytes(text.as_bytes()), false)
    }

    #[test]
    fn lengths_chunks_and_closing() {
        let r =
            read("HTTP/1.1 207 Multi\r\nContent-Length: 3\r\nETag: \"a\"\r\n\r\nabcXX").unwrap();
        assert_eq!(
            (r.status, r.body.as_slice(), r.close),
            (207, &b"abc"[..], false)
        );
        assert_eq!(r.header("etag"), Some("\"a\""));
        let r = read(
            "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
             4;x=y\r\nab\r\n\r\n2\r\ncd\r\n0\r\nTrailer: 1\r\n\r\n",
        )
        .unwrap();
        assert_eq!(r.body, b"ab\r\ncd");
        let r = read("HTTP/1.0 200 OK\r\n\r\nto the end").unwrap();
        assert_eq!((r.body.as_slice(), r.close), (&b"to the end"[..], true));
        let r = read("HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").unwrap();
        assert!(r.body.is_empty() && r.close);
    }

    #[test]
    fn broken_and_oversized_answers_are_errors() {
        for text in [
            "",
            "* OK IMAP ready\r\n",
            "HTTP/1.1 abc\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: nine\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nshort",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nFFFFFFFFF\r\n",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
        ] {
            assert!(read(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn statuses_are_in_plain_words() {
        assert_eq!(status_error(401), Error::Auth);
        assert_eq!(status_error(404), Error::NotFound);
        for status in [403, 405, 409, 412, 429, 500, 503, 418] {
            assert!(
                status_error(status)
                    .to_string()
                    .contains(&status.to_string())
            );
        }
    }

    #[test]
    fn only_https_and_the_same_domain() {
        assert!(Url::parse("http://mail.example.com/").is_none());
        assert!(Url::parse("https://user:pw@mail.example.com/").is_none());
        let base = Url::parse("https://mail.example.co.ke/dav/a@b/").unwrap();
        assert_eq!(base.join("http://mail.example.co.ke/x"), None);
        assert_eq!(base.join("x y").unwrap().path, "/dav/a@b/x%20y");
        assert_eq!(base.join("/p%40q").unwrap().path, "/p%40q");
        assert_eq!(base.join("//other.test/x").unwrap().host, "other.test");
        let ok = [
            "mail.example.co.ke",
            "dav.mail.example.co.ke",
            "example.co.ke",
            "dav.example.co.ke",
        ];
        for host in ok {
            assert!(same_domain(&base.host, host), "{host}");
        }
        for host in [
            "evil.co.ke",
            "co.ke",
            "notexample.co.ke",
            "example.co.ke.evil.test",
            "mail.example.com",
        ] {
            assert!(!same_domain(&base.host, host), "{host}");
        }
        assert!(!same_domain("example.co.ke", "other.co.ke"));
        assert!(!same_domain("example.com", "com"));
        assert!(!same_domain("10.0.0.1", "0.0.1"));
        assert!(!same_domain("localhost", "a.localhost"));
    }
}
