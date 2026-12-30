# beMAIL desktop

The Windows, macOS and Linux app, written in Rust with [GPUI](https://gpui.rs). It talks to mail only through `bemail_engine::MailService`.

Mail is handled by the engine in `crates/engine` (IMAP, POP3, SMTP). Passwords go to the system keychain and nowhere else. On Linux that is a Secret Service, such as GNOME Keyring or KWallet; without one, beMAIL says so and cannot add accounts. Gmail and Outlook sign-in are not available yet.

## Run it

    cargo run -p bemail              # your mail
    cargo run -p bemail -- --demo    # made-up mail, nothing connects or is kept

`--data-dir DIR` keeps the mail somewhere else. Only one copy can have a folder of mail open.

Flags for development:

| Flag | What it does |
| --- | --- |
| `--layout mac\|windows\|linux` | Draws that system's layout on any system |
| `--theme light\|dark` | Overrides the setting |
| `--demo-empty`, `--demo-offline`, `--demo-bulk N` | First run, offline, a long list |
| `--search TEXT` | Starts with a search |
| `--phone` | Starts with "Set up a phone" open |
| `--show calendar\|week\|event\|event-form\|calendars\|suggestions` | Starts the demo in that part of the calendar, in its settings, or in the editor with people suggested |
| `--show original-colours\|mail-menu` | Opens the first HTML mail in its own colours, or with the reader's menu |
| `--demo-conflict` | Starts with a calendar change the server did not take |
| `--smoke out.json` | Drives the window, writes a report, fails if a check fails |

In the demo, the password `wrong` and a server name containing `unreachable` show the errors. Server settings are found for addresses at `example` domains.

Linux needs:

    sudo apt install libwebkit2gtk-4.1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libfontconfig-dev

## Test

    cargo test -p bemail
    cargo clippy -p bemail --all-targets -- -D warnings

On Linux one test adds an account, receives, replies and archives against a real server. It needs `dovecot-imapd` and `dovecot-pop3d` (2.3), and is skipped without them unless `BEMAIL_REQUIRE_DOVECOT=1`.

The "Desktop" workflow builds, tests and packages all three systems. On Linux it also makes a Flatpak, on Windows a package for the Microsoft Store. [SIGNING.md](SIGNING.md) says how to have the apps signed; until then macOS and Windows warn before opening them.

## Release

Add `release-notes/<version>.md`, merge, then run the "Desktop" workflow on `main` with the version filled in. Its number must match `Cargo.toml`; a suffix such as `-beta` marks a preview.

## Keyboard

Settings lists every shortcut. Ctrl is Cmd on macOS. The main ones: Ctrl+N new, Ctrl+R reply, Ctrl+E archive, Delete, Ctrl+K search, Ctrl+Shift+C calendar, arrows to move through the list, Shift or Ctrl with a click to select several. In the editor: Ctrl+Enter sends, Ctrl+B, I and U format.

## Suggested recipients

What is typed in To, Cc and Bcc offers up to five people from your mail, then up to three that only the sending account's own server knows. Up and Down move, Enter or Tab takes one, Escape closes the list. Only a Zimbra server has such a directory; Settings, "Suggest from the directory" turns asking it off. The rules are in `src/suggest.rs` and match Android's `ComposeViewModel.kt`.

## Set up a phone

Accounts and Settings have "Set up a phone": a QR code that beMAIL for Android (1.1.0 and later) reads under Add account, Scan a code. It carries IMAP and POP3 accounts (names, addresses, server names, user names), the theme and how often to check. Passwords are never in it and the keychain is not read for it; you type each one on the phone. It does show your addresses and server names, so do not post a picture of it. Nothing is sent over the network. The format is in `src/transfer.rs` and must match the Android app's `TransferCode.kt`.

## Calendar

The engine finds the calendars of each account over CalDAV; Settings, Calendars turns them on and off, chooses where new events go and takes an address by hand. The screen is `src/ui/calendar`, one event and its form are `src/ui/event`, and the demo's calendar is `src/demo/calendar.rs`.

Reminders ring only while the app runs. Each is a system notification and a line in the window, because no system says whether its notification was seen. A click opens the event. What has rung is noted in `reminders.json` beside the settings, so nothing rings twice; a reminder missed while the app was closed rings at the next start, unless the event began more than 15 minutes ago. The rules are in `src/reminders.rs`.

## HTML mail

- `ammonia` removes scripts, frames, forms, event handlers and remote images.
- `<style>` blocks and `style` attributes are parsed and rewritten from an allow list: no `url()`, `@import`, `@font-face` or fixed positions.
- The mail takes the theme's colours and font: `bemail_engine::colour` decides each colour, for Android too; `src/css.rs` applies it to style blocks. A sender's own `prefers-color-scheme` rules are dropped. In the dark theme, More, "Original colours" shows one mail as it was written. Replies quote the original.
- A mail built for a fixed width shrinks only in a reader narrower than that.
- A content security policy blocks remote content (the app's font is inside the page), and the web view runs no script and follows no link. Links open in the browser.
- The web view sits above everything the app draws. It is hidden only while a dialog or a menu lies over it; a blank sheet in the page's colour stands in, as it does until a new page is ready. Menus open beside it when they can.

## Known limits

- Linux needs X11 or XWayland for HTML mail. Without it the mail is shown as plain text.
- Opening a `mailto:` link while the app is running starts a second copy on Windows and Linux. That copy cannot open the mail and says so.
- On macOS, notifications only show if the system lets the unsigned app send them; the line in the window always shows. On Windows they carry the name of PowerShell, since the zip installs nothing.
- Closing the window drops an event form that was not saved.
- The Windows zip does not register beMAIL as the mail handler.
- Images embedded in a mail by `cid:` are not shown: the engine interface has no way to fetch them.
