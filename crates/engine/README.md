# beMAIL engine

The mail engine shared by beMAIL's apps: accounts, a local store, IMAP, POP3 and SMTP. The interface is
[`src/api.rs`](src/api.rs); `Engine` implements it.

```rust
let engine = Engine::open(data_dir, secrets)?;   // dropping it stops its threads
```

`secrets` is where passwords live: `KeychainSecrets` (feature `keychain`) or your own `SecretStore`.

To try a real account: `BEMAIL_PASSWORD=... cargo run --example cli -- you@example.com`

## What it does

- **IMAP:** SPECIAL-USE folders, newest mail first, bodies for recent mail in the background and the rest when
  opened, CONDSTORE and QRESYNC, IDLE on the inbox, MOVE or COPY, UIDPLUS, reconnecting with back-off.
- **POP3:** leave on server, delete after some days, works without UIDL or TOP.
- **SMTP:** text and HTML, attachments, reply headers, delayed send with undo, retries.
- **Offline:** changes show at once, are queued on disk and replayed in order.
- **Store:** SQLite (WAL) with full-text search; each raw message in its own file.

## Apps in the background

`EngineOptions::watch` / `Engine::set_watching(false)` close connections once nothing is left to do, and
`Engine::check(limit)` checks every account, sends what is due and returns when done. Android uses these.

## Safety rules

- TLS on every connection; STARTTLS is required where asked for, never optional.
- Syncing never marks mail as read.
- No plain `EXPUNGE`. Without UIDPLUS, deleted and moved mail is only marked deleted on the server, and
  `take_notice` says so.
- POP3 deletes from the server only what is already saved here.
- A message is never sent twice by the engine. If the connection drops after the message was handed over, it
  goes back to drafts with a warning.
- If any recipient is refused, nobody gets the message.
- Passwords are never logged or stored in the database. Message contents and addresses are not logged.
- Discovery asks only the address's own domain, and sends it nothing but the domain.

## Limits

- **Mail is not encrypted on disk.** On Unix the files are readable by their owner only.
- No Gmail or Outlook browser sign-in yet (`Error::Unsupported`): it needs client ids.
- Search covers the bodies that have been downloaded. Older mail is found by sender, recipients and subject.
- Recent mail means the newest 200 in the inbox and 30 in other folders, up to 10 MB each.
- Only the inbox is watched with IDLE; other folders are checked on the account's interval.
- Addresses must be ASCII (no SMTPUTF8). Pictures embedded in HTML are not resolved.
- Mail cannot be moved between accounts.
- On Android the platform verifier must be initialised by the app (`crates/mobile` does it) before connecting; it trusts the authorities in the device's certificate settings, including any the user installed, and does not read the app's network security configuration.

## Threads

Plain blocking threads: one per account and one for the outbox. There are only a handful of connections, the
interface is blocking anyway, and it keeps an async runtime out of the Android library.

## Tests

`cargo test`. Tests that need a server skip themselves unless Dovecot 2.3 is installed
(`apt install dovecot-imapd dovecot-pop3d` on Ubuntu 24.04); CI sets `BEMAIL_REQUIRE_DOVECOT=1` so they cannot be skipped there.
Timings at 100,000 messages: `cargo test --release --lib at_100k -- --nocapture`.
