# beMAIL

An email client for Android, macOS, Windows and Linux. Works with Gmail, Outlook and any IMAP or POP3 mailbox.

**Status:** the Android app reads and sends real mail (IMAP, POP3 and SMTP with a password), has a CalDAV calendar and is being prepared for
1.0.0; see `android/README.md`. The desktop app is in `desktop/`. Browser sign-in for Gmail and Outlook is not built yet.

## Planned

- Gmail and Outlook: sign-in through the system browser (OAuth 2.0), so beMAIL never handles the password
- IMAP: folders, read state and stars synced with the server
- POP3: mail downloaded to the device, with the option to leave a copy on the server
- SMTP sending, with an outbox for mail written offline
- One combined inbox across all accounts
- TLS on every connection; sign-in details kept in the system's secure storage

## Design

beMAIL uses the EpubForge (Odin) design language: dark first, floating pill bars, 24 dp cards, duotone icons, the Outfit typeface, indigo with an amber accent.

Behaviour agreed so far:

- **Android:** the top bar slides away when scrolling down and returns when scrolling up (360 ms, `cubic-bezier(.2, .8, .2, 1)`, after 8 dp of travel; always shown at the top of a list; instant when reduced motion is on). The bottom bar stays while scrolling. The compose screen keeps its top bar, because Send is on it.
- **Android pages:** a new page slides in from the right over the old one, which drifts left and dims; back is the reverse and follows the finger (500 ms, same curve). Tabs fade.
- **Desktop:** the message actions (reply, forward, archive, move, spam, delete) sit in a bar above the message. A quick reply bar sits under it for short plain-text answers; Reply opens the full editor with formatting and attachments.

Files:

- `design/mock_gen.py` draws every screen (`python3 design/mock_gen.py`, needs Playwright and Chrome)
- `design/scroll_demo.py` films the scroll behaviour to `design/scroll-demo.mp4` (also needs ffmpeg)
- `design/png/` holds the rendered screens
- `design/fonts/` holds Outfit and its licence (SIL OFL)
