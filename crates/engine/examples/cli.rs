//! Adds an account, syncs and lists the inbox, for checking against a real server.
//!
//! BEMAIL_PASSWORD=... cargo run --example cli -- you@example.com [data-dir]
//!
//! Settings are discovered from the address. Set BEMAIL_IMAP=host:port and
//! BEMAIL_SMTP=host:port to give them yourself (TLS from the first byte).

use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bemail_engine::*;

fn server(variable: &str) -> Option<Server> {
    let value = std::env::var(variable).ok()?;
    let (host, port) = value.rsplit_once(':')?;
    Some(Server {
        host: host.into(),
        port: port.parse().ok()?,
        security: Security::Tls,
    })
}

fn main() -> std::result::Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let email = args.next().ok_or("usage: cli <address> [data-dir]")?;
    let dir = args
        .next()
        .map_or_else(|| std::env::temp_dir().join("bemail-cli"), PathBuf::from);
    let password = std::env::var("BEMAIL_PASSWORD").map_err(|_| "set BEMAIL_PASSWORD")?;
    // The password is only kept in memory, so the account is added afresh each run.
    let engine = Engine::open(dir, Arc::new(MemorySecrets::default()))?;
    for old in engine.accounts()? {
        engine.remove_account(old.id)?;
    }
    let settings = match (server("BEMAIL_IMAP"), server("BEMAIL_SMTP")) {
        (Some(incoming), Some(outgoing)) => AccountSettings {
            name: "cli".into(),
            display_name: String::new(),
            email: email.clone(),
            username: email.clone(),
            kind: AccountKind::Imap,
            incoming,
            outgoing,
            pop3: None,
            check_every_minutes: 15,
            in_all_inboxes: true,
        },
        _ => engine
            .discover(&email)?
            .ok_or("no settings found; set BEMAIL_IMAP and BEMAIL_SMTP")?,
    };
    engine.add_account(settings, Secret::new(password))?;
    let began = Instant::now();
    loop {
        match engine.accounts()?.first().map(|a| a.state.clone()) {
            Some(SyncState::UpToDate { .. }) => break,
            Some(SyncState::Failed(e)) => return Err(e.into()),
            _ if began.elapsed() > Duration::from_secs(300) => {
                return Err("still not synced after five minutes".into());
            }
            _ => std::thread::sleep(Duration::from_millis(200)),
        }
    }
    let ids = engine.list(&Query::default())?;
    println!("{} messages in the inbox", ids.len());
    for row in engine.rows(&ids[..ids.len().min(30)])? {
        println!(
            "{} {:<30.30} {}",
            if row.unread { "*" } else { " " },
            row.from.email,
            row.subject
        );
    }
    Ok(())
}
