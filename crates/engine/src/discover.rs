//! Finding an account's servers. Only the address's own domain is asked, and it is told
//! nothing but the domain; no lookup service is used.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::api::{AccountKind, AccountSettings, Error, Pop3Options, Result, Security, Server};
use crate::compose::check_address;
use crate::net::{Conn, Network};

const TIMEOUT: Duration = Duration::from_secs(5);

struct Found {
    kind: AccountKind,
    incoming: Server,
    outgoing: Server,
    username: Option<String>,
}

fn settings(email: &str, domain: &str, found: Found) -> AccountSettings {
    let local = email.rsplit_once('@').map_or(email, |(l, _)| l);
    let username = found.username.map_or_else(
        || email.to_owned(),
        |u| {
            u.replace("%EMAILADDRESS%", email)
                .replace("%EMAILLOCALPART%", local)
                .replace("%EMAILDOMAIN%", domain)
        },
    );
    AccountSettings {
        name: domain.to_owned(),
        display_name: String::new(),
        email: email.to_owned(),
        username,
        pop3: (found.kind == AccountKind::Pop3).then_some(Pop3Options {
            leave_on_server: true,
            delete_after_days: None,
        }),
        kind: found.kind,
        incoming: found.incoming,
        outgoing: found.outgoing,
        check_every_minutes: 15,
        in_all_inboxes: true,
    }
}

/// Reads Thunderbird's `config-v1.1.xml`. Unencrypted servers are ignored.
fn parse_autoconfig(xml: &str) -> Option<Found> {
    let document = roxmltree::Document::parse(xml).ok()?;
    let server = |node: roxmltree::Node<'_, '_>| {
        let child = |name: &str| {
            node.children()
                .find(|c| c.has_tag_name(name))
                .and_then(|c| c.text())
                .map(|t| t.trim().to_owned())
        };
        let security = match child("socketType")?.as_str() {
            "SSL" => Security::Tls,
            "STARTTLS" => Security::StartTls,
            _ => return None,
        };
        let host = child("hostname")?;
        let port = child("port")?.parse().ok()?;
        valid_host(&host).then(|| {
            (
                Server {
                    host,
                    port,
                    security,
                },
                child("username"),
            )
        })
    };
    let of = |tag: &'static str, kind: &'static str| {
        document
            .descendants()
            .filter(move |n| n.has_tag_name(tag) && n.attribute("type") == Some(kind))
            .find_map(server)
    };
    let (kind, incoming) = of("incomingServer", "imap")
        .map(|s| (AccountKind::Imap, s))
        .or_else(|| of("incomingServer", "pop3").map(|s| (AccountKind::Pop3, s)))?;
    let outgoing = of("outgoingServer", "smtp")?;
    Some(Found {
        kind,
        username: incoming.1,
        incoming: incoming.0,
        outgoing: outgoing.0,
    })
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn fetch(network: &Network, host: &str, path: &str, cancel: &Arc<AtomicBool>) -> Option<String> {
    let server = Server {
        host: host.to_owned(),
        port: 443,
        security: Security::Tls,
    };
    let mut conn = network
        .connect_within(&server, cancel.clone(), TIMEOUT)
        .ok()?;
    conn.write(
        format!(
            "GET {path} HTTP/1.0\r\nHost: {host}\r\nUser-Agent: beMAIL\r\nConnection: close\r\n\r\n"
        )
        .as_bytes(),
    )
    .ok()?;
    let status = String::from_utf8_lossy(&conn.read_line().ok()?).into_owned();
    if status.split_whitespace().nth(1) != Some("200") {
        return None;
    }
    let mut length = None;
    for _ in 0..100 {
        let line = String::from_utf8_lossy(&conn.read_line().ok()?).to_ascii_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(n) = line.strip_prefix("content-length:") {
            length = n.trim().parse::<usize>().ok();
        }
    }
    let body = conn.read_to_end(length.unwrap_or(256 * 1024).min(256 * 1024));
    String::from_utf8(body).ok()
}

/// A TLS connection that gets as far as the server's greeting.
fn answers(network: &Network, kind: &str, server: &Server, cancel: &Arc<AtomicBool>) -> bool {
    let run = || -> Result<()> {
        let mut conn = network.connect_within(server, cancel.clone(), TIMEOUT)?;
        let expect = |conn: &mut Conn, start: &str| -> Result<()> {
            for _ in 0..100 {
                let line = String::from_utf8_lossy(&conn.read_line()?).into_owned();
                // SMTP continues an answer with a dash, IMAP sends untagged lines first.
                if line.as_bytes().get(3) == Some(&b'-') || (start == "s " && line.starts_with('*'))
                {
                    continue;
                }
                return if line.starts_with(start) {
                    Ok(())
                } else {
                    Err(Error::Server("unexpected answer".into()))
                };
            }
            Err(Error::Server("unexpected answer".into()))
        };
        let greeting = match kind {
            "imap" => "* OK",
            "pop3" => "+OK",
            _ => "220",
        };
        expect(&mut conn, greeting)?;
        if server.security == Security::StartTls {
            match kind {
                "imap" => {
                    conn.write(b"s STARTTLS\r\n")?;
                    expect(&mut conn, "s ")?;
                }
                "pop3" => {
                    conn.write(b"STLS\r\n")?;
                    expect(&mut conn, "+OK")?;
                }
                _ => {
                    conn.write(b"EHLO [127.0.0.1]\r\n")?;
                    expect(&mut conn, "250")?;
                    conn.write(b"STARTTLS\r\n")?;
                    expect(&mut conn, "220")?;
                }
            }
            conn.start_tls()?;
        }
        Ok(())
    };
    !cancel.load(Ordering::Relaxed) && run().is_ok()
}

fn guess(
    network: &Network,
    kind: &str,
    candidates: &[(String, u16, Security)],
    cancel: &Arc<AtomicBool>,
) -> Option<Server> {
    candidates.iter().find_map(|(host, port, security)| {
        let server = Server {
            host: host.clone(),
            port: *port,
            security: *security,
        };
        answers(network, kind, &server, cancel).then_some(server)
    })
}

pub(crate) fn discover(
    network: &Network,
    email: &str,
    cancel: Arc<AtomicBool>,
) -> Result<Option<AccountSettings>> {
    let email = email.trim();
    check_address("email", email)?;
    let domain = email
        .rsplit_once('@')
        .map_or("", |(_, d)| d)
        .to_ascii_lowercase();
    if !valid_host(&domain) {
        return Err(Error::Invalid {
            field: "email",
            reason: "the domain is not valid".into(),
        });
    }
    for (host, path) in [
        (format!("autoconfig.{domain}"), "/mail/config-v1.1.xml"),
        (
            domain.clone(),
            "/.well-known/autoconfig/mail/config-v1.1.xml",
        ),
    ] {
        if let Some(found) = fetch(network, &host, path, &cancel).and_then(|x| parse_autoconfig(&x))
        {
            return Ok(Some(settings(email, &domain, found)));
        }
    }
    let at =
        |prefix: &str, port: u16, security: Security| (format!("{prefix}{domain}"), port, security);
    use Security::{StartTls, Tls};
    let imap = [
        at("imap.", 993, Tls),
        at("mail.", 993, Tls),
        at("", 993, Tls),
        at("imap.", 143, StartTls),
        at("mail.", 143, StartTls),
    ];
    let pop = [
        at("pop.", 995, Tls),
        at("pop3.", 995, Tls),
        at("mail.", 995, Tls),
    ];
    let smtp = [
        at("smtp.", 465, Tls),
        at("smtp.", 587, StartTls),
        at("mail.", 465, Tls),
        at("mail.", 587, StartTls),
        at("", 465, Tls),
    ];
    let incoming = guess(network, "imap", &imap, &cancel)
        .map(|s| (AccountKind::Imap, s))
        .or_else(|| guess(network, "pop3", &pop, &cancel).map(|s| (AccountKind::Pop3, s)));
    let Some((kind, incoming)) = incoming else {
        return Ok(None);
    };
    Ok(guess(network, "smtp", &smtp, &cancel).map(|outgoing| {
        settings(
            email,
            &domain,
            Found {
                kind,
                incoming,
                outgoing,
                username: None,
            },
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoconfig() {
        let xml = r#"<?xml version="1.0"?><clientConfig version="1.1"><emailProvider id="x">
          <incomingServer type="pop3"><hostname>pop.x.test</hostname><port>110</port><socketType>plain</socketType></incomingServer>
          <incomingServer type="imap"><hostname>imap.x.test</hostname><port>993</port><socketType>SSL</socketType><username>%EMAILLOCALPART%</username></incomingServer>
          <outgoingServer type="smtp"><hostname>smtp.x.test</hostname><port>587</port><socketType>STARTTLS</socketType></outgoingServer>
        </emailProvider></clientConfig>"#;
        let s = settings("jo@x.test", "x.test", parse_autoconfig(xml).unwrap());
        assert_eq!((s.kind, s.username.as_str()), (AccountKind::Imap, "jo"));
        assert_eq!(
            (s.incoming.host.as_str(), s.incoming.port),
            ("imap.x.test", 993)
        );
        assert_eq!(s.outgoing.security, Security::StartTls);
        assert!(parse_autoconfig("<clientConfig/>").is_none());
        assert!(parse_autoconfig("not xml").is_none());
    }
}
