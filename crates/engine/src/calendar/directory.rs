//! People an account's own server knows: the user's contacts there and the organisation's
//! directory. Asks Zimbra's address completion, the one its webmail uses.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use super::http::{Http, Parked, Url};
use crate::api::{AccountId, AccountKind, AccountSettings, Address, Error, Result, Secret};
use crate::net::Network;

/// Shorter beginnings find too many to be of use.
const SHORTEST: usize = 2;
/// Nobody waits longer than this for a suggestion.
const PATIENCE: Duration = Duration::from_secs(8);
const NOT_OFFERED: Duration = Duration::from_secs(3600);
const AFTER_TROUBLE: Duration = Duration::from_secs(30);
/// Servers close what lies idle; a fresh connection is quicker than finding out.
const IDLE: Duration = Duration::from_secs(50);
const MOST: usize = 30;

#[derive(Default)]
struct Session {
    token: Option<Zeroizing<String>>,
    /// It has shown itself to be a Zimbra: the password may be sent.
    known: bool,
    parked: Option<(Parked, Instant)>,
    rest_until: Option<Instant>,
    /// Not tried again with the same password, which could lock the account.
    refused: bool,
}

#[derive(Default)]
struct Slot {
    /// Counts the questions, so that one overtaken by the next is not sent.
    latest: AtomicU64,
    session: Mutex<Session>,
}

#[derive(Default)]
pub(crate) struct Directory(Mutex<HashMap<AccountId, Arc<Slot>>>);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

enum Reply {
    Found(Vec<Address>),
    Token(Zeroizing<String>),
    /// Zimbra's own code, such as `service.AUTH_REQUIRED`.
    Fault(String),
    /// Not Zimbra, or nothing this understands.
    Other,
}

impl Directory {
    /// After the account's settings or password changed, or it was removed.
    pub fn forget(&self, account: AccountId) {
        lock(&self.0).remove(&account);
    }

    /// Those whose name or address has a word that begins with `text`. Empty if the
    /// server has no directory.
    pub fn search(
        &self,
        network: &Network,
        account: AccountId,
        settings: &AccountSettings,
        secret: impl FnOnce() -> Result<Option<Secret>>,
        text: &str,
    ) -> Result<Vec<Address>> {
        let text = text.trim();
        if settings.kind != AccountKind::Imap || text.chars().count() < SHORTEST {
            return Ok(Vec::new());
        }
        let slot = lock(&self.0).entry(account).or_default().clone();
        let number = slot.latest.fetch_add(1, Ordering::SeqCst) + 1;
        let mut session = lock(&slot.session);
        if slot.latest.load(Ordering::SeqCst) != number
            || session.refused
            || session.rest_until.is_some_and(|t| Instant::now() < t)
        {
            return Ok(Vec::new());
        }
        let secret = secret()?.ok_or(Error::Auth)?;
        let cancel = Arc::new(AtomicBool::new(false));
        let result = std::thread::scope(|scope| {
            let (done, wait) = mpsc::channel::<()>();
            let ask = Ask {
                network,
                cancel: cancel.clone(),
                settings,
                secret: &secret,
                session: &mut session,
            };
            let worker = scope.spawn(move || {
                let _done = done;
                ask.run(text)
            });
            // Hanging up is what ends the wait early.
            if wait.recv_timeout(PATIENCE) == Err(mpsc::RecvTimeoutError::Timeout) {
                cancel.store(true, Ordering::SeqCst);
            }
            worker
                .join()
                .unwrap_or_else(|_| Err(Error::Server("the search failed".into())))
        });
        match &result {
            Err(Error::Auth) => session.refused = true,
            Err(_) => {
                session.parked = None;
                session.rest_until = Some(Instant::now() + AFTER_TROUBLE);
            }
            Ok(_) => {}
        }
        result
    }
}

struct Ask<'a> {
    network: &'a Network,
    cancel: Arc<AtomicBool>,
    settings: &'a AccountSettings,
    secret: &'a Secret,
    session: &'a mut Session,
}

impl Ask<'_> {
    fn run(self, text: &str) -> Result<Vec<Address>> {
        let host = self.settings.incoming.host.to_ascii_lowercase();
        let url = Url {
            host: host.clone(),
            port: 443,
            path: "/service/soap".into(),
        };
        let mut http = Http::anonymous(self.network, self.cancel.clone(), &host);
        if let Some((parked, since)) = self.session.parked.take()
            && since.elapsed() < IDLE
        {
            http.resume(parked, self.cancel.clone());
        }
        let query = format!(
            "<AutoCompleteRequest xmlns=\"urn:zimbraMail\" includeGal=\"1\" name=\"{}\"/>",
            escape(text)
        );
        let mut people = None;
        // Ask; sign in if told to; ask again.
        for _ in 0..3 {
            let token = self.session.token.as_ref().map(|t| t.as_str());
            match post(&mut http, &url, token, &query)? {
                Reply::Found(found) => {
                    people = Some(found);
                    break;
                }
                Reply::Fault(code) if code.starts_with("service.AUTH_") => {
                    self.session.known = true;
                    self.session.token = None;
                    self.session.token = Some(self.sign_in(&mut http, &url)?);
                }
                // Zimbra, but not for this account.
                Reply::Fault(code) if self.session.known => {
                    log::info!("the directory cannot be searched: {code}");
                    break;
                }
                _ => break,
            }
        }
        self.session.parked = http.park().map(|p| (p, Instant::now()));
        if people.is_none() {
            self.session.rest_until = Some(Instant::now() + NOT_OFFERED);
        }
        Ok(people.unwrap_or_default())
    }

    fn sign_in(&self, http: &mut Http<'_>, url: &Url) -> Result<Zeroizing<String>> {
        let request = Zeroizing::new(format!(
            "<AuthRequest xmlns=\"urn:zimbraAccount\"><account by=\"name\">{}</account>\
             <password>{}</password></AuthRequest>",
            escape(&self.settings.username),
            *Zeroizing::new(escape(self.secret.expose())),
        ));
        match post(http, url, None, &request)? {
            Reply::Token(token) => Ok(token),
            Reply::Fault(code) if code.starts_with("account.") => Err(Error::Auth),
            _ => Err(Error::Server("the directory did not let beMAIL in".into())),
        }
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // XML cannot hold these.
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn post(http: &mut Http<'_>, url: &Url, token: Option<&str>, body: &str) -> Result<Reply> {
    let token = token.map_or(String::new(), |t| {
        format!("<authToken>{}</authToken>", escape(t))
    });
    let envelope = Zeroizing::new(format!(
        "<soap:Envelope xmlns:soap=\"http://www.w3.org/2003/05/soap-envelope\"><soap:Header>\
         <context xmlns=\"urn:zimbra\">{token}</context></soap:Header>\
         <soap:Body>{body}</soap:Body></soap:Envelope>"
    ));
    let headers = [("Content-Type", "application/soap+xml; charset=utf-8")];
    // A redirect is not followed: what is sent here is for this address only.
    let response = http.once("POST", url, &headers, &envelope)?;
    Ok(match response.status {
        // Faults come with 500.
        200 | 500 => read(&String::from_utf8_lossy(&response.body)),
        429 | 502..=504 => return Err(super::http::status_error(response.status)),
        _ => Reply::Other,
    })
}

fn read(body: &str) -> Reply {
    let Ok(document) = roxmltree::Document::parse(body) else {
        return Reply::Other;
    };
    let named = |name: &str, space: &str| {
        document
            .descendants()
            .find(|n| n.tag_name().name() == name && n.tag_name().namespace() == Some(space))
    };
    if let Some(code) = named("Code", "urn:zimbra") {
        return Reply::Fault(code.text().unwrap_or_default().trim().to_owned());
    }
    if let Some(answer) = named("AuthResponse", "urn:zimbraAccount") {
        let child = |name| answer.children().find(|n| n.tag_name().name() == name);
        // A second step is needed, which a search in passing cannot ask for.
        if child("twoFactorAuthRequired").is_some() {
            return Reply::Fault("account.TWO_FACTOR_AUTH_REQUIRED".into());
        }
        return match child("authToken").and_then(|n| n.text()) {
            Some(token) => Reply::Token(Zeroizing::new(token.trim().to_owned())),
            None => Reply::Other,
        };
    }
    let Some(answer) = named("AutoCompleteResponse", "urn:zimbraMail") else {
        return Reply::Other;
    };
    let mut people: Vec<Address> = Vec::new();
    for found in answer.children().filter(|n| n.tag_name().name() == "match") {
        // One of the user's own groups has no address.
        let Some((name, email)) = found.attribute("email").and_then(mailbox) else {
            continue;
        };
        if people.iter().any(|p| p.email.eq_ignore_ascii_case(&email)) {
            continue;
        }
        let name = found.attribute("full").map_or(name, str::to_owned);
        let name = name.trim().to_owned();
        // An account without a name is called by the start of its address.
        let bare = email.split('@').next().unwrap_or_default();
        let name = if name.eq_ignore_ascii_case(bare) || name.contains('@') {
            String::new()
        } else {
            name
        };
        people.push(Address { name, email });
        if people.len() == MOST {
            break;
        }
    }
    Reply::Found(people)
}

/// `"Name" <address>`.
fn mailbox(text: &str) -> Option<(String, String)> {
    let (name, email) = match text.rsplit_once('<') {
        Some((name, rest)) => (name, rest.split('>').next()?),
        None => ("", text),
    };
    let email = email.trim();
    let (user, host) = email.rsplit_once('@')?;
    let plain = !email.contains(|c: char| c.is_whitespace() || c.is_control());
    (plain && !user.is_empty() && !host.is_empty())
        .then(|| (name.trim().trim_matches('"').to_owned(), email.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(body: &str) -> Vec<(String, String)> {
        let text = format!(
            "<s:Envelope xmlns:s=\"x\"><s:Body><AutoCompleteResponse xmlns=\"urn:zimbraMail\">\
             {body}</AutoCompleteResponse></s:Body></s:Envelope>"
        );
        let Reply::Found(people) = read(&text) else {
            panic!("not understood");
        };
        people.into_iter().map(|p| (p.name, p.email)).collect()
    }

    #[test]
    fn matches_are_read() {
        let people = found(
            "<match email=\"&quot;Michael K. Kahura&quot; &lt;michael@x.test&gt;\" type=\"gal\"/>\
             <match email=\"&quot;brian.k&quot; &lt;brian.k@x.test&gt;\" full=\"brian.k\"/>\
             <match email=\"plain@x.test\"/><match email=\"&lt;MICHAEL@x.test&gt;\"/>\
             <match display=\"My group\" isGroup=\"1\"/><match email=\"&lt;no address&gt;\"/>",
        );
        let expected = [
            ("Michael K. Kahura", "michael@x.test"),
            ("", "brian.k@x.test"),
            ("", "plain@x.test"),
        ];
        assert_eq!(people, expected.map(|(n, e)| (n.into(), e.into())));
        assert!(found("").is_empty());
    }

    #[test]
    fn other_answers_are_told_apart() {
        assert!(matches!(read("<html>"), Reply::Other));
        assert!(matches!(read("<html/>"), Reply::Other));
        let fault = "<f><Code xmlns=\"urn:zimbra\">service.AUTH_REQUIRED</Code></f>";
        assert!(matches!(read(fault), Reply::Fault(c) if c == "service.AUTH_REQUIRED"));
        let second = "<AuthResponse xmlns=\"urn:zimbraAccount\"><authToken>t</authToken>\
                      <twoFactorAuthRequired>1</twoFactorAuthRequired></AuthResponse>";
        assert!(matches!(read(second), Reply::Fault(c) if c.starts_with("account.")));
    }

    #[test]
    fn what_is_typed_stays_text() {
        assert_eq!(escape("a\"/><b>&\n"), "a&quot;/&gt;&lt;b&gt;&amp;");
    }
}
