# beMAIL desktop test app

A throwaway app that answers one question: can Rust and [GPUI](https://gpui.rs) carry the beMAIL desktop apps on macOS, Windows and Linux? It shows the inbox design with 50,000 generated messages in a local SQLite database. It does not connect to any mail server.

## What it tests

- The design: pill bars, cards, duotone icons, dark and light
- A 50,000-message list that loads rows in pages while you scroll
- Search as you type (SQLite FTS5)
- HTML mail in the system web view, placed inside the message card
- That a hostile email cannot run script or contact a server
- Quick reply, and Reply opening a separate editor that keeps the typed text

## Run it

    cargo run --release            # add -- --light for the light theme

Linux needs these packages (Ubuntu names):

    sudo apt install libwebkit2gtk-4.1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libfontconfig-dev

Windows uses WebView2, which Windows 11 includes. macOS uses WKWebView.

The sample database is cached in the temp folder, so read and archived messages stay that way between runs. Delete `bemail-spike-*.db` to start again.

## Automatic check

    cargo run --release -- --smoke result.json

This opens the window, loads every HTML sample, scrolls 6,000 rows, searches, writes the numbers to `result.json` and exits with an error if anything failed. The "Desktop spike" workflow runs it on all three systems.

## HTML mail safety

1. `ammonia` removes scripts, frames, forms, event handlers and remote images.
2. A content security policy blocks all remote content, in case something slips through. It does not cover page redirects: on Windows a redirect reaches the server before the app can refuse it, so step 1 must always remove them. Windows also opens empty connections to addresses it sees in raw mail, another reason step 1 comes first.
3. JavaScript is off in the web view, and it cannot navigate. Links open in the browser.

The check tests layer 2 on its own as well, and confirms that its listener would have noticed a request.

## Known limits

- On Linux the web view needs X11 or XWayland. The app picks XWayland by itself on Wayland desktops. With neither, HTML mail is meant to be shown as plain text; that path has not been tested on a real desktop.
- The web view is a native layer, so menus drawn by GPUI cannot appear on top of it with the default backend. The `gpui-fast` backend claims to solve this; not tried yet.
- `<style>` blocks in emails are removed. Inline styles stay. Real newsletters will need a CSS sanitiser.
- Starting the web engine briefly blocks the window (about 0.1 s on Linux, 5 s on a cold GitHub Windows machine). The app does it just after launch. The real app should also give WebView2 a data folder in the user profile.
- No formatting in the reply editor.
