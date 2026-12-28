# beMAIL desktop

The Windows, macOS and Linux app, written in Rust with [GPUI](https://gpui.rs). It talks to mail only through `bemail_engine::MailService`.

**This build has only demo mail.** The engine is not wired in yet. Nothing connects to a mail server and nothing you do is kept. `src/service.rs` has the one function to change.

## Run it

    cargo run -p bemail -- --demo

Without `--demo` it says that there is no engine, and offers the demo.

Flags for development:

| Flag | What it does |
| --- | --- |
| `--layout mac\|windows\|linux` | Draws that system's layout on any system |
| `--theme light\|dark` | Overrides the setting |
| `--demo-empty`, `--demo-offline`, `--demo-bulk N` | First run, offline, a long list |
| `--search TEXT` | Starts with a search |
| `--smoke out.json` | Drives the window, writes a report, fails if a check fails |

In the demo, the password `wrong` and a server name containing `unreachable` show the errors. Server settings are found for addresses at `example` domains.

Linux needs:

    sudo apt install libwebkit2gtk-4.1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libfontconfig-dev

## Test

    cargo test -p bemail
    cargo clippy -p bemail --all-targets -- -D warnings

The "Desktop" workflow builds, tests and packages all three systems. The packages are not signed, so macOS and Windows warn before opening them.

## Keyboard

Settings lists every shortcut. Ctrl is Cmd on macOS. The main ones: Ctrl+N new, Ctrl+R reply, Ctrl+E archive, Delete, Ctrl+K search, arrows to move through the list, Shift or Ctrl with a click to select several. In the editor: Ctrl+Enter sends, Ctrl+B, I and U format.

## HTML mail

- `ammonia` removes scripts, frames, forms, event handlers and remote images.
- `<style>` blocks and `style` attributes are parsed and rewritten from an allow list: no `url()`, `@import`, `@font-face` or fixed positions.
- A content security policy blocks remote content, and the web view runs no script and follows no link. Links open in the browser.
- The web view sits above everything the app draws. It is hidden only while a dialog or a menu lies over it; a blank white sheet stands in. Menus open beside it when they can.

## Known limits

- Linux needs X11 or XWayland for HTML mail. Without it the mail is shown as plain text.
- Opening a `mailto:` link while the app is running starts a second copy on Windows and Linux.
- The Windows zip does not register beMAIL as the mail handler.
- Images embedded in a mail by `cid:` are not shown: the engine interface has no way to fetch them.
- A message waiting in the Outbox can only be cancelled from the Undo button.
