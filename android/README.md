# beMAIL for Android

A mail client for IMAP and POP3 accounts with a password, on the shared Rust engine (`crates/engine`). Gmail works
with an app password. Browser sign-in (Gmail, Outlook) is not built; the screens say so.

## What works

- Accounts, first under More: add (settings looked up from the address's domain, Gmail preset), edit, remove; POP3 options
- Inbox across accounts, chips per account, folders, starred, search, conversations, lists of any size
- To, Cc and Bcc suggest people from your own mail as you type; the address book is not read
- Read, star, unread, archive, move, spam, delete, with undo; delete for good from the trash
- Writing: new, reply, reply all, forward, attachments, formatting, drafts, send with undo, outbox; a message that may
  or may not have left is marked and never sent again without asking
- HTML mail sanitised in Rust and shown with JavaScript off; remote pictures on request
- Calendar (CalDAV, made for Zimbra) on the mail server: month and week grid with an agenda, events with repeats,
  reminders and invited people, adding, editing and deleting (also offline, with conflicts shown), several calendars
  with a colour each. Reminders use inexact alarms: usually within a minute, later (some minutes) while the phone is
  idle or saving battery, and none after the app was force-stopped until it is opened again. Accepting invitations and
  moving an event to another calendar are not built.
- Setting up another device with a QR code, without passwords (format: `core/model/TransferCode.kt`)
- Updating itself from the GitHub releases (`app/.../update`); test builds, with a dash in the version, do not
- Opening and saving attachments; `mailto:` links and sharing into the app
- IMAP push while the app is open, a background check with WorkManager, notifications with a channel per account

Privacy: see [PRIVACY.md](PRIVACY.md). The licence texts of the parts beMAIL uses are inside the APK, under
`assets/licenses`.

## Certificates and passwords

Server certificates are checked with the phone's own trust store (`rustls-platform-verifier`; its Android AAR is kept
in `maven/`, and must match the crate in `Cargo.lock`). Passwords are stored by `KeystoreSecrets` in `core/engine`.

## Build

JDK 21, Gradle 9.3.1 (there is no wrapper), the Android SDK (compileSdk 37) and NDK, Rust with the targets
`aarch64-linux-android`, `armv7-linux-androideabi` and `x86_64-linux-android`, and `cargo install cargo-ndk`.

    android/tools/build_native.sh        # libraries, Kotlin bindings and licence notices
    cd android
    gradle testDebugUnitTest :app:lintRelease :app:assembleRelease

Screenshots land in `app/build/screenshots`. `tools/gen_icons.py` regenerates the icons from `design/icons.py`.

## Tests

- `cargo test -p bemail-engine -p bemail-mobile`
- JVM tests of the mapping, paging, drafts and view models, and screenshot tests of the screens
- `tools/smoke.py`: the release APK starts on an emulator and opens the account form
- `tools/e2e.py`: the `e2e` build (the release build that can also be told to run its background check) on an emulator,
  against Dovecot (IMAP, POP3), an SMTP server and Radicale (CalDAV, on port 443) on the CI runner, ending with a search of the device log and the
  app's files for the test passwords

## Release

Add `release-notes/<version>.md`, merge, then push the tag `android-v<version>` or run the Android workflow on `main`
with the version filled in. Versions with a dash (`1.0.0-rc.1`) are previews. A version without a dash is a full
release and **needs the signing key**; the workflow refuses it otherwise. Set these repository secrets:

- `KEYSTORE_BASE64`: the keystore file, base64 encoded
- `KEYSTORE_PASSWORD`, and `KEY_ALIAS` (default `bemail`) and `KEY_PASSWORD` (default: the keystore password)

Make a keystore once, and keep it and its password safe (updates must be signed with the same key):

    keytool -genkeypair -keystore release.jks -alias bemail -keyalg RSA -keysize 4096 -validity 10000
    base64 -w0 release.jks

## Layout

- `app`: activity, navigation (Navigation 3), wiring, background work, notifications
- `core/model`, `core/data` (repository interfaces), `core/testing` (sample mail for tests), `core/engine` (the Rust engine),
  `core/datastore`, `core/designsystem`, `core/ui`
- `feature/inbox`, `message`, `compose`, `calendar`, `accounts`, `settings`, `transfer` (the QR code)
