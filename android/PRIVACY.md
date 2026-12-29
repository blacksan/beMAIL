# Privacy, beMAIL for Android

**Where your mail goes.** Only between your phone and the mail servers you set up, always over an encrypted
connection. There is no beMAIL server. When you add an account, beMAIL may ask your address's own domain for its
server settings (autoconfig); no third party is asked.

**Your calendar.** beMAIL looks for a calendar (CalDAV) on your own mail server, or at the address you give it, and
signs in with the same name and password as for the mail, over an encrypted connection only. Events go only between your
phone and that server. A copy is kept on the phone, so that it can be read offline and remind you. When you save or
delete an event with other people invited, your server may email them; beMAIL says so first. Turn the calendar off per
account under More, "Calendars".

**Address suggestions.** While you type a recipient, beMAIL suggests people from the mail already on the phone,
leaving out Spam and Trash, and does not read the phone's address book. If the account you send from is on a Zimbra
server, what you type there is also looked up in that server's contacts and staff directory, over an encrypted connection
and with the account's own password. The people found are not kept on the phone unless you write to them. Turn this off
under More, "Suggest from the directory".

**Updates.** When you open beMAIL it asks GitHub, where it is published, whether there is a newer version, at most once
an hour, and downloads it on Wi-Fi. GitHub sees your internet address and the name beMAIL, nothing about you or your
mail. The download is checked against the published SHA-256 fingerprint, and Android only accepts it if it is signed
with the same key. Turn it off under More, "Update automatically".

**Whom it trusts.** Certificates are checked against the phone's own list of authorities, including any that you or
your employer installed in the phone's settings.

**No tracking.** No analytics, no advertising, no crash reporting. Pictures from the internet inside a message are
loaded only when you ask, because loading them tells the sender that you opened it.

**What is stored on the phone.** Mail, attachments and drafts are in the app's private storage, which other apps cannot
read. beMAIL does not encrypt them itself; the phone's own storage encryption applies. Passwords are encrypted with an
AES-GCM key held in the Android Keystore, which cannot be exported. Nothing is included in Android backups or device
transfers.

**What leaves the app on your say-so.** An attachment you open is lent to the app you open it with; one you save goes
where you put it. A link you tap opens in your browser.

**Setting up another device.** The QR code beMAIL can show holds your addresses, names, mail server settings and
beMAIL's theme and check times. It never holds a password. When you scan one, the camera picture is read in memory on
the phone and is not saved or sent.

**Removing it.** Removing an account deletes its password and mail from the phone; uninstalling deletes everything.
Neither changes the mail on your server.

**Permissions.** Network access for mail; the camera (asked, and optional) only to scan another device's code; installing
packages (asked, and optional) only for beMAIL's own updates; notifications (asked, and optional) for new mail and calendar
reminders; keep-awake and start-after-restart, which the background check and setting the reminders again after a restart
need. beMAIL does not ask to set exact alarms, and does not read the phone's own calendar.
