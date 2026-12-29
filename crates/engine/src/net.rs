//! TCP and TLS. Every read notices a cancel request within a quarter of a second.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, StreamOwned};

use crate::api::{Error, Result, Security, Server};

const TICK: Duration = Duration::from_millis(250);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// The longest silence while the user waits for a refresh: then the connection is dead.
const HURRIED_TIMEOUT: Duration = Duration::from_secs(6);
const MAX_LINE: usize = 4 * 1024 * 1024;

/// The device itself cut the connection: Android does so when it changes network, sleeps or
/// puts the app aside. It says nothing about the server.
const INTERRUPTED: &str = "the connection was interrupted";
/// The pauses before each new try after an interruption: time for the network to settle.
const PAUSES: [u64; 5] = [1, 2, 4, 8, 10];

/// What went wrong, in words for the user.
pub(crate) fn describe(e: &io::Error) -> String {
    use io::ErrorKind as K;
    match e.kind() {
        K::ConnectionAborted | K::NetworkDown | K::NotConnected => INTERRUPTED.into(),
        K::ConnectionReset | K::BrokenPipe | K::UnexpectedEof => {
            "the server closed the connection".into()
        }
        K::ConnectionRefused => "the server refused the connection; check the port".into(),
        K::NetworkUnreachable | K::HostUnreachable => {
            "there is no way to reach it from this network".into()
        }
        K::TimedOut | K::WouldBlock => "it did not answer in time".into(),
        K::PermissionDenied => "this device does not let beMAIL use the network".into(),
        _ => {
            let text = e.to_string();
            match text.find(" (os error ") {
                Some(end) => text[..end].to_owned(),
                None => text,
            }
        }
    }
}

/// Whether the connection was lost on this side, so that trying again is worthwhile.
pub(crate) fn interrupted(e: &Error) -> bool {
    matches!(e, Error::Connect { reason, .. } if reason == INTERRUPTED)
}

/// Runs `work`, and again if the device interrupts its connection. Once interrupted, other
/// connection errors are also given time: the next network may not be up yet. Only for work
/// that can safely be repeated.
pub(crate) fn persist<T>(stop: &AtomicBool, mut work: impl FnMut() -> Result<T>) -> Result<T> {
    persist_with(&PAUSES.map(Duration::from_secs), stop, &mut work)
}

fn persist_with<T>(
    pauses: &[Duration],
    stop: &AtomicBool,
    work: &mut dyn FnMut() -> Result<T>,
) -> Result<T> {
    let mut lost = false;
    for pause in pauses {
        match work() {
            Err(e) if interrupted(&e) || (lost && matches!(e, Error::Connect { .. })) => {
                lost = true;
                let until = Instant::now() + *pause;
                while Instant::now() < until {
                    if stop.load(Ordering::Relaxed) {
                        return Err(e);
                    }
                    std::thread::sleep(TICK.min(*pause));
                }
            }
            other => return other,
        }
    }
    work()
}

pub(crate) struct Network {
    tls: Arc<ClientConfig>,
    /// `host:port` to address, for tests.
    resolve: Vec<(String, SocketAddr)>,
    pub read_timeout: Duration,
}

impl Network {
    pub fn new(
        extra_roots: &[Vec<u8>],
        resolve: Vec<(String, SocketAddr)>,
        read_timeout: Duration,
    ) -> Result<Self> {
        let fail = |e: rustls::Error| Error::Tls {
            host: "this device".into(),
            reason: e.to_string(),
        };
        // ring keeps the build free of C++ toolchains on every platform, Android included.
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let extra: Vec<CertificateDer<'static>> = extra_roots
            .iter()
            .map(|d| CertificateDer::from(d.clone()))
            .collect();
        let builder = ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(fail)?;
        // The system's own trust store. On Android the app must have initialised the
        // platform verifier (see `crates/mobile`) before the first connection.
        #[cfg(not(target_os = "android"))]
        let verifier = if extra.is_empty() {
            rustls_platform_verifier::Verifier::new(provider)
        } else {
            rustls_platform_verifier::Verifier::new_with_extra_roots(extra, provider)
        }
        .map_err(fail)?;
        // Android takes private certificate authorities from the device's certificate settings
        // instead.
        #[cfg(target_os = "android")]
        let verifier = {
            if !extra.is_empty() {
                return Err(Error::Unsupported(
                    "Extra certificate authorities on Android",
                ));
            }
            rustls_platform_verifier::Verifier::new(provider).map_err(fail)?
        };
        let builder = builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier));
        Ok(Self {
            tls: Arc::new(builder.with_no_client_auth()),
            resolve,
            read_timeout,
        })
    }

    /// Connects, with TLS at once if the server asks for it. For STARTTLS the caller
    /// calls [`Conn::start_tls`] after asking the server.
    pub fn connect(&self, server: &Server, cancel: Arc<AtomicBool>) -> Result<Conn> {
        self.connect_within(server, cancel, CONNECT_TIMEOUT)
    }

    pub fn connect_within(
        &self,
        server: &Server,
        cancel: Arc<AtomicBool>,
        timeout: Duration,
    ) -> Result<Conn> {
        let host = server.host.clone();
        let fail = |reason: String| Error::Connect {
            host: server.host.clone(),
            reason,
        };
        let key = format!("{}:{}", server.host, server.port);
        let addresses: Vec<SocketAddr> = match self.resolve.iter().find(|(k, _)| *k == key) {
            Some((_, a)) => vec![*a],
            None => (server.host.as_str(), server.port)
                .to_socket_addrs()
                .map_err(|_| fail("its address could not be found; check the name and the internet connection".into()))?
                .collect(),
        };
        let mut last = "the name has no address".to_owned();
        let mut tcp = None;
        for address in addresses {
            if cancel.load(Ordering::Relaxed) {
                return Err(fail("stopped".into()));
            }
            match TcpStream::connect_timeout(&address, timeout) {
                Ok(s) => {
                    tcp = Some(s);
                    break;
                }
                Err(e) => last = describe(&e),
            }
        }
        let tcp = tcp.ok_or_else(|| fail(last))?;
        tcp.set_read_timeout(Some(TICK))
            .and_then(|()| tcp.set_write_timeout(Some(self.read_timeout)))
            .and_then(|()| tcp.set_nodelay(true))
            .map_err(|e| fail(describe(&e)))?;
        let mut conn = Conn {
            stream: Some(Stream::Plain(tcp)),
            buffer: Vec::new(),
            start: 0,
            cancel,
            timeout: self.read_timeout,
            hurry: Arc::default(),
            host,
            tls: self.tls.clone(),
        };
        if server.security == Security::Tls {
            conn.start_tls()?;
        }
        Ok(conn)
    }
}

enum Stream {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf),
            Self::Tls(s) => s.read(buf),
        }
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        match self {
            Self::Plain(s) => s.write_all(data).and_then(|()| s.flush()),
            Self::Tls(s) => s.write_all(data).and_then(|()| s.flush()),
        }
    }
}

pub(crate) struct Conn {
    stream: Option<Stream>,
    buffer: Vec<u8>,
    start: usize,
    cancel: Arc<AtomicBool>,
    timeout: Duration,
    /// See [`Conn::hurry_with`].
    hurry: Arc<AtomicBool>,
    pub host: String,
    tls: Arc<ClientConfig>,
}

fn waiting(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
    )
}

impl Conn {
    /// A new way to stop, for a connection that goes on to other work.
    pub fn cancel_with(&mut self, cancel: Arc<AtomicBool>) {
        self.cancel = cancel;
    }

    pub fn error(&self, reason: impl ToString) -> Error {
        Error::Connect {
            host: self.host.clone(),
            reason: reason.to_string(),
        }
    }

    /// While `hurry` is set, silence is put up with for less long.
    pub fn hurry_with(&mut self, hurry: Arc<AtomicBool>) {
        self.hurry = hurry;
    }

    pub fn is_tls(&self) -> bool {
        matches!(self.stream, Some(Stream::Tls(_)))
    }

    pub fn start_tls(&mut self) -> Result<()> {
        let tls_error = |reason: String| Error::Tls {
            host: self.host.clone(),
            reason,
        };
        // Bytes already read in the clear could have been injected by someone in between.
        if self.start < self.buffer.len() {
            return Err(tls_error("unexpected data before encryption".into()));
        }
        let Some(Stream::Plain(mut tcp)) = self.stream.take() else {
            return Err(tls_error("already encrypted".into()));
        };
        let name = ServerName::try_from(self.host.clone())
            .map_err(|_| tls_error("the server name is not valid".into()))?;
        let mut client =
            ClientConnection::new(self.tls.clone(), name).map_err(|e| tls_error(e.to_string()))?;
        let began = Instant::now();
        while client.is_handshaking() {
            match client.complete_io(&mut tcp) {
                Ok(_) => {}
                Err(e) if waiting(&e) => {
                    if self.cancel.load(Ordering::Relaxed) || began.elapsed() > CONNECT_TIMEOUT {
                        return Err(self.error("the secure connection timed out"));
                    }
                }
                // What TLS itself rejects, such as a certificate; anything else is the
                // network, which is worth another try.
                Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                    return Err(tls_error(e.to_string()));
                }
                Err(e) => return Err(self.error(describe(&e))),
            }
        }
        self.stream = Some(Stream::Tls(Box::new(StreamOwned::new(client, tcp))));
        Ok(())
    }

    /// Reads once. `Ok(false)` means nothing arrived within one tick.
    fn fill(&mut self) -> Result<bool> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(self.error("stopped"));
        }
        if self.start > 0 && (self.start == self.buffer.len() || self.start > 64 * 1024) {
            self.buffer.drain(..self.start);
            self.start = 0;
        }
        let mut chunk = [0u8; 16 * 1024];
        let read = match self.stream.as_mut() {
            Some(s) => s.read(&mut chunk),
            None => return Err(self.error("not connected")),
        };
        match read {
            Ok(0) => Err(self.error("the server closed the connection")),
            Ok(n) => {
                self.buffer.extend_from_slice(&chunk[..n]);
                Ok(true)
            }
            Err(e) if waiting(&e) => Ok(false),
            Err(e) => Err(self.error(describe(&e))),
        }
    }

    fn fill_or_time_out(&mut self) -> Result<()> {
        let began = Instant::now();
        while !self.fill()? {
            let limit = if self.hurry.load(Ordering::Relaxed) {
                self.timeout.min(HURRIED_TIMEOUT)
            } else {
                self.timeout
            };
            if began.elapsed() > limit {
                return Err(self.error("the server stopped answering"));
            }
        }
        Ok(())
    }

    fn take_line(&mut self) -> Option<Vec<u8>> {
        let pending = &self.buffer[self.start..];
        let end = pending.iter().position(|&b| b == b'\n')?;
        let mut line = pending[..end].to_vec();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        self.start += end + 1;
        Some(line)
    }

    /// One line without its CRLF.
    pub fn read_line(&mut self) -> Result<Vec<u8>> {
        loop {
            if let Some(line) = self.take_line() {
                return Ok(line);
            }
            if self.buffer.len() - self.start > MAX_LINE {
                return Err(self.error("the server sent an endless line"));
            }
            self.fill_or_time_out()?;
        }
    }

    /// A line if one arrives within a tick, for waiting in IDLE.
    pub fn poll_line(&mut self) -> Result<Option<Vec<u8>>> {
        if let Some(line) = self.take_line() {
            return Ok(Some(line));
        }
        if self.buffer.len() - self.start > MAX_LINE {
            return Err(self.error("the server sent an endless line"));
        }
        self.fill()?;
        Ok(self.take_line())
    }

    /// Copies exactly `n` bytes to `out`.
    pub fn read_to(&mut self, out: &mut dyn Write, mut n: u64) -> Result<()> {
        while n > 0 {
            if self.start == self.buffer.len() {
                self.fill_or_time_out()?;
            }
            let have =
                (self.buffer.len() - self.start).min(usize::try_from(n).unwrap_or(usize::MAX));
            out.write_all(&self.buffer[self.start..self.start + have])
                .map_err(|e| Error::Storage(e.to_string()))?;
            self.start += have;
            n -= have as u64;
        }
        Ok(())
    }

    /// Everything until the other side closes, up to `limit` bytes.
    pub fn read_to_end(&mut self, limit: usize) -> Vec<u8> {
        while self.buffer.len() - self.start <= limit {
            if self.fill_or_time_out().is_err() {
                break;
            }
        }
        let end = self.buffer.len().min(self.start + limit);
        self.buffer[self.start..end].to_vec()
    }

    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        for chunk in data.chunks(64 * 1024) {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(self.error("stopped"));
            }
            let result = match self.stream.as_mut() {
                Some(s) => s.write_all(chunk),
                None => return Err(self.error("not connected")),
            };
            result.map_err(|e| self.error(describe(&e)))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lost() -> Error {
        Error::Connect {
            host: "h".into(),
            reason: describe(&io::Error::from(io::ErrorKind::ConnectionAborted)),
        }
    }

    fn refused() -> Error {
        Error::Connect {
            host: "h".into(),
            reason: describe(&io::Error::from(io::ErrorKind::ConnectionRefused)),
        }
    }

    fn run(mut answers: Vec<Result<u8>>) -> (Result<u8>, usize) {
        answers.reverse();
        let mut tries = 0;
        let result = persist_with(
            &[Duration::from_millis(1); 4],
            &AtomicBool::new(false),
            &mut || {
                tries += 1;
                answers.pop().unwrap()
            },
        );
        (result, tries)
    }

    #[test]
    fn an_interrupted_connection_is_tried_again() {
        assert!(matches!(run(vec![Err(lost()), Ok(7)]), (Ok(7), 2)));
        // The network is not back at once.
        assert!(matches!(
            run(vec![Err(lost()), Err(refused()), Ok(7)]),
            (Ok(7), 3)
        ));
        let (result, tries) = run((0..5).map(|_| Err(lost())).collect());
        assert!(interrupted(&result.unwrap_err()));
        assert_eq!(tries, 5);
    }

    #[test]
    fn other_errors_are_reported_at_once() {
        assert!(matches!(run(vec![Err(refused())]), (Err(_), 1)));
        // Above all a refused password: repeating it could lock the account.
        assert!(matches!(run(vec![Err(Error::Auth)]), (Err(Error::Auth), 1)));
        assert!(matches!(
            run(vec![Err(lost()), Err(Error::Auth)]),
            (Err(Error::Auth), 2)
        ));
    }

    #[test]
    fn system_codes_are_not_shown() {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        assert_eq!(describe(&io::Error::from_raw_os_error(103)), INTERRUPTED);
        for code in 1..140 {
            let text = describe(&io::Error::from_raw_os_error(code));
            assert!(!text.contains("os error"), "{text}");
        }
    }
}
