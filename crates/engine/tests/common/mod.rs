//! Real servers for the tests: Dovecot for IMAP and POP3, and small SMTP and POP3
//! servers written here, so that failures can be staged.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use bemail_engine::*;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};

pub const USER: &str = "alice@example.test";
pub const PASSWORD: &str = "correct horse \"battery\" é";

pub struct Pki {
    pub ca: Vec<u8>,
    pub cert_pem: String,
    pub key_pem: String,
}

pub fn pki() -> &'static Pki {
    static PKI: OnceLock<Pki> = OnceLock::new();
    PKI.get_or_init(|| {
        use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
        let mut ca = CertificateParams::new(Vec::new()).unwrap();
        ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca.distinguished_name
            .push(rcgen::DnType::CommonName, "beMAIL test CA");
        let ca = CertifiedIssuer::self_signed(ca, KeyPair::generate().unwrap()).unwrap();
        let key = KeyPair::generate().unwrap();
        let mut leaf = CertificateParams::new(vec![
            "localhost".to_owned(),
            "imap.example.test".to_owned(),
            "smtp.example.test".to_owned(),
        ])
        .unwrap();
        leaf.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
        leaf.use_authority_key_identifier_extension = true;
        let cert = leaf.signed_by(&key, &ca).unwrap();
        Pki {
            ca: ca.der().to_vec(),
            cert_pem: cert.pem(),
            key_pem: key.serialize_pem(),
        }
    })
}

pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "bemail-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn output(command: &str, args: &[&str]) -> String {
    let out = Command::new(command).args(args).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn dovecot_path() -> Option<&'static str> {
    ["/usr/sbin/dovecot", "/usr/local/sbin/dovecot"]
        .into_iter()
        .find(|p| Path::new(p).exists())
}

/// `None`, with a message, where Dovecot is not installed.
pub fn dovecot() -> Option<Dovecot> {
    dovecot_with(None)
}

pub fn dovecot_with(capability: Option<&str>) -> Option<Dovecot> {
    // The configuration below is for 2.3; 2.4 changed the format.
    let usable = dovecot_path().filter(|p| output(p, &["--version"]).starts_with("2.3"));
    let Some(binary) = usable else {
        assert!(
            std::env::var_os("BEMAIL_REQUIRE_DOVECOT").is_none(),
            "Dovecot 2.3 is required but not installed"
        );
        eprintln!("SKIPPED: install Dovecot 2.3 (dovecot-imapd, dovecot-pop3d) to run this test");
        return None;
    };
    Some(Dovecot::start(binary, capability))
}

pub struct Dovecot {
    pub dir: TempDir,
    pub imap: u16,
    pub imaps: u16,
    pub pop3: u16,
    pub pop3s: u16,
    binary: &'static str,
    child: Option<Child>,
    counter: AtomicU32,
}

impl Dovecot {
    fn start(binary: &'static str, capability: Option<&str>) -> Self {
        let dir = TempDir::new("dovecot");
        let root = output("id", &["-u"]) == "0";
        let (user, group) = if root {
            ("nobody".to_owned(), "nogroup".to_owned())
        } else {
            (output("id", &["-un"]), output("id", &["-gn"]))
        };
        let d = dir.0.display().to_string();
        std::fs::write(dir.0.join("cert.pem"), &pki().cert_pem).unwrap();
        std::fs::write(dir.0.join("key.pem"), &pki().key_pem).unwrap();
        std::fs::write(dir.0.join("users"), format!("{USER}:{{PLAIN}}{PASSWORD}\n")).unwrap();
        let (imap, imaps, pop3, pop3s) = (free_port(), free_port(), free_port(), free_port());
        let own_user = if root {
            String::new()
        } else {
            format!(
                "default_internal_user = {user}\ndefault_internal_group = {group}\ndefault_login_user = {user}\n\
                 service anvil {{\n  chroot =\n}}\n"
            )
        };
        let chroot = if root { "" } else { "chroot =" };
        let capability = capability.map_or(String::new(), |c| {
            format!("protocol imap {{\n  imap_capability = {c}\n}}\n")
        });
        let config = format!(
            r#"base_dir = {d}/run
state_dir = {d}/state
protocols = imap pop3
listen = 127.0.0.1
log_path = {d}/dovecot.log
ssl = required
ssl_cert = <{d}/cert.pem
ssl_key = <{d}/key.pem
disable_plaintext_auth = yes
auth_mechanisms = plain login
auth_failure_delay = 0
{own_user}
passdb {{
  driver = passwd-file
  args = {d}/users
}}
userdb {{
  driver = static
  args = uid={user} gid={group} home={d}/mail/%u
}}
mail_location = maildir:~/Maildir
namespace inbox {{
  inbox = yes
  mailbox Sent {{
    auto = create
    special_use = \Sent
  }}
  mailbox Trash {{
    auto = create
    special_use = \Trash
  }}
}}
service imap-login {{
  {chroot}
  inet_listener imap {{
    port = {imap}
  }}
  inet_listener imaps {{
    port = {imaps}
    ssl = yes
  }}
}}
service pop3-login {{
  {chroot}
  inet_listener pop3 {{
    port = {pop3}
  }}
  inet_listener pop3s {{
    port = {pop3s}
    ssl = yes
  }}
}}
{capability}"#
        );
        std::fs::write(dir.0.join("dovecot.conf"), config).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut server = Self {
            dir,
            imap,
            imaps,
            pop3,
            pop3s,
            binary,
            child: None,
            counter: AtomicU32::new(0),
        };
        for folder in ["cur", "new", "tmp"] {
            server.mkdir(&server.maildir("INBOX").join(folder));
        }
        server.up();
        server
    }

    pub fn up(&mut self) {
        let child = Command::new(self.binary)
            .args(["-F", "-c"])
            .arg(self.dir.0.join("dovecot.conf"))
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        self.child = Some(child);
        for port in [self.imap, self.imaps, self.pop3, self.pop3s] {
            wait("dovecot to listen", || {
                TcpStream::connect(("127.0.0.1", port)).is_ok()
            });
        }
    }

    pub fn down(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = Command::new("kill").arg(child.id().to_string()).status();
            let _ = child.wait();
            for port in [self.imap, self.imaps, self.pop3, self.pop3s] {
                wait("dovecot to stop", || {
                    TcpStream::connect(("127.0.0.1", port)).is_err()
                });
            }
        }
    }

    fn mkdir(&self, path: &Path) {
        std::fs::create_dir_all(path).unwrap();
        let mut path = path.to_owned();
        while path != self.dir.0 {
            own(&path);
            path.pop();
        }
    }

    /// The Maildir of a folder, for doing things "from another device".
    pub fn maildir(&self, folder: &str) -> PathBuf {
        let base = self.dir.0.join("mail").join(USER).join("Maildir");
        if folder == "INBOX" {
            base
        } else {
            base.join(format!(".{folder}"))
        }
    }

    /// Puts a message straight into a folder, as delivery would.
    pub fn deliver(&self, folder: &str, message: &str) -> PathBuf {
        let dir = self.maildir(folder);
        for sub in ["cur", "new", "tmp"] {
            self.mkdir(&dir.join(sub));
        }
        let n = self.counter.fetch_add(1, Ordering::SeqCst);
        let name = format!("17000000{n:06}.M{n}P1.test");
        let temp = dir.join("tmp").join(&name);
        std::fs::write(&temp, message.replace('\n', "\r\n")).unwrap();
        own(&temp);
        let to = dir.join("new").join(&name);
        std::fs::rename(temp, &to).unwrap();
        to
    }

    /// The files of a folder with their flags.
    pub fn files(&self, folder: &str) -> Vec<PathBuf> {
        let dir = self.maildir(folder);
        let mut out: Vec<PathBuf> = ["cur", "new"]
            .iter()
            .filter_map(|s| std::fs::read_dir(dir.join(s)).ok())
            .flat_map(|d| d.map(|e| e.unwrap().path()))
            .collect();
        out.sort();
        out
    }

    pub fn file_with(&self, folder: &str, text: &str) -> Option<PathBuf> {
        self.files(folder).into_iter().find(|p| {
            std::fs::read_to_string(p)
                .unwrap_or_default()
                .contains(text)
        })
    }

    /// Sets Maildir flags, as another mail program would.
    pub fn set_flags(&self, file: &Path, flags: &str) {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let base = name.split(':').next().unwrap();
        let to = file
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("cur")
            .join(format!("{base}:2,{flags}"));
        std::fs::rename(file, to).unwrap();
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.dir.0.join("dovecot.log")).unwrap_or_default()
    }

    pub fn settings(&self, smtp: u16) -> AccountSettings {
        AccountSettings {
            name: "Test".into(),
            display_name: "Alice Ünal".into(),
            email: USER.into(),
            username: USER.into(),
            kind: AccountKind::Imap,
            incoming: server(self.imaps, Security::Tls),
            outgoing: server(smtp, Security::Tls),
            pop3: None,
            check_every_minutes: 15,
            in_all_inboxes: true,
        }
    }

    pub fn pop_settings(&self, smtp: u16, leave: bool, days: Option<u32>) -> AccountSettings {
        AccountSettings {
            kind: AccountKind::Pop3,
            incoming: server(self.pop3s, Security::Tls),
            pop3: Some(Pop3Options {
                leave_on_server: leave,
                delete_after_days: days,
            }),
            ..self.settings(smtp)
        }
    }
}

impl Drop for Dovecot {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("--- dovecot log ---\n{}", self.log());
        }
        self.down();
    }
}

fn own(path: &Path) {
    #[cfg(unix)]
    if output("id", &["-u"]) == "0" {
        std::os::unix::fs::chown(path, Some(65534), Some(65534)).unwrap();
    }
}

pub fn server(port: u16, security: Security) -> Server {
    Server {
        host: "localhost".into(),
        port,
        security,
    }
}

pub fn options() -> EngineOptions {
    EngineOptions {
        extra_roots: vec![pki().ca.clone()],
        network_timeout: Duration::from_secs(20),
        retry_delay: Duration::from_secs(1),
        ..EngineOptions::default()
    }
}

pub fn open(dir: &Path, secrets: &Arc<MemorySecrets>, options: EngineOptions) -> Engine {
    Engine::open_with(dir.to_owned(), secrets.clone(), options).unwrap()
}

pub fn secret() -> Secret {
    Secret::new(PASSWORD.into())
}

pub fn wait(what: &str, mut ready: impl FnMut() -> bool) {
    let began = Instant::now();
    while !ready() {
        assert!(
            began.elapsed() < Duration::from_secs(60),
            "gave up waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Like [`wait`], asking for a check now and then: Dovecot can take a second to notice
/// files changed behind its back.
pub fn wait_syncing(engine: &Engine, what: &str, mut ready: impl FnMut() -> bool) {
    let mut n = 0;
    wait(what, || {
        if n % 20 == 0 {
            engine.sync(None).unwrap();
        }
        n += 1;
        ready()
    });
}

pub fn folder(engine: &Engine, role: FolderRole) -> Option<Folder> {
    engine
        .folders()
        .unwrap()
        .into_iter()
        .find(|f| f.role == role)
}

pub fn in_folder(engine: &Engine, role: FolderRole) -> Vec<MessageRow> {
    let Some(folder) = folder(engine, role) else {
        return Vec::new();
    };
    let ids = engine
        .list(&Query {
            scope: Scope::Folder(folder.id),
            ..Query::default()
        })
        .unwrap();
    engine.rows(&ids).unwrap()
}

pub fn inbox(engine: &Engine) -> Vec<MessageRow> {
    in_folder(engine, FolderRole::Inbox)
}

pub fn by_subject(engine: &Engine, role: FolderRole, subject: &str) -> Option<MessageRow> {
    in_folder(engine, role)
        .into_iter()
        .find(|r| r.subject == subject)
}

pub fn up_to_date(engine: &Engine) {
    wait("the first sync", || {
        engine
            .accounts()
            .unwrap()
            .iter()
            .all(|a| matches!(a.state, SyncState::UpToDate { .. }))
    });
}

pub fn mail(subject: &str, body: &str) -> String {
    let id: String = subject
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    format!(
        "From: Bob <bob@example.test>\nTo: {USER}\nSubject: {subject}\nDate: Mon, 5 Jan 2026 10:00:00 +0000\nMessage-ID: <{id}@example.test>\n\n{body}\n"
    )
}

// ---- test servers with staged failures ----

pub fn tls_config() -> Arc<rustls::ServerConfig> {
    let cert = CertificateDer::from_pem_slice(pki().cert_pem.as_bytes()).unwrap();
    let key = PrivateKeyDer::from_pem_slice(pki().key_pem.as_bytes()).unwrap();
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Arc::new(
        rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .unwrap(),
    )
}

trait Duplex: Read + Write {}
impl<T: Read + Write> Duplex for T {}

struct Peer(BufReader<Box<dyn Duplex>>);

impl Peer {
    fn tls(tcp: TcpStream) -> Self {
        let connection = rustls::ServerConnection::new(tls_config()).unwrap();
        Self(BufReader::new(Box::new(rustls::StreamOwned::new(
            connection, tcp,
        ))))
    }

    fn send(&mut self, line: &str) -> bool {
        let out = self.0.get_mut();
        out.write_all(format!("{line}\r\n").as_bytes())
            .and_then(|()| out.flush())
            .is_ok()
    }

    fn line(&mut self) -> Option<String> {
        let mut line = Vec::new();
        match self.0.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(
                String::from_utf8_lossy(&line)
                    .trim_end_matches(['\r', '\n'])
                    .to_owned(),
            ),
        }
    }
}

pub fn listen(handle: impl Fn(TcpStream) + Send + Sync + 'static) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = Arc::new(handle);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let handle = handle.clone();
            std::thread::spawn(move || handle(stream));
        }
    });
    port
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    None,
    /// Answer "try later" to the finished message.
    Later,
    /// Take the whole message, then hang up without answering.
    DropAfterData,
    /// Refuse one recipient.
    RejectRecipient,
}

#[derive(Clone)]
pub struct Sent {
    pub from: String,
    pub to: Vec<String>,
    pub data: String,
}

pub struct Smtp {
    pub port: u16,
    pub sent: Arc<Mutex<Vec<Sent>>>,
    /// Failures to stage, taken one per message.
    pub failures: Arc<Mutex<Vec<Failure>>>,
    /// Completed DATA transfers, accepted or not.
    pub transfers: Arc<AtomicU32>,
}

impl Smtp {
    pub fn start() -> Self {
        let sent: Arc<Mutex<Vec<Sent>>> = Arc::default();
        let failures: Arc<Mutex<Vec<Failure>>> = Arc::default();
        let transfers: Arc<AtomicU32> = Arc::default();
        let (s, f, t) = (sent.clone(), failures.clone(), transfers.clone());
        let port = listen(move |tcp| {
            smtp_session(Peer::tls(tcp), &s, &f, &t);
        });
        Self {
            port,
            sent,
            failures,
            transfers,
        }
    }

    pub fn fail(&self, failure: Failure) {
        self.failures.lock().unwrap().push(failure);
    }

    pub fn sent(&self) -> Vec<Sent> {
        self.sent.lock().unwrap().clone()
    }
}

fn smtp_session(
    mut peer: Peer,
    sent: &Mutex<Vec<Sent>>,
    failures: &Mutex<Vec<Failure>>,
    transfers: &AtomicU32,
) {
    use base64::Engine as _;
    let expected =
        base64::engine::general_purpose::STANDARD.encode(format!("\0{USER}\0{PASSWORD}"));
    let failure = || {
        failures
            .lock()
            .unwrap()
            .first()
            .copied()
            .unwrap_or(Failure::None)
    };
    let used = || {
        let mut f = failures.lock().unwrap();
        if !f.is_empty() {
            f.remove(0);
        }
    };
    peer.send("220 test ready");
    let (mut from, mut to) = (String::new(), Vec::new());
    while let Some(line) = peer.line() {
        let upper = line.to_ascii_uppercase();
        let answer = if upper.starts_with("EHLO") {
            assert_eq!(line, "EHLO [127.0.0.1]", "the host name must not be sent");
            peer.send("250-test");
            "250 AUTH PLAIN LOGIN"
        } else if let Some(response) = line.strip_prefix("AUTH PLAIN ") {
            if response == expected {
                "235 welcome"
            } else {
                "535 no"
            }
        } else if let Some(address) = line.strip_prefix("MAIL FROM:") {
            from = address.to_owned();
            to.clear();
            "250 ok"
        } else if let Some(address) = line.strip_prefix("RCPT TO:") {
            if failure() == Failure::RejectRecipient && address.contains("nobody") {
                used();
                "550 no such user"
            } else {
                to.push(address.trim_matches(['<', '>']).to_owned());
                "250 ok"
            }
        } else if upper == "DATA" {
            peer.send("354 go on");
            let mut data = String::new();
            loop {
                let Some(line) = peer.line() else { return };
                if line == "." {
                    break;
                }
                data.push_str(line.strip_prefix('.').unwrap_or(&line));
                data.push_str("\r\n");
            }
            transfers.fetch_add(1, Ordering::SeqCst);
            let staged = failure();
            used();
            match staged {
                Failure::Later => "451 try again later",
                Failure::DropAfterData => {
                    sent.lock().unwrap().push(Sent {
                        from: from.clone(),
                        to: to.clone(),
                        data,
                    });
                    return;
                }
                _ => {
                    sent.lock().unwrap().push(Sent {
                        from: from.clone(),
                        to: to.clone(),
                        data,
                    });
                    "250 queued"
                }
            }
        } else if upper == "QUIT" {
            peer.send("221 bye");
            return;
        } else {
            "502 not understood"
        };
        if !peer.send(answer) {
            return;
        }
    }
}

/// A POP3 server without UIDL or TOP.
pub struct PlainPop3 {
    pub port: u16,
    pub mail: Arc<Mutex<Vec<String>>>,
    pub broken: Arc<AtomicBool>,
}

impl PlainPop3 {
    pub fn start() -> Self {
        let mail: Arc<Mutex<Vec<String>>> = Arc::default();
        let broken: Arc<AtomicBool> = Arc::default();
        let (m, b) = (mail.clone(), broken.clone());
        let port = listen(move |tcp| {
            let mut peer = Peer::tls(tcp);
            peer.send("+OK ready");
            let snapshot = m.lock().unwrap().clone();
            let mut deleted = Vec::new();
            while let Some(line) = peer.line() {
                let mut words = line.split(' ');
                let command = words.next().unwrap_or_default();
                let number: usize = words.next().and_then(|n| n.parse().ok()).unwrap_or(0);
                match command {
                    "USER" | "PASS" => {
                        peer.send("+OK");
                    }
                    "LIST" => {
                        peer.send("+OK");
                        for (i, text) in snapshot.iter().enumerate() {
                            peer.send(&format!("{} {}", i + 1, text.len()));
                        }
                        peer.send(".");
                    }
                    "RETR" => {
                        peer.send("+OK");
                        for line in snapshot[number - 1].lines() {
                            let dot = if line.starts_with('.') { "." } else { "" };
                            peer.send(&format!("{dot}{line}"));
                        }
                        // A transfer cut short must not be taken for a whole message.
                        if b.load(Ordering::SeqCst) {
                            return;
                        }
                        peer.send(".");
                    }
                    "DELE" => {
                        deleted.push(number - 1);
                        peer.send("+OK");
                    }
                    "QUIT" => {
                        let mut all = m.lock().unwrap();
                        deleted.sort_unstable();
                        for i in deleted.iter().rev() {
                            all.remove(*i);
                        }
                        peer.send("+OK bye");
                        return;
                    }
                    _ => {
                        peer.send("-ERR unknown");
                    }
                }
            }
        });
        Self { port, mail, broken }
    }
}

pub fn address(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

/// Stands between the engine and a server, to slow it down or to lose it.
pub struct Relay {
    pub port: u16,
    accepted: Arc<AtomicU32>,
    /// Connections accepted before the latest [`Relay::lose`] are dead.
    lost: Arc<AtomicU32>,
}

impl Relay {
    /// Passes connections on to `to`, the server's answers at no more than `per_second`
    /// bytes a second.
    pub fn start(to: u16, per_second: Option<usize>) -> Self {
        let lost: Arc<AtomicU32> = Arc::default();
        let seen = lost.clone();
        let accepted: Arc<AtomicU32> = Arc::default();
        let count = accepted.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                let number = count.fetch_add(1, Ordering::SeqCst);
                let server = TcpStream::connect(("127.0.0.1", to)).unwrap();
                let up = (client.try_clone().unwrap(), server.try_clone().unwrap());
                for (mut from, mut to, rate) in [(up.0, up.1, None), (server, client, per_second)] {
                    let lost = seen.clone();
                    std::thread::spawn(move || {
                        let mut chunk = [0u8; 4096];
                        while let Ok(n @ 1..) = from.read(&mut chunk) {
                            // A dead connection stays open and swallows everything.
                            if number < lost.load(Ordering::SeqCst) {
                                continue;
                            }
                            if let Some(rate) = rate {
                                std::thread::sleep(Duration::from_secs_f64(n as f64 / rate as f64));
                            }
                            if to.write_all(&chunk[..n]).is_err() {
                                break;
                            }
                        }
                        let _ = to.shutdown(std::net::Shutdown::Both);
                    });
                }
            }
        });
        Self {
            port,
            accepted,
            lost,
        }
    }

    /// Every connection so far goes silent, as when a phone changes network.
    pub fn lose(&self) {
        self.lost
            .store(self.accepted.load(Ordering::SeqCst), Ordering::SeqCst);
    }
}
