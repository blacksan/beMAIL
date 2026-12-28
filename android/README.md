# beMAIL for Android

Stage 1: the whole interface, running on example mail. **It connects to no server**, asks for no password and needs
no permissions.

## What works

- Inbox across accounts with All, Unread, Work and Personal filters, search, pull to refresh, swipe to archive or
  delete with undo
- Starred, folders, accounts, settings (theme, wallpaper colours), licences
- Reading mail: attachments, earlier messages, HTML bodies with JavaScript off and network blocked
- Writing: new, reply and forward, From picker, Cc and Bcc, bold, italic, underline, bullets, drafts kept, send with undo
- Add account screens. Connecting and browser sign-in say they arrive in the next version
- The header slides away on scroll down and returns on scroll up; it stays put while TalkBack explores by touch
- Phones, tablets (rail) and wide windows (list beside message)

Demo only: the mail, sending, attachment downloads, storage figures and download progress. Changes to mail last until
the app is closed; drafts and settings are saved.

## Build

JDK 21, Gradle 9.3.1 and the Android SDK (compileSdk 37). There is no wrapper.

    cd android
    gradle testDebugUnitTest :app:lintRelease :app:assembleRelease

Screenshots land in `app/build/screenshots`. CI signs with `KEYSTORE_BASE64` if set, else the debug key.
`tools/gen_icons.py` regenerates the icons from `design/icons.py`.

## Release

Add `release-notes/<version>.md`, merge, then either push the tag
`android-v<version>` or run the Android workflow on `main` with the version filled in. CI builds it, tests it on an emulator and
publishes the APK. Versions with a dash (`0.1.0-demo`) are marked as previews.

## Layout

- `app`: activity, navigation (Navigation 3), manual dependency injection
- `core/model`, `core/data` (repository interfaces and the demo mail), `core/datastore`, `core/designsystem`, `core/ui`
- `feature/inbox`, `message`, `compose`, `accounts`, `settings`

## Stage 2

Implement `MailRepository` over the shared Rust engine (IMAP, POP3, SMTP) through UniFFI, add the `INTERNET`
permission, OAuth 2.0 sign-in in the system browser for Gmail and Outlook, and keep credentials in the Android
Keystore.
